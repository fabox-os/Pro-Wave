//! A rule-based mastering assistant for the Stereo Out (after Logic Pro's Mastering Assistant):
//! it measures the mix, sets a Channel EQ, a Compressor and a Limiter from the measurements and
//! drives them to a loudness target. The settings are played through the engine's own effects,
//! so what was measured is what is heard. Offline only: it allocates and takes its time.
//!
//! The rules are fixed: the low and high ends are moved half way towards the balance of a
//! typical mix (at most 4 dB), a build-up in the low mids is cut, the compressor takes a few dB
//! off the loudest passages unless the mix is already dense, and the limiter's gain is searched
//! for the target loudness.

use crate::fx::{Chain, Fx, FxKind, MAX_FX_PARAMS};
use crate::lookout::Fft;
use prowave_fx::channel_eq::{index, FREQ, GAIN};

/// The Channel EQ's two shelves.
const LOW_GAIN: usize = index(1, GAIN);
const HIGH_GAIN: usize = index(6, GAIN);
use crate::tidegauge::Tidegauge;

/// The loudness Logic's Mastering Assistant aims at by default, in LUFS.
pub const DEFAULT_TARGET_LUFS: f32 = -14.0;
/// The highest true peak the master may have, in dBTP.
pub const CEILING_DB: f32 = -1.0;

const FFT_LEN: usize = 4096;
/// The most spectrum frames averaged: longer songs are sampled evenly.
const MAX_FRAMES: usize = 1500;
/// Band edges in Hz: low, mid and high.
const BANDS: [(f32, f32); 3] = [(20.0, 250.0), (250.0, 4000.0), (4000.0, 16000.0)];
/// Per-octave level of the low and high bands against the mid band in a balanced mix, in dB.
const TARGET_LOW: f32 = 1.0;
const TARGET_HIGH: f32 = -4.0;
const MAX_EQ_DB: f32 = 4.0;

/// What was measured in a mix (interleaved stereo).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measure {
    /// Integrated loudness in LUFS; `None` when nothing is loud enough to measure.
    pub lufs: Option<f32>,
    pub true_peak_db: f32,
    /// Level per octave of the low and high bands relative to the mid band, in dB.
    pub low_db: f32,
    pub high_db: f32,
    /// How much the low mids (200-500 Hz) stick out over the mid band, per octave, in dB.
    pub low_mid_db: f32,
    /// Peak over RMS level, in dB.
    pub crest_db: f32,
    /// The level of the loud passages: the 95th percentile of 10 ms peaks, in dB.
    pub loud_peak_db: f32,
}

/// What the assistant sets: the three effects' settings and the Stereo Out fader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MasterSettings {
    pub eq: [f32; MAX_FX_PARAMS],
    pub comp: [f32; MAX_FX_PARAMS],
    pub limiter: [f32; MAX_FX_PARAMS],
    /// The linear gain of the Stereo Out fader; below 1 only when the mix is louder than the
    /// target even without limiting.
    pub fader: f32,
}

impl MasterSettings {
    /// The three effects, in the order they play.
    pub fn effects(&self) -> [(FxKind, [f32; MAX_FX_PARAMS]); 3] {
        [
            (FxKind::ChannelEq, self.eq),
            (FxKind::Compressor, self.comp),
            (FxKind::Limiter, self.limiter),
        ]
    }
}

/// The result: the settings and what the mix measured before and after them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mastered {
    pub settings: MasterSettings,
    pub before: Measure,
    pub after: Measure,
}

fn to_db(x: f64) -> f32 {
    (10.0 * x.max(1e-20).log10()) as f32
}

/// Measures interleaved stereo at `rate`.
pub fn measure(samples: &[f32], rate: u32) -> Measure {
    let mut gauge = Tidegauge::new(rate);
    let block = (rate / 100).max(1) as usize;
    let mut block_peaks = Vec::with_capacity(samples.len() / (2 * block) + 1);
    let (mut peak, mut energy) = (0f32, 0f64);
    for chunk in samples.chunks(2 * block) {
        let mut here = 0f32;
        for &[l, r] in chunk.as_chunks::<2>().0 {
            if !(l.is_finite() && r.is_finite()) {
                continue;
            }
            gauge.push(l, r);
            here = here.max(l.abs()).max(r.abs());
            energy += f64::from(l * l + r * r) / 2.0;
        }
        peak = peak.max(here);
        block_peaks.push(here);
    }
    let reading = gauge.reading();
    let rms = energy / (samples.len() / 2).max(1) as f64;
    block_peaks.retain(|&p| p > 1e-4);
    block_peaks.sort_by(f32::total_cmp);
    let loud = block_peaks
        .get(block_peaks.len() * 95 / 100)
        .copied()
        .unwrap_or(0.0);
    let [low, mid, high, low_mid] = band_levels(samples, rate);
    Measure {
        lufs: reading.integrated,
        true_peak_db: reading.true_peak,
        low_db: low - mid,
        high_db: high - mid,
        low_mid_db: low_mid - mid,
        crest_db: to_db(f64::from(peak * peak)) - to_db(rms),
        loud_peak_db: 20.0 * loud.max(1e-6).log10(),
    }
}

/// The mean power per octave, in dB, of the low, mid, high and low-mid bands.
fn band_levels(samples: &[f32], rate: u32) -> [f32; 4] {
    let frames = samples.len() / 2;
    let mut sums = [0f64; 4];
    if frames >= FFT_LEN {
        let fft = Fft::new(FFT_LEN);
        let count = (frames / FFT_LEN).min(MAX_FRAMES);
        let step = frames / count;
        let window: Vec<f32> = (0..FFT_LEN)
            .map(|i| {
                let x = i as f32 / FFT_LEN as f32;
                0.5 - 0.5 * (std::f32::consts::TAU * x).cos()
            })
            .collect();
        let (mut re, mut im) = (vec![0f32; FFT_LEN], vec![0f32; FFT_LEN]);
        for k in 0..count {
            let at = k * step;
            for (i, (re, im)) in re.iter_mut().zip(&mut im).enumerate() {
                let s = samples.get(2 * (at + i)..2 * (at + i) + 2);
                let mono = s.map_or(0.0, |s| 0.5 * (s[0] + s[1]));
                *re = if mono.is_finite() {
                    mono * window[i]
                } else {
                    0.0
                };
                *im = 0.0;
            }
            fft.process(&mut re, &mut im, false);
            for bin in 1..FFT_LEN / 2 {
                let hz = bin as f32 * rate as f32 / FFT_LEN as f32;
                let power = f64::from(re[bin] * re[bin] + im[bin] * im[bin]);
                for (sum, (lo, hi)) in sums.iter_mut().zip(BANDS.iter().chain(&[(200.0, 500.0)])) {
                    if hz >= *lo && hz < *hi {
                        *sum += power;
                    }
                }
            }
        }
    }
    let octaves = |lo: f32, hi: f32| f64::from((hi.min(rate as f32 / 2.0) / lo).log2().max(0.5));
    let edges = [BANDS[0], BANDS[1], BANDS[2], (200.0, 500.0)];
    std::array::from_fn(|i| to_db(sums[i] / octaves(edges[i].0, edges[i].1)))
}

/// The EQ and compressor for a mix measured as `m`, with the EQ's moves scaled by `eq_amount`
/// (0 to 1); the limiter starts with no gain.
fn settings_for(m: &Measure, eq_amount: f32) -> MasterSettings {
    let amount = eq_amount.clamp(0.0, 1.0);
    let towards =
        |target: f32, have: f32| ((target - have) * 0.5).clamp(-MAX_EQ_DB, MAX_EQ_DB) * amount;
    let mut eq = FxKind::ChannelEq.defaults();
    eq[LOW_GAIN] = towards(TARGET_LOW, m.low_db);
    eq[HIGH_GAIN] = towards(TARGET_HIGH, m.high_db);
    let mud = (m.low_mid_db - 3.0).max(0.0);
    eq[index(3, GAIN)] = -(mud * 0.5).min(3.0) * amount;
    eq[index(3, FREQ)] = 320.0;
    let mut comp = FxKind::Compressor.defaults();
    comp[0] = (m.loud_peak_db - 4.0).clamp(-40.0, 0.0);
    // A dense mix (little crest) is left as it is.
    comp[1] = if m.crest_db < 8.0 { 1.0 } else { 2.0 };
    comp[2] = 30.0;
    comp[3] = 200.0;
    comp[4] = 0.0;
    let mut limiter = FxKind::Limiter.defaults();
    limiter[0] = 0.0;
    limiter[1] = CEILING_DB;
    limiter[2] = 100.0;
    MasterSettings {
        eq,
        comp,
        limiter,
        fader: 1.0,
    }
}

/// Plays `samples` through the settings, as the Stereo Out would.
pub fn process(samples: &[f32], rate: u32, settings: &MasterSettings) -> Vec<f32> {
    let sr = rate as f32;
    let mut chain = Chain::new(
        settings
            .effects()
            .into_iter()
            .map(|(kind, params)| Fx::new(kind, params, false, sr))
            .collect(),
    );
    let mut out = Vec::with_capacity(samples.len());
    for &[l, r] in samples.as_chunks::<2>().0 {
        let (l, r) = chain.process(l, r);
        out.push((l * settings.fader).clamp(-1.0, 1.0));
        out.push((r * settings.fader).clamp(-1.0, 1.0));
    }
    out
}

/// Masters a mix for `target` LUFS. `progress` hears 0 to 1 and stops the work by answering
/// `false`. `None` when stopped, or when the mix is silent.
pub fn master(
    mix: &[f32],
    rate: u32,
    target: f32,
    eq_amount: f32,
    mut progress: impl FnMut(f32) -> bool,
) -> Option<Mastered> {
    let target = if target.is_finite() {
        target.clamp(-24.0, -6.0)
    } else {
        DEFAULT_TARGET_LUFS
    };
    let before = measure(mix, rate);
    before.lufs?;
    if !progress(0.2) {
        return None;
    }
    let mut settings = settings_for(&before, eq_amount);
    let mut after = measure(&process(mix, rate, &settings), rate);
    const ROUNDS: usize = 6;
    for round in 0..ROUNDS {
        if !progress(0.3 + 0.7 * round as f32 / ROUNDS as f32) {
            return None;
        }
        let miss = target - after.lufs?;
        let over = after.true_peak_db - CEILING_DB;
        if miss.abs() < 0.3 && over < 0.1 {
            break;
        }
        // The gain goes into the limiter; what it cannot take out, the fader does.
        let gain = settings.limiter[0] + 20.0 * settings.fader.log10() + miss;
        settings.limiter[0] = gain.clamp(0.0, 24.0);
        settings.fader = 10f32.powf(gain.min(0.0) / 20.0);
        // Peaks between the samples pass the limiter: keep its ceiling under them.
        if over > 0.0 {
            settings.limiter[1] = (settings.limiter[1] - over).max(-12.0);
        }
        after = measure(&process(mix, rate, &settings), rate);
    }
    progress(1.0);
    Some(Mastered {
        settings,
        before,
        after,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// A few seconds of tones (Hz, amplitude), with a slow swell so there are loud passages.
    fn tones(parts: &[(f32, f32)], seconds: f32) -> Vec<f32> {
        let frames = (seconds * RATE as f32) as usize;
        (0..frames)
            .flat_map(|i| {
                let t = i as f32 / RATE as f32;
                let swell = 0.75 + 0.25 * (t * 2.0).sin();
                let x: f32 = parts
                    .iter()
                    .map(|&(hz, amp)| amp * (std::f32::consts::TAU * hz * t).sin())
                    .sum();
                [x * swell, x * swell]
            })
            .collect()
    }

    #[test]
    fn a_quiet_mix_is_brought_to_the_target_under_the_ceiling() {
        let mix = tones(&[(80.0, 0.04), (700.0, 0.03), (6000.0, 0.01)], 6.0);
        let done = master(&mix, RATE, -14.0, 1.0, |_| true).unwrap();
        assert!(done.before.lufs.unwrap() < -24.0);
        let lufs = done.after.lufs.unwrap();
        assert!((lufs + 14.0).abs() < 1.0, "{lufs}");
        assert!(done.after.true_peak_db <= CEILING_DB + 0.3);
        assert!(done.settings.limiter[0] > 0.0);
        assert_eq!(done.settings.fader, 1.0);
    }

    #[test]
    fn a_mix_louder_than_the_target_is_turned_down_at_the_fader() {
        let mix = tones(&[(200.0, 0.6), (1500.0, 0.3)], 6.0);
        let done = master(&mix, RATE, -18.0, 0.0, |_| true).unwrap();
        assert!(done.settings.fader < 1.0);
        let lufs = done.after.lufs.unwrap();
        assert!((lufs + 18.0).abs() < 1.0, "{lufs}");
    }

    #[test]
    fn a_dull_mix_gets_its_highs_lifted_and_a_boomy_one_its_lows_cut() {
        let dull = tones(&[(100.0, 0.3), (1000.0, 0.1), (8000.0, 0.002)], 3.0);
        let done = settings_for(&measure(&dull, RATE), 1.0);
        assert!(done.eq[HIGH_GAIN] > 1.0, "high {}", done.eq[HIGH_GAIN]);
        assert!(done.eq[LOW_GAIN] < -1.0, "low {}", done.eq[LOW_GAIN]);
        let none = settings_for(&measure(&dull, RATE), 0.0);
        assert_eq!((none.eq[LOW_GAIN], none.eq[HIGH_GAIN]), (0.0, 0.0));
    }

    #[test]
    fn silence_is_not_mastered() {
        assert!(master(&vec![0.0; 48_000], RATE, -14.0, 1.0, |_| true).is_none());
    }

    #[test]
    fn a_stopped_job_gives_nothing() {
        let mix = tones(&[(440.0, 0.1)], 3.0);
        assert!(master(&mix, RATE, -14.0, 1.0, |p| p < 0.1).is_none());
    }
}

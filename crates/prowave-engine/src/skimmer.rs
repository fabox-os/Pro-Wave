//! Skimmer: cleans up a recording, offline (Logic: the idea of Strip Silence's cousins, the
//! Denoise and De-click tools of an audio editor).
//!
//! Three passes over interleaved stereo, each of which can be switched off:
//!
//! 1. **DC offset:** the average of each side is taken away, so the waveform sits on zero (a
//!    recording with an offset clicks at its start and end and wastes headroom).
//! 2. **Clicks:** a click is a spike a few samples wide that the sound around it does not
//!    explain. It is found where the second difference of the wave is far beyond what the
//!    nearby audio does (measured against the median of each 2048-sample block, so a loud
//!    passage does not hide a click and a quiet one does not make one up), and the samples it
//!    spoiled are drawn again as a smooth curve between the good ones either side. Spikes wider
//!    than 8 samples are left alone: those are sounds (a drum attack), not clicks.
//! 3. **Noise:** steady background noise (hiss, hum, a fan) is turned down by spectral gating.
//!    The sound is cut into overlapping 2048-sample windows and each frequency's level is
//!    compared with the level it has when the clip is at its quietest (the noise profile,
//!    found by itself, and smoothed across frequency so a steady tone is not mistaken for
//!    noise); frequencies that do not rise clearly above it are turned down by up to
//!    the chosen number of decibels, smoothly in time and frequency so it does not warble.
//!
//! Steady noise that is broad (hiss, a fan, room tone) is what the noise pass is for; a narrow hum
//! or whine is a tone to it and stays. The length of the audio never changes. The code is written from scratch.
#![allow(clippy::needless_range_loop)]

use std::f32::consts::TAU;

/// What to clean, and how hard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub dc: bool,
    pub clicks: bool,
    /// 1 (only the clearest clicks) to 10 (also the faint ones).
    pub click_sensitivity: f32,
    pub noise: bool,
    /// How far the noise is turned down at most, in dB (0 to 30).
    pub reduction_db: f32,
    /// 1 (keeps more of the sound) to 10 (takes more of the noise away).
    pub noise_sensitivity: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dc: true,
            clicks: true,
            click_sensitivity: 5.0,
            noise: false,
            reduction_db: 12.0,
            noise_sensitivity: 5.0,
        }
    }
}

/// What was done.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    /// The offset taken from each side (left, right), as a fraction of full scale.
    pub dc: [f32; 2],
    /// Clicks drawn again.
    pub clicks: usize,
    /// The noise level found, in dBFS (RMS), when the noise pass ran and found any.
    pub noise_floor_db: Option<f32>,
}

/// The widest spike, in samples, that is taken for a click.
const MAX_CLICK: usize = 8;
/// The block the click threshold is measured in.
const BLOCK: usize = 2048;
/// A second difference smaller than this is never a click, however quiet the block.
const MIN_SPIKE: f32 = 0.01;
/// The noise pass's window and hop.
const FRAME: usize = 2048;
const HOP: usize = FRAME / 4;
const BINS: usize = FRAME / 2 + 1;
/// Frames the noise profile looks at: every this-many-th.
const PROFILE_STEP: usize = 4;
/// How many frequencies either side the noise profile is smoothed over (a tone is narrower).
const PROFILE_REACH: usize = 16;

/// Cleans interleaved stereo `stereo` in place.
pub fn clean(stereo: &mut [f32], rate: u32, s: &Settings) -> Report {
    let _ = rate;
    let mut report = Report::default();
    let frames = stereo.len() / 2;
    if frames == 0 {
        return report;
    }
    let mut sides: [Vec<f32>; 2] = [
        stereo.iter().step_by(2).copied().collect(),
        stereo.iter().skip(1).step_by(2).copied().collect(),
    ];
    for x in sides.iter_mut() {
        x.iter_mut().for_each(|v| {
            if !v.is_finite() {
                *v = 0.0;
            }
        });
    }
    if s.dc {
        for (side, x) in sides.iter_mut().enumerate() {
            let mean = x.iter().map(|v| f64::from(*v)).sum::<f64>() / frames as f64;
            if mean.abs() > 1e-5 {
                x.iter_mut().for_each(|v| *v -= mean as f32);
                report.dc[side] = mean as f32;
            }
        }
    }
    if s.clicks {
        for x in sides.iter_mut() {
            report.clicks += remove_clicks(x, s.click_sensitivity);
        }
    }
    if s.noise && s.reduction_db > 0.0 {
        let floors: Vec<f32> = sides
            .iter_mut()
            .filter_map(|x| reduce_noise(x, s.reduction_db, s.noise_sensitivity))
            .collect();
        if !floors.is_empty() {
            let power =
                floors.iter().map(|d| 10f32.powf(d / 10.0)).sum::<f32>() / floors.len() as f32;
            report.noise_floor_db = Some(10.0 * power.log10());
        }
    }
    for i in 0..frames {
        stereo[2 * i] = sides[0][i];
        stereo[2 * i + 1] = sides[1][i];
    }
    report
}

/// Finds clicks in one side and draws them again; returns how many.
fn remove_clicks(x: &mut [f32], sensitivity: f32) -> usize {
    let n = x.len();
    if n < 8 {
        return 0;
    }
    let sens = if sensitivity.is_finite() {
        sensitivity.clamp(1.0, 10.0)
    } else {
        5.0
    };
    let factor = 30.0 - 2.5 * sens;
    // The second difference at each sample 1..n-1, and whether it is beyond its block's limit.
    let second = |x: &[f32], i: usize| x[i + 1] - 2.0 * x[i] + x[i - 1];
    let mut flagged = vec![false; n];
    let mut scratch = Vec::with_capacity(BLOCK);
    for start in (1..n - 1).step_by(BLOCK) {
        let end = (start + BLOCK).min(n - 1);
        scratch.clear();
        scratch.extend((start..end).map(|i| second(x, i).abs()));
        let mid = scratch.len() / 2;
        let (_, median, _) = scratch.select_nth_unstable_by(mid, f32::total_cmp);
        let limit = (factor * 1.4826 * *median).max(MIN_SPIKE);
        for i in start..end {
            flagged[i] = second(x, i).abs() > limit;
        }
    }
    // Runs of flagged samples (two apart count as one), each a click if it is narrow.
    let mut fixed = 0;
    let mut i = 1;
    while i < n - 1 {
        if !flagged[i] {
            i += 1;
            continue;
        }
        let a = i;
        let mut b = i;
        let mut gap = 0;
        let mut j = i + 1;
        while j < n - 1 && gap <= 2 {
            if flagged[j] {
                b = j;
                gap = 0;
            } else {
                gap += 1;
            }
            j += 1;
        }
        i = b + 1;
        if b - a + 1 > MAX_CLICK || a < 2 || b + 3 >= n {
            continue;
        }
        // Draw the damaged samples a..=b again: a cubic curve from the good sample before to
        // the good one after, leaving and arriving with the slopes of the sound around.
        let (p0, p1) = (x[a - 1], x[b + 1]);
        let (m0, m1) = (x[a - 1] - x[a - 2], x[b + 2] - x[b + 1]);
        let span = (b + 2 - a) as f32;
        for k in a..=b {
            let t = (k + 1 - a) as f32 / span;
            let (t2, t3) = (t * t, t * t * t);
            x[k] = (2.0 * t3 - 3.0 * t2 + 1.0) * p0
                + (t3 - 2.0 * t2 + t) * span * m0
                + (-2.0 * t3 + 3.0 * t2) * p1
                + (t3 - t2) * span * m1;
        }
        fixed += 1;
    }
    fixed
}

/// An in-place FFT of one fixed size.
struct Fft {
    rev: Vec<u32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
}

impl Fft {
    fn new(n: usize) -> Self {
        let bits = n.trailing_zeros();
        let rev = (0..n as u32)
            .map(|i| i.reverse_bits() >> (32 - bits))
            .collect();
        let cos = (0..n / 2)
            .map(|k| (TAU * k as f32 / n as f32).cos())
            .collect();
        let sin = (0..n / 2)
            .map(|k| -(TAU * k as f32 / n as f32).sin())
            .collect();
        Self { rev, cos, sin }
    }

    /// Forward transform; `inverse` runs it the other way and divides by the length.
    fn run(&self, re: &mut [f32], im: &mut [f32], inverse: bool) {
        let n = re.len();
        for i in 0..n {
            let j = self.rev[i] as usize;
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let (half, step) = (len / 2, n / len);
            for start in (0..n).step_by(len) {
                for k in 0..half {
                    let (wr, wi) = (
                        self.cos[k * step],
                        if inverse {
                            -self.sin[k * step]
                        } else {
                            self.sin[k * step]
                        },
                    );
                    let (a, b) = (start + k, start + k + half);
                    let tr = re[b] * wr - im[b] * wi;
                    let ti = re[b] * wi + im[b] * wr;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len *= 2;
        }
        if inverse {
            let scale = 1.0 / n as f32;
            re.iter_mut().for_each(|v| *v *= scale);
            im.iter_mut().for_each(|v| *v *= scale);
        }
    }
}

fn hann() -> Vec<f32> {
    (0..FRAME)
        .map(|i| 0.5 - 0.5 * (TAU * i as f32 / FRAME as f32).cos())
        .collect()
}

/// Turns down the noise in one side; returns the noise level found (dBFS, RMS).
fn reduce_noise(x: &mut [f32], reduction_db: f32, sensitivity: f32) -> Option<f32> {
    let n = x.len();
    if n < FRAME * 2 {
        return None;
    }
    let sens = if sensitivity.is_finite() {
        sensitivity.clamp(1.0, 10.0)
    } else {
        5.0
    };
    let floor_gain = 10f32.powf(-reduction_db.clamp(0.0, 30.0) / 20.0);
    let window = hann();
    let fft = Fft::new(FRAME);
    // The signal with a window of silence either side, so every sample is in four frames.
    let mut padded = vec![0.0f32; n + 2 * FRAME];
    padded[FRAME..FRAME + n].copy_from_slice(x);
    let frames = (padded.len() - FRAME) / HOP + 1;

    // The noise profile: for each frequency, a low percentile of its level over the clip.
    let percentile = 0.05 + 0.03 * sens;
    let sampled: Vec<usize> = (0..frames).step_by(PROFILE_STEP).collect();
    let mut levels = vec![0.0f32; BINS * sampled.len()];
    let (mut re, mut im) = (vec![0.0f32; FRAME], vec![0.0f32; FRAME]);
    for (row, &f) in sampled.iter().enumerate() {
        for i in 0..FRAME {
            re[i] = padded[f * HOP + i] * window[i];
            im[i] = 0.0;
        }
        fft.run(&mut re, &mut im, false);
        for k in 0..BINS {
            levels[k * sampled.len() + row] = (re[k] * re[k] + im[k] * im[k]).sqrt();
        }
    }
    // A noise bin's level is Rayleigh distributed: the chosen percentile of it is the scale
    // times sqrt(-2 ln(1 - p)), and its mean power is twice the scale squared.
    let quantile = (-2.0 * (1.0 - percentile).ln()).sqrt();
    let mut noise_power = vec![0.0f32; BINS];
    let mut scratch = vec![0.0f32; sampled.len()];
    for k in 0..BINS {
        scratch.copy_from_slice(&levels[k * sampled.len()..(k + 1) * sampled.len()]);
        let at = ((scratch.len() as f32 * percentile) as usize).min(scratch.len() - 1);
        let (_, m, _) = scratch.select_nth_unstable_by(at, f32::total_cmp);
        let scale = *m / quantile;
        noise_power[k] = 2.0 * scale * scale;
    }
    // Noise is broad: a narrow peak in the profile is a steady tone (a held note, a hum), which
    // must not be taken for noise, so each frequency takes the middle value of its neighbours.
    let raw_power = noise_power.clone();
    let mut around = Vec::with_capacity(2 * PROFILE_REACH + 1);
    for k in 0..BINS {
        around.clear();
        around.extend_from_slice(
            &raw_power[k.saturating_sub(PROFILE_REACH)..(k + PROFILE_REACH + 1).min(BINS)],
        );
        let at = around.len() / 2;
        let (_, m, _) = around.select_nth_unstable_by(at, f32::total_cmp);
        noise_power[k] = *m;
    }
    // Power of white noise of standard deviation s in one bin: s^2 * sum(window^2).
    let window_power: f32 = window.iter().map(|w| w * w).sum();
    // The middle bin, not the average: a few strong tones must not raise the noise level.
    let mut sorted = noise_power.clone();
    let middle = BINS / 2;
    let (_, mid_power, _) = sorted.select_nth_unstable_by(middle, f32::total_cmp);
    let sigma2 = *mid_power / window_power;
    let floor_db = if sigma2 > 1e-14 {
        Some(10.0 * sigma2.log10())
    } else {
        None
    };
    floor_db?;

    // Every frame: gain per frequency, smoothed, applied, and added back.
    let oversubtract = 1.0 + 0.15 * sens;
    let mut out = vec![0.0f32; padded.len()];
    let mut gain = vec![1.0f32; BINS];
    let mut previous = vec![1.0f32; BINS];
    let mut raw = vec![1.0f32; BINS];
    for f in 0..frames {
        for i in 0..FRAME {
            re[i] = padded[f * HOP + i] * window[i];
            im[i] = 0.0;
        }
        fft.run(&mut re, &mut im, false);
        for k in 0..BINS {
            let power = re[k] * re[k] + im[k] * im[k];
            let g = if power > 0.0 {
                (1.0 - oversubtract * noise_power[k] / power)
                    .max(0.0)
                    .sqrt()
            } else {
                0.0
            };
            raw[k] = g.max(floor_gain);
        }
        for k in 0..BINS {
            let lo = raw[k.saturating_sub(1)];
            let hi = raw[(k + 1).min(BINS - 1)];
            let smooth = 0.25 * lo + 0.5 * raw[k] + 0.25 * hi;
            // Opens quickly, closes slowly: the tails of a sound are not chopped.
            gain[k] = if smooth > previous[k] {
                0.3 * previous[k] + 0.7 * smooth
            } else {
                0.7 * previous[k] + 0.3 * smooth
            };
            previous[k] = gain[k];
        }
        for k in 0..BINS {
            re[k] *= gain[k];
            im[k] *= gain[k];
            if k > 0 && k < FRAME / 2 {
                re[FRAME - k] = re[k];
                im[FRAME - k] = -im[k];
            }
        }
        fft.run(&mut re, &mut im, true);
        for i in 0..FRAME {
            out[f * HOP + i] += re[i] * window[i];
        }
    }
    // Hann windows twice at a quarter hop add up to 1.5 everywhere inside.
    for (dst, src) in x.iter_mut().zip(&out[FRAME..FRAME + n]) {
        *dst = src / 1.5;
    }
    floor_db
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    const SR: u32 = 48_000;

    fn sine(hz: f32, amp: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| amp * (TAU * ((hz as f64 * i as f64 / f64::from(SR)) % 1.0) as f32).sin())
            .collect()
    }

    /// White noise of standard deviation `sigma` (a fixed pseudo-random sequence).
    fn noise(sigma: f32, n: usize, seed: u32) -> Vec<f32> {
        let mut state = seed;
        let mut uniform = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state >> 8) as f32 / 8_388_608.0 - 1.0
        };
        // The sum of twelve uniform numbers is close to a normal one.
        (0..n)
            .map(|_| (0..12).map(|_| uniform()).sum::<f32>() * 0.5 * sigma)
            .collect()
    }

    fn stereo(l: &[f32], r: &[f32]) -> Vec<f32> {
        l.iter().zip(r).flat_map(|(a, b)| [*a, *b]).collect()
    }

    fn left(s: &[f32]) -> Vec<f32> {
        s.iter().step_by(2).copied().collect()
    }

    fn db(x: f32) -> f32 {
        20.0 * x.max(1e-9).log10()
    }

    /// The amplitude of `hz` in `x` (a single-bin transform).
    fn level(x: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, v) in x.iter().enumerate() {
            let a = std::f64::consts::TAU * (hz as f64 * i as f64 / f64::from(SR));
            re += f64::from(*v) * a.cos();
            im += f64::from(*v) * a.sin();
        }
        (2.0 * (re * re + im * im).sqrt() / x.len() as f64) as f32
    }

    #[test]
    fn the_fft_round_trips_and_finds_a_tone() {
        let fft = Fft::new(FRAME);
        let x = sine(1_000.0, 0.5, FRAME);
        let (mut re, mut im) = (x.clone(), vec![0.0; FRAME]);
        fft.run(&mut re, &mut im, false);
        let bin = (1_000.0 / SR as f32 * FRAME as f32).round() as usize;
        let peak = (re[bin] * re[bin] + im[bin] * im[bin]).sqrt();
        assert!(peak > 0.4 * FRAME as f32 / 2.0, "{peak}");
        fft.run(&mut re, &mut im, true);
        for (a, b) in re.iter().zip(&x) {
            assert!((a - b).abs() < 1e-4);
        }
    }

    #[test]
    fn the_offset_of_each_side_is_taken_away() {
        let l: Vec<f32> = sine(300.0, 0.3, 48_000).iter().map(|v| v + 0.05).collect();
        let r: Vec<f32> = sine(500.0, 0.3, 48_000).iter().map(|v| v - 0.02).collect();
        let mut s = stereo(&l, &r);
        let report = clean(
            &mut s,
            SR,
            &Settings {
                clicks: false,
                ..Settings::default()
            },
        );
        assert!(
            (report.dc[0] - 0.05).abs() < 1e-3 && (report.dc[1] + 0.02).abs() < 1e-3,
            "{report:?}"
        );
        let mean = |x: &[f32]| x.iter().sum::<f32>() / x.len() as f32;
        assert!(mean(&left(&s)).abs() < 1e-4);
        // Nothing to take: nothing reported.
        let mut clean_one = stereo(&sine(300.0, 0.3, 48_000), &sine(300.0, 0.3, 48_000));
        let none = clean(
            &mut clean_one,
            SR,
            &Settings {
                clicks: false,
                ..Settings::default()
            },
        );
        assert_eq!(none.dc, [0.0, 0.0]);
    }

    #[test]
    fn clicks_are_drawn_again_and_the_sound_around_them_is_left_alone() {
        let wave = sine(440.0, 0.3, 48_000);
        let mut damaged = wave.clone();
        damaged[5_000] += 0.6;
        damaged[20_000] -= 0.5;
        for (k, v) in damaged[30_000..30_003].iter_mut().enumerate() {
            *v += 0.4 + 0.1 * k as f32;
        }
        let mut s = stereo(&damaged, &damaged);
        let report = clean(
            &mut s,
            SR,
            &Settings {
                dc: false,
                ..Settings::default()
            },
        );
        assert_eq!(report.clicks, 6, "three in each side: {report:?}");
        let fixed = left(&s);
        for (i, (a, b)) in fixed.iter().zip(&wave).enumerate() {
            assert!((a - b).abs() < 0.01, "sample {i}: {a} against {b}");
        }
    }

    #[test]
    fn a_clean_sound_and_a_drum_like_hit_are_not_touched() {
        let hum = sine(220.0, 0.3, 48_000);
        let noisy: Vec<f32> = hum
            .iter()
            .zip(noise(0.004, 48_000, 7))
            .map(|(a, b)| a + b)
            .collect();
        let mut s = stereo(&noisy, &noisy);
        let before = s.clone();
        let report = clean(
            &mut s,
            SR,
            &Settings {
                dc: false,
                ..Settings::default()
            },
        );
        assert_eq!(report.clicks, 0, "{report:?}");
        assert_eq!(s, before);
        // A kick: a low sine falling away from a sharp start.
        let kick: Vec<f32> = (0..48_000)
            .map(|i| {
                let t = i as f32 / SR as f32;
                0.8 * (-t * 18.0).exp() * (TAU * 70.0 * t).sin()
            })
            .collect();
        let mut s = stereo(&kick, &kick);
        let before = s.clone();
        clean(
            &mut s,
            SR,
            &Settings {
                dc: false,
                ..Settings::default()
            },
        );
        assert_eq!(s, before);
    }

    #[test]
    fn steady_noise_is_turned_down_and_the_tone_stays() {
        let n = 3 * SR as usize;
        let tone = sine(1_000.0, 0.3, n);
        let hiss = noise(0.02, n, 99);
        let mixed: Vec<f32> = tone.iter().zip(&hiss).map(|(a, b)| a + b).collect();
        let mut s = stereo(&mixed, &mixed);
        let settings = Settings {
            dc: false,
            clicks: false,
            noise: true,
            reduction_db: 20.0,
            noise_sensitivity: 5.0,
            ..Settings::default()
        };
        let report = clean(&mut s, SR, &settings);
        let out = left(&s);
        assert_eq!(out.len(), n);
        // The noise level it found is close to the real one (-34 dBFS RMS).
        let found = report.noise_floor_db.expect("found noise");
        assert!(
            (found - db(0.02)).abs() < 3.0,
            "{found} against {}",
            db(0.02)
        );
        // Away from the tone the noise is much lower.
        let off_tone = [
            3_000.0, 4_100.0, 5_300.0, 6_700.0, 8_200.0, 9_900.0, 11_300.0, 13_700.0,
        ];
        let band = |x: &[f32]| {
            off_tone
                .iter()
                .map(|hz| level(&x[SR as usize..2 * SR as usize], *hz))
                .sum::<f32>()
        };
        let drop = db(band(&mixed)) - db(band(&out));
        assert!(drop > 10.0, "noise down only {drop} dB");
        // The tone stays within a decibel.
        let kept = db(level(&out[SR as usize..2 * SR as usize], 1_000.0) / 0.3);
        assert!(kept.abs() < 1.0, "tone changed by {kept} dB");
    }

    #[test]
    fn short_silent_and_odd_audio_come_through_unharmed() {
        let mut empty: Vec<f32> = Vec::new();
        assert_eq!(
            clean(&mut empty, SR, &Settings::default()),
            Report::default()
        );
        let mut tiny = vec![0.1, -0.1, 0.2, -0.2, 0.3, -0.3];
        let all = Settings {
            noise: true,
            ..Settings::default()
        };
        clean(&mut tiny, SR, &all);
        assert!(tiny.iter().all(|v| v.is_finite()));
        let mut silence = vec![0.0f32; 2 * 20_000];
        let report = clean(&mut silence, SR, &all);
        assert!(silence.iter().all(|v| *v == 0.0));
        assert_eq!(report.noise_floor_db, None);
        let mut bad = stereo(&sine(300.0, 0.3, 20_000), &sine(300.0, 0.3, 20_000));
        bad[100] = f32::NAN;
        bad[101] = f32::INFINITY;
        clean(&mut bad, SR, &all);
        assert!(bad.iter().all(|v| v.is_finite()));
        // An odd length (a stray sample) does not panic.
        let mut odd = vec![0.1f32; 41];
        clean(&mut odd, SR, &all);
    }
}

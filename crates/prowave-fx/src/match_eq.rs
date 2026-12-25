//! Match EQ: learns the tone of a reference and of the current sound, then filters the current
//! sound towards the reference (Logic: Match EQ).
//!
//! Learning happens off the audio thread with a [`Learner`]; the result is the effect's
//! *bank*: the reference spectrum, the current one and the correction curve, each
//! [`BANDS`] third-octave values in dB. Playback is 31 peaking filters whose gains are solved
//! so that together they follow the curve.
use crate::dsp::{db_to_gain, Biquad, Fft, Shape, Smooth};
use crate::{p, ParamInfo, Processor};

pub mod idx {
    pub const APPLY: usize = 0;
    pub const SMOOTHING: usize = 1;
    pub const OUTPUT: usize = 2;
    pub const SIDE_CHAIN: usize = 3;
}

pub const PARAMS: [ParamInfo; 4] = [
    p("Apply", -100.0, 100.0, 100.0, "%"),
    p("Smoothing", 0.0, 100.0, 30.0, "%"),
    p("Output", -24.0, 24.0, 0.0, "dB"),
    p("Side Chain", 0.0, 256.0, 0.0, ""),
];

pub const BANDS: usize = 31;
/// Where each part of the bank starts.
pub const REFERENCE: usize = 0;
pub const CURRENT: usize = BANDS;
pub const CURVE: usize = 2 * BANDS;
pub const BANK: usize = 3 * BANDS;

/// The largest correction, in dB.
pub const MAX_DB: f32 = 24.0;
/// A level that means "not learned".
pub const UNKNOWN: f32 = -200.0;

/// Centre of third-octave band `i`: 20 Hz to 20 kHz.
pub fn band_hz(i: usize) -> f32 {
    1_000.0 * 2f32.powf((i as f32 - 17.0) / 3.0)
}

const Q: f32 = 4.318;

/// Averages the spectrum of the sound it is given, per third octave. For the interface thread.
#[derive(Debug, Clone)]
pub struct Learner {
    sr: f32,
    fft: Fft,
    buf: Vec<f32>,
    power: [f64; BANDS],
    frames: u32,
}

const LEARN_FFT: usize = 8_192;

impl Learner {
    pub fn new(sr: f32) -> Self {
        Self {
            sr,
            fft: Fft::new(LEARN_FFT),
            buf: Vec::with_capacity(LEARN_FFT),
            power: [0.0; BANDS],
            frames: 0,
        }
    }

    pub fn push(&mut self, x: f32) {
        self.buf.push(if x.is_finite() { x } else { 0.0 });
        if self.buf.len() == LEARN_FFT {
            self.analyse();
            self.buf.drain(..LEARN_FFT / 2);
        }
    }

    /// Frames analysed so far (about twelve a second at 48 kHz).
    pub fn frames(&self) -> u32 {
        self.frames
    }

    fn analyse(&mut self) {
        let n = LEARN_FFT;
        let mut re: Vec<f32> = self
            .buf
            .iter()
            .enumerate()
            .map(|(i, x)| x * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()))
            .collect();
        let mut im = vec![0.0; n];
        let energy: f32 = re.iter().map(|x| x * x).sum();
        // Silence says nothing about the tone.
        if energy < 1e-6 {
            return;
        }
        self.fft.process(&mut re, &mut im, false);
        for (band, sum) in self.power.iter_mut().enumerate() {
            let centre = band_hz(band);
            let lo = (centre * 2f32.powf(-1.0 / 6.0) * n as f32 / self.sr) as usize;
            let hi = (centre * 2f32.powf(1.0 / 6.0) * n as f32 / self.sr) as usize;
            let (lo, hi) = (lo.clamp(1, n / 2 - 1), hi.clamp(1, n / 2 - 1));
            let bins = (lo..=hi).map(|k| f64::from(re[k] * re[k] + im[k] * im[k]));
            *sum += bins.sum::<f64>() / (hi - lo + 1) as f64;
        }
        self.frames += 1;
    }

    /// The average level of each band in dB, or [`UNKNOWN`] when nothing was heard.
    pub fn spectrum(&self) -> [f32; BANDS] {
        if self.frames == 0 {
            return [UNKNOWN; BANDS];
        }
        std::array::from_fn(|b| {
            let p = self.power[b] / f64::from(self.frames);
            (10.0 * p.max(1e-12).log10()) as f32
        })
    }
}

/// The correction that turns `current` into `reference`: their difference, without the
/// difference of loudness, smoothed by `smoothing` percent. Flat when either is unknown.
pub fn curve(reference: &[f32], current: &[f32], smoothing: f32) -> [f32; BANDS] {
    let known = |s: &[f32]| s.len() >= BANDS && s[..BANDS].iter().any(|v| *v > UNKNOWN + 1.0);
    if !known(reference) || !known(current) {
        return [0.0; BANDS];
    }
    // Bands neither sound has (above the sample rate's reach, say) do not count.
    let heard = |i: usize| reference[i] > -90.0 || current[i] > -90.0;
    let count = (0..BANDS).filter(|i| heard(*i)).count().max(1) as f32;
    let mean: f32 = (0..BANDS)
        .filter(|i| heard(*i))
        .map(|i| reference[i] - current[i])
        .sum::<f32>()
        / count;
    let raw: [f32; BANDS] = std::array::from_fn(|i| {
        if heard(i) {
            (reference[i] - current[i] - mean).clamp(-MAX_DB, MAX_DB)
        } else {
            0.0
        }
    });
    let radius = (smoothing.clamp(0.0, 100.0) / 100.0 * 4.0).round() as isize;
    std::array::from_fn(|i| {
        let (mut sum, mut weight) = (0.0, 0.0);
        for d in -radius..=radius {
            let j = (i as isize + d).clamp(0, BANDS as isize - 1) as usize;
            let w = (radius + 1 - d.abs()) as f32;
            sum += raw[j] * w;
            weight += w;
        }
        sum / weight
    })
}

#[derive(Debug, Clone)]
pub struct MatchEq {
    sr: f32,
    v: [f32; 4],
    curve: [f32; BANDS],
    /// dB at band `j` for 1 dB of filter `i`.
    spill: Box<[[f32; BANDS]; BANDS]>,
    filters: [[Biquad; BANDS]; 2],
    output: Smooth,
}

impl MatchEq {
    pub fn new(sr: f32) -> Self {
        let mut spill = Box::new([[0.0; BANDS]; BANDS]);
        for i in 0..BANDS {
            let hz = band_hz(i);
            if hz >= sr * 0.45 {
                continue;
            }
            let f = Biquad::make(Shape::Peak, hz, Q, 12.0, sr);
            for (j, row) in spill.iter_mut().enumerate() {
                row[i] = f.response_db(band_hz(j), sr) / 12.0;
            }
        }
        let mut s = Self {
            sr,
            v: std::array::from_fn(|i| PARAMS[i].default),
            curve: [0.0; BANDS],
            spill,
            filters: [[Biquad::unity(); BANDS]; 2],
            output: Smooth::default(),
        };
        s.output.time(10.0, sr);
        s.output.aim(1.0);
        s
    }

    /// Filter gains whose sum follows `apply` of the curve (Gauss-Seidel).
    fn retune(&mut self) {
        let apply = self.v[idx::APPLY] / 100.0;
        let target: [f32; BANDS] = std::array::from_fn(|i| self.curve[i] * apply);
        let mut gain = target;
        for _ in 0..16 {
            for j in 0..BANDS {
                if self.spill[j][j] < 0.5 {
                    gain[j] = 0.0;
                    continue;
                }
                let have: f32 = (0..BANDS).map(|i| self.spill[j][i] * gain[i]).sum();
                gain[j] = (gain[j] + (target[j] - have) / self.spill[j][j]).clamp(-MAX_DB, MAX_DB);
            }
        }
        for (i, g) in gain.into_iter().enumerate() {
            let n = if band_hz(i) < self.sr * 0.45 && g.abs() > 0.01 {
                Biquad::make(Shape::Peak, band_hz(i), Q, g, self.sr)
            } else {
                Biquad::unity()
            };
            for ch in self.filters.iter_mut() {
                ch[i] = ch[i].retuned(n);
            }
        }
    }

    /// The playing filters' gain in dB at `hz`.
    pub fn response_db(&self, hz: f32) -> f32 {
        self.filters[0]
            .iter()
            .map(|f| f.response_db(hz, self.sr))
            .sum()
    }
}

impl Processor for MatchEq {
    fn set(&mut self, v: &[f32]) {
        let apply = self.v[idx::APPLY];
        for (slot, x) in self.v.iter_mut().zip(v) {
            *slot = *x;
        }
        self.output.aim(db_to_gain(self.v[idx::OUTPUT]));
        if apply != self.v[idx::APPLY] {
            self.retune();
        }
    }

    fn set_bank(&mut self, bank: &[f32]) {
        for (i, c) in self.curve.iter_mut().enumerate() {
            *c = bank
                .get(CURVE + i)
                .copied()
                .filter(|x| x.is_finite())
                .map_or(0.0, |x| x.clamp(-MAX_DB, MAX_DB));
        }
        self.retune();
    }

    fn process(&mut self, l: f32, r: f32, _key: Option<(f32, f32)>) -> (f32, f32) {
        let gain = self.output.next();
        let mut x = [l, r];
        for (v, filters) in x.iter_mut().zip(self.filters.iter_mut()) {
            for f in filters.iter_mut() {
                *v = f.tick(*v);
            }
        }
        (x[0] * gain, x[1] * gain)
    }

    fn reset(&mut self) {
        for f in self.filters.iter_mut().flatten() {
            *f = f.cleared();
        }
        self.output.reset();
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

/// The bank of a new Match EQ: nothing learned, a flat curve.
pub fn default_bank() -> Vec<f32> {
    let mut bank = vec![UNKNOWN; CURVE];
    bank.resize(BANK, 0.0);
    bank
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Noise from a fixed sequence, optionally tilted by a filter.
    fn noise(n: usize, mut filter: Option<Biquad>) -> Vec<f32> {
        let mut seed = 0x2545_f491u32;
        (0..n)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let x = (seed as f32 / u32::MAX as f32 - 0.5) * 0.4;
                filter.as_mut().map_or(x, |f| f.tick(x))
            })
            .collect()
    }

    fn learn(x: &[f32]) -> [f32; BANDS] {
        let mut l = Learner::new(48_000.0);
        x.iter().for_each(|&v| l.push(v));
        l.spectrum()
    }

    #[test]
    fn it_matches_the_tone_of_the_reference() {
        let boost = Biquad::make(Shape::Peak, 1_000.0, 0.7, 9.0, 48_000.0);
        let reference = learn(&noise(96_000, Some(boost)));
        let current = learn(&noise(96_000, None));
        let c = curve(&reference, &current, 0.0);
        let mut bank = default_bank();
        bank[CURVE..].copy_from_slice(&c);
        let mut eq = MatchEq::new(48_000.0);
        eq.set_bank(&bank);
        let matched: Vec<f32> = noise(96_000, None)
            .into_iter()
            .map(|x| eq.process(x, x, None).0)
            .collect();
        let after = curve(&reference, &learn(&matched), 0.0);
        // What is left to correct is small where the sound was heard.
        for (i, left) in after.iter().enumerate().take(28).skip(8) {
            assert!(left.abs() < 1.5, "{} Hz: {left}", band_hz(i));
        }
        assert!(c[17] > 4.0, "{}", c[17]);
    }

    #[test]
    fn nothing_learned_is_flat_and_apply_scales_the_curve() {
        assert_eq!(curve(&[UNKNOWN; BANDS], &[-20.0; BANDS], 0.0), [0.0; BANDS]);
        let mut eq = MatchEq::new(48_000.0);
        let mut bank = default_bank();
        for i in 10..25 {
            bank[CURVE + i] = 6.0;
        }
        eq.set_bank(&bank);
        assert!((eq.response_db(1_000.0) - 6.0).abs() < 0.5);
        let mut v: Vec<f32> = PARAMS.iter().map(|p| p.default).collect();
        v[idx::APPLY] = -50.0;
        eq.set(&v);
        assert!((eq.response_db(1_000.0) + 3.0).abs() < 0.3);
    }
}

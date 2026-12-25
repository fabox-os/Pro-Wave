//! Compressor (Logic: Compressor), with six models and a side chain.
//!
//! The models differ in how they hear the level and how they move:
//! - **Platinum Digital** hears peaks (or RMS) and follows the settings exactly;
//! - **Studio VCA** hears RMS;
//! - **Studio FET** listens to its own output, is quicker and adds a little odd harmonics;
//! - **Vintage VCA** hears RMS, releases slower after long reductions and adds second harmonic;
//! - **Vintage FET** listens to its output, is very quick and colours more;
//! - **Vintage Opto** hears RMS, starts slowly, releases in two stages and has a wide knee.
// The channel (or line) number indexes several arrays at once.
#![allow(clippy::needless_range_loop)]

use crate::dsp::{db_to_gain, gain_to_db, one_pole, Biquad, Shape, Smooth};
use crate::{p, pl, ParamInfo, Processor};

pub mod idx {
    pub const THRESHOLD: usize = 0;
    pub const RATIO: usize = 1;
    pub const ATTACK: usize = 2;
    pub const RELEASE: usize = 3;
    pub const MAKE_UP: usize = 4;
    pub const KNEE: usize = 5;
    pub const MODEL: usize = 6;
    pub const AUTO_GAIN: usize = 7;
    pub const SIDE_CHAIN: usize = 8;
    pub const SIDE_FILTER: usize = 9;
    pub const DETECTOR: usize = 10;
    pub const DISTORTION: usize = 11;
    pub const LIMITER: usize = 12;
    pub const LIMITER_THRESHOLD: usize = 13;
    pub const MIX: usize = 14;
}

pub const PARAMS: [ParamInfo; 15] = [
    p("Threshold", -60.0, 0.0, -18.0, "dB"),
    p("Ratio", 1.0, 20.0, 3.0, ":1"),
    pl("Attack", 0.1, 100.0, 10.0, "ms"),
    pl("Release", 10.0, 1_000.0, 120.0, "ms"),
    p("Make-up", 0.0, 24.0, 0.0, "dB"),
    p("Knee", 0.0, 1.0, 0.5, ""),
    p("Model", 0.0, 5.0, 0.0, ""),
    p("Auto Gain", 0.0, 2.0, 0.0, ""),
    p("Side Chain", 0.0, 256.0, 0.0, ""),
    pl("Side Chain Filter", 20.0, 2_000.0, 20.0, "Hz"),
    p("Detector", 0.0, 1.0, 0.0, ""),
    p("Distortion", 0.0, 3.0, 0.0, ""),
    p("Limiter", 0.0, 1.0, 0.0, ""),
    p("Limiter Threshold", -24.0, 0.0, -1.0, "dB"),
    p("Mix", 0.0, 100.0, 100.0, "%"),
];

pub const MODELS: [&str; 6] = [
    "Platinum Digital",
    "Studio VCA",
    "Studio FET",
    "Vintage VCA",
    "Vintage FET",
    "Vintage Opto",
];
pub const AUTO_GAINS: [&str; 3] = ["Off", "0 dB", "-12 dB"];
pub const DETECTORS: [&str; 2] = ["Peak", "RMS"];
pub const DISTORTIONS: [&str; 4] = ["Off", "Soft", "Hard", "Clip"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Platinum,
    StudioVca,
    StudioFet,
    VintageVca,
    VintageFet,
    Opto,
}

impl Model {
    pub fn from_param(v: f32) -> Model {
        match v.round() as i32 {
            1 => Model::StudioVca,
            2 => Model::StudioFet,
            3 => Model::VintageVca,
            4 => Model::VintageFet,
            5 => Model::Opto,
            _ => Model::Platinum,
        }
    }

    /// Whether the model listens to its own output.
    fn feedback(self) -> bool {
        matches!(self, Model::StudioFet | Model::VintageFet)
    }

    fn attack_factor(self) -> f32 {
        match self {
            Model::StudioFet => 0.3,
            Model::VintageFet => 0.12,
            _ => 1.0,
        }
    }

    /// (second harmonic, drive) of the model's colour.
    fn colour(self) -> (f32, f32) {
        match self {
            Model::StudioFet => (0.0, 0.25),
            Model::VintageVca => (0.06, 0.1),
            Model::VintageFet => (0.04, 0.6),
            Model::Opto => (0.03, 0.15),
            _ => (0.0, 0.0),
        }
    }
}

/// The static curve: the gain reduction in dB for a level, with a knee `knee` dB wide.
pub fn reduction_for(level_db: f32, threshold: f32, ratio: f32, knee: f32) -> f32 {
    let over = level_db - threshold;
    let slope = 1.0 - 1.0 / ratio.max(1.0);
    if over <= -knee / 2.0 {
        0.0
    } else if over >= knee / 2.0 {
        over * slope
    } else {
        let x = over + knee / 2.0;
        slope * x * x / (2.0 * knee)
    }
}

/// The knee in dB for settings `v` (Opto's is at least 12 dB).
pub fn knee_db(v: &[f32]) -> f32 {
    let knee = v.get(idx::KNEE).copied().unwrap_or(0.5) * 12.0;
    match Model::from_param(v.get(idx::MODEL).copied().unwrap_or(0.0)) {
        Model::Opto => knee.max(12.0),
        _ => knee,
    }
}

/// The make-up gain that Auto Gain adds, in dB.
pub fn auto_gain_db(v: &[f32]) -> f32 {
    let at = match v.get(idx::AUTO_GAIN).copied().unwrap_or(0.0).round() as i32 {
        1 => 0.0,
        2 => -12.0,
        _ => return 0.0,
    };
    reduction_for(at, v[idx::THRESHOLD], v[idx::RATIO], knee_db(v))
}

/// What [`Processor::set`] works out once from the settings, so that no sample does it again.
#[derive(Clone, Copy, Debug)]
struct Coeffs {
    model: Model,
    rms: bool,
    threshold: f32,
    ratio: f32,
    knee: f32,
    /// A linear level at or below this is under the knee for certain: it asks for no reduction,
    /// and its level in dB need not be worked out. A thousandth of a dB below the knee, far
    /// more than the rounding of the logarithm.
    quiet: f32,
    side_filter: bool,
    rms_k: f32,
    attack_k: f32,
    release_k: f32,
    slow_up_k: f32,
    slow_down_k: f32,
    distortion: i32,
    limiter: bool,
    ceiling: f32,
    limit_k: f32,
    mix: f32,
}

impl Coeffs {
    fn new(v: &[f32; 15], sr: f32) -> Self {
        let model = Model::from_param(v[idx::MODEL]);
        let knee = knee_db(v);
        let mut attack = v[idx::ATTACK] * model.attack_factor();
        if model == Model::Opto {
            attack = attack.max(10.0);
        }
        Self {
            model,
            rms: match model {
                Model::Platinum => v[idx::DETECTOR] >= 0.5,
                Model::StudioVca | Model::VintageVca | Model::Opto => true,
                _ => false,
            },
            threshold: v[idx::THRESHOLD],
            ratio: v[idx::RATIO],
            knee,
            quiet: db_to_gain(v[idx::THRESHOLD] - knee / 2.0 - 0.001),
            side_filter: v[idx::SIDE_FILTER] > 20.5,
            rms_k: one_pole(8.0, sr),
            attack_k: one_pole(attack, sr),
            release_k: one_pole(v[idx::RELEASE], sr),
            slow_up_k: one_pole(400.0, sr),
            slow_down_k: one_pole(v[idx::RELEASE] * 8.0, sr),
            distortion: v[idx::DISTORTION].round() as i32,
            limiter: v[idx::LIMITER] >= 0.5,
            ceiling: db_to_gain(v[idx::LIMITER_THRESHOLD]),
            limit_k: one_pole(50.0, sr),
            mix: v[idx::MIX] / 100.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Compressor {
    sr: f32,
    v: [f32; 15],
    c: Coeffs,
    /// Smoothed gain reduction in dB.
    reduction: f32,
    /// A slow second reduction for program-dependent release.
    slow: f32,
    mean_square: f32,
    side: [Biquad; 2],
    heard: [f32; 2],
    limit: f32,
    dc: [[f32; 2]; 2],
    make_up: Smooth,
}

impl Compressor {
    pub fn new(sr: f32) -> Self {
        let v = std::array::from_fn(|i| PARAMS[i].default);
        let mut c = Self {
            sr,
            v,
            c: Coeffs::new(&v, sr),
            reduction: 0.0,
            slow: 0.0,
            mean_square: 0.0,
            side: [Biquad::unity(); 2],
            heard: [0.0; 2],
            limit: 1.0,
            dc: [[0.0; 2]; 2],
            make_up: Smooth::default(),
        };
        c.make_up.time(10.0, sr);
        let v = c.v;
        c.set(&v);
        c
    }

    /// The level the detector hears, linear (the peak of a sine of that RMS).
    #[inline]
    fn level(&mut self, x: [f32; 2]) -> f32 {
        let mut s = x;
        if self.c.side_filter {
            for ch in 0..2 {
                s[ch] = self.side[ch].tick(s[ch]);
            }
        }
        if self.c.rms {
            let square = 0.5 * (s[0] * s[0] + s[1] * s[1]);
            self.mean_square += (square - self.mean_square) * self.c.rms_k;
            // The RMS of a full-scale sine is -3 dB: report it as its peak would.
            self.mean_square.sqrt() * std::f32::consts::SQRT_2
        } else {
            s[0].abs().max(s[1].abs())
        }
    }
}

impl Processor for Compressor {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.v.iter_mut().zip(v) {
            *slot = *x;
        }
        self.c = Coeffs::new(&self.v, self.sr);
        let hz = self.v[idx::SIDE_FILTER];
        for f in self.side.iter_mut() {
            *f = f.retuned(Biquad::make(Shape::High, hz, 0.707, 0.0, self.sr));
        }
        self.make_up
            .aim(db_to_gain(self.v[idx::MAKE_UP] + auto_gain_db(&self.v)));
    }

    fn process(&mut self, l: f32, r: f32, key: Option<(f32, f32)>) -> (f32, f32) {
        let c = self.c;
        let feedback = c.model.feedback() && key.is_none();
        let heard = match key {
            Some((a, b)) => [a, b],
            None if feedback => self.heard,
            None => [l, r],
        };
        let level = self.level(heard);
        let target = if level <= c.quiet {
            0.0
        } else if feedback {
            // Listening to the output, the reduction per dB over the threshold must be
            // ratio - 1 to end on the same curve as listening to the input.
            let over = reduction_for(gain_to_db(level), c.threshold, f32::INFINITY, c.knee);
            over * (c.ratio - 1.0)
        } else {
            reduction_for(gain_to_db(level), c.threshold, c.ratio, c.knee)
        };
        let rising = target > self.reduction;
        let mut k = if rising { c.attack_k } else { c.release_k };
        if feedback {
            // The loop must stay calm however high the ratio.
            k = k.min(0.5 / c.ratio.max(1.0));
        }
        self.reduction += (target - self.reduction) * k;
        self.reduction = self.reduction.clamp(0.0, 100.0);
        let mut reduction = self.reduction;
        if matches!(c.model, Model::VintageVca | Model::Opto) {
            // A long reduction lingers: part of it releases much more slowly.
            let up = self.reduction > self.slow;
            let k = if up { c.slow_up_k } else { c.slow_down_k };
            self.slow += (self.reduction - self.slow) * k;
            reduction = reduction.max(self.slow * 0.6);
        }
        let cell = if reduction == 0.0 {
            1.0
        } else {
            db_to_gain(-reduction)
        };
        let gain = cell * self.make_up.next();
        let mut out = [l * gain, r * gain];
        // Feedback models hear what leaves the gain cell, before make-up.
        self.heard = [l * cell, r * cell];
        let (even, drive) = c.model.colour();
        for ch in 0..2 {
            let mut y = out[ch];
            if drive > 0.0 {
                let g = 1.0 + drive;
                y = y * (1.0 - drive) + (y * g).tanh() / g * drive;
            }
            if even > 0.0 {
                let harmonic = y * y * even;
                let [last_in, last_out] = self.dc[ch];
                let blocked = harmonic - last_in + 0.995 * last_out;
                self.dc[ch] = [harmonic, blocked];
                y += blocked;
            }
            out[ch] = match c.distortion {
                1 => (y * 1.2).tanh() / 1.2,
                2 => (y * 3.0).tanh() / 2.0,
                3 => y.clamp(-1.0, 1.0),
                _ => y,
            };
        }
        if c.limiter {
            let peak = out[0].abs().max(out[1].abs());
            let want = (c.ceiling / peak.max(1e-9)).min(1.0);
            self.limit = if want < self.limit {
                want
            } else {
                self.limit + (want - self.limit) * c.limit_k
            };
            out = [out[0] * self.limit, out[1] * self.limit];
        }
        (
            l * (1.0 - c.mix) + out[0] * c.mix,
            r * (1.0 - c.mix) + out[1] * c.mix,
        )
    }

    fn reset(&mut self) {
        self.reduction = 0.0;
        self.slow = 0.0;
        self.mean_square = 0.0;
        self.side = self.side.map(Biquad::cleared);
        self.heard = [0.0; 2];
        self.limit = 1.0;
        self.dc = [[0.0; 2]; 2];
        self.make_up.reset();
    }

    fn reduction_db(&self) -> f32 {
        self.reduction
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
#[path = "compressor_reference_tests.rs"]
mod reference_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{rms, sine, tone, with};

    fn comp(set: &[(usize, f32)]) -> Compressor {
        let mut s = vec![
            (idx::THRESHOLD, -24.0),
            (idx::RATIO, 4.0),
            (idx::ATTACK, 2.0),
            (idx::RELEASE, 100.0),
        ];
        s.extend_from_slice(set);
        with(Compressor::new(48_000.0), &PARAMS, &s)
    }

    fn run(c: &mut Compressor, amp: f32, secs: f32) -> Vec<f32> {
        sine(1_000.0, secs, amp, 48_000.0)
            .into_iter()
            .map(|x| c.process(x, x, None).0)
            .collect()
    }

    /// Output level in dB of a steady tone at `db` below full scale.
    fn settled(set: &[(usize, f32)], db: f32) -> f32 {
        let mut c = comp(set);
        let out = run(&mut c, db_to_gain(db), 2.0);
        gain_to_db(rms(&out[72_000..]) * std::f32::consts::SQRT_2)
    }

    #[test]
    fn every_model_compresses_about_the_same_at_rest() {
        for m in 0..MODELS.len() {
            let set = [(idx::MODEL, m as f32)];
            let loud = settled(&set, -6.0);
            // 18 dB over a 4:1 threshold leaves 4.5 dB over it.
            assert!((loud + 19.5).abs() < 3.5, "{}: {loud}", MODELS[m]);
            let quiet = settled(&set, -40.0);
            assert!((quiet + 40.0).abs() < 1.0, "{}: {quiet}", MODELS[m]);
        }
    }

    #[test]
    fn the_models_move_differently() {
        let shape = |m: f32| {
            let mut c = comp(&[(idx::MODEL, m), (idx::ATTACK, 20.0)]);
            run(&mut c, 0.8, 0.02);
            c.reduction_db()
        };
        let platinum = shape(0.0);
        assert!(shape(4.0) > platinum * 1.3, "the vintage FET is quick");
        for a in 0..MODELS.len() {
            for b in a + 1..MODELS.len() {
                let out = |m: usize| {
                    let mut c = comp(&[(idx::MODEL, m as f32)]);
                    run(&mut c, 0.8, 0.2)
                };
                assert!(
                    out(a)
                        .iter()
                        .zip(&out(b))
                        .any(|(x, y)| (x - y).abs() > 1e-3),
                    "{a} and {b}"
                );
            }
        }
    }

    #[test]
    fn a_side_chain_ducks_a_quiet_sound() {
        let mut c = comp(&[]);
        let mut last = 0.0f32;
        let out: Vec<f32> = sine(1_000.0, 0.5, 0.05, 48_000.0)
            .into_iter()
            .map(|x| {
                last = x;
                c.process(x, x, Some((0.9, 0.9))).0
            })
            .collect();
        let level = rms(&out[12_000..]) / (0.05 / 2f32.sqrt());
        assert!(level < 0.2, "{level}");
    }

    #[test]
    fn auto_gain_limiter_mix_and_distortion() {
        let loud = settled(&[(idx::AUTO_GAIN, 1.0)], -6.0);
        assert!(loud > settled(&[], -6.0) + 10.0, "{loud}");
        let limited = settled(
            &[
                (idx::MAKE_UP, 24.0),
                (idx::LIMITER, 1.0),
                (idx::LIMITER_THRESHOLD, -6.0),
            ],
            -6.0,
        );
        assert!(limited < -5.0, "{limited}");
        assert!((settled(&[(idx::MIX, 0.0)], -6.0) + 6.0).abs() < 0.2);
        let mut c = comp(&[(idx::DISTORTION, 2.0)]);
        let out = run(&mut c, 0.9, 1.0);
        assert!(tone(&out[24_000..], 3_000.0, 48_000.0) > 0.001);
    }

    #[test]
    fn the_side_chain_filter_ignores_the_lows() {
        let reduction = |hz: f32| {
            let mut c = comp(&[(idx::SIDE_FILTER, 500.0)]);
            for x in sine(hz, 0.5, 0.8, 48_000.0) {
                c.process(x, x, None);
            }
            c.reduction_db()
        };
        assert!(reduction(50.0) < 1.0);
        assert!(reduction(2_000.0) > 8.0);
    }
}

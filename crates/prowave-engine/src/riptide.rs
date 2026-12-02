//! Riptide: a frequency shifter, as an Audio FX slot effect.
//!
//! Logic Pro equivalent: Frequency Shifter (the Pitch group). Every frequency in the sound is
//! moved up or down by the same number of hertz, not the same ratio, so a note's harmonics stop
//! being whole multiples of it: small shifts make a slow, swirling phase, large ones make bells
//! and robots. The code is written from scratch.
//!
//! - **Shift:** -1000 to +1000 Hz. A sound at 440 Hz shifted by +100 Hz comes out at 540 Hz.
//! - **Feedback:** how much of the shifted sound goes back in (0 to 90 %), so it is shifted
//!   again and again: a rising or falling barber-pole of repeats.
//! - **Mix / Output:** blend with the unshifted sound, and the level after it.
//!
//! How it works: a Hilbert filter (a 255-tap Kaiser-windowed FIR) turns the sound into a pair
//! 90 degrees apart, and the pair is rotated by a turning angle, which moves every frequency at
//! once (single-sideband modulation). The filter delays the sound by 127 samples, so the effect
//! reports that to the mixer, which delays every other strip to match. Above about 400 Hz the
//! unwanted mirror image is 60 dB under the shifted sound or lower; below about 200 Hz the filter
//! is not accurate and a weaker mirrored copy is heard, so the shifter is meant for the middle
//! and high range of a sound.
//!
//! Everything is allocation free after the effect is made and safe for any parameter value.
use std::f32::consts::TAU;

/// Parameter numbers.
pub mod idx {
    pub const SHIFT: usize = 0;
    pub const FEEDBACK: usize = 1;
    pub const MIX: usize = 2;
    pub const OUTPUT: usize = 3;
    pub const COUNT: usize = 4;
}

/// The largest shift either way, in Hz.
pub const MAX_SHIFT: f32 = 1_000.0;
/// The most feedback, as a fraction.
pub const MAX_FEEDBACK: f32 = 0.9;
/// The filter: `TAPS` long, so the sound is delayed by `DELAY` samples.
const TAPS: usize = 255;
pub const DELAY: usize = (TAPS - 1) / 2;
/// The window's shape (the Kaiser beta).
const BETA: f64 = 5.0;
/// A power of two at least `TAPS` long: the sound is kept in a ring of this size.
const RING: usize = 256;
/// Odd taps on one side of the centre: 1, 3, ... DELAY.
const ODD: usize = DELAY.div_ceil(2);

/// Zeroth-order modified Bessel function (the Kaiser window needs it).
fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..60 {
        term *= (x / (2.0 * f64::from(k))).powi(2);
        sum += term;
        if term < sum * 1e-18 {
            break;
        }
    }
    sum
}

/// The Hilbert filter's weights for the odd distances 1, 3, 5, ... from the centre.
fn weights() -> [f32; ODD] {
    let mut w = [0.0; ODD];
    let m = DELAY as f64;
    for (j, slot) in w.iter_mut().enumerate() {
        let k = (2 * j + 1) as f64;
        let ideal = 2.0 / (std::f64::consts::PI * k);
        let ratio = k / m;
        let window = bessel_i0(BETA * (1.0 - ratio * ratio).max(0.0).sqrt()) / bessel_i0(BETA);
        *slot = (ideal * window) as f32;
    }
    w
}

/// One side's memory: what goes through the filter (the input plus the feedback), the input
/// itself (to mix with, as late as the shifted sound) and the last shifted sample.
#[derive(Clone, Debug)]
struct Side {
    fed: [f32; RING],
    raw: [f32; RING],
    last: f32,
}

impl Side {
    fn new() -> Self {
        Self {
            fed: [0.0; RING],
            raw: [0.0; RING],
            last: 0.0,
        }
    }
}

/// The state of one Riptide.
#[derive(Clone, Debug)]
pub(crate) struct RiptideState {
    weights: [f32; ODD],
    sides: [Side; 2],
    /// Where the next sample goes in the rings.
    at: usize,
    /// The rotation angle, in turns (0 to 1), and how far it turns each sample.
    angle: f32,
    inc: f32,
    feedback: f32,
    mix: f32,
    output: f32,
}

impl RiptideState {
    pub(crate) fn new() -> Self {
        Self {
            weights: weights(),
            sides: [Side::new(), Side::new()],
            at: 0,
            angle: 0.0,
            inc: 0.0,
            feedback: 0.0,
            mix: 1.0,
            output: 1.0,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.sides = [Side::new(), Side::new()];
        self.at = 0;
        self.angle = 0.0;
    }

    /// Moves the dials: `pr` are the parameters, `sr` the sample rate.
    pub(crate) fn retune(&mut self, pr: &[f32; crate::fx::MAX_FX_PARAMS], sr: f32) {
        let num = |v: f32, lo: f32, hi: f32, default: f32| {
            if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                default
            }
        };
        self.inc = num(pr[idx::SHIFT], -MAX_SHIFT, MAX_SHIFT, 0.0) / sr.max(1.0);
        self.feedback = num(pr[idx::FEEDBACK], 0.0, 100.0 * MAX_FEEDBACK, 0.0) * 0.01;
        self.mix = num(pr[idx::MIX], 0.0, 100.0, 100.0) * 0.01;
        self.output = 10f32.powf(num(pr[idx::OUTPUT], -24.0, 12.0, 0.0) / 20.0);
    }

    /// One channel: takes `x` in; gives the unshifted sound and the shifted sound of `DELAY`
    /// samples ago, both from the same moment.
    #[inline]
    fn shift(&mut self, ch: usize, x: f32, sin: f32, cos: f32) -> (f32, f32) {
        let at = self.at;
        let side = &mut self.sides[ch];
        side.fed[at] = x + self.feedback * side.last;
        side.raw[at] = x;
        let centre = at.wrapping_sub(DELAY) & (RING - 1);
        let mut quad = 0.0;
        for (j, w) in self.weights.iter().enumerate() {
            let k = 2 * j + 1;
            let after = side.fed[centre.wrapping_add(k) & (RING - 1)];
            let before = side.fed[centre.wrapping_sub(k) & (RING - 1)];
            quad += w * (before - after);
        }
        let shifted = side.fed[centre] * cos - quad * sin;
        side.last = shifted;
        (side.raw[centre], shifted)
    }

    /// One stereo sample through the whole effect.
    #[inline]
    pub(crate) fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let (sin, cos) = (TAU * self.angle).sin_cos();
        self.angle += self.inc;
        self.angle -= self.angle.floor();
        let (dry_l, wet_l) = self.shift(0, l, sin, cos);
        let (dry_r, wet_r) = self.shift(1, r, sin, cos);
        self.at = (self.at + 1) & (RING - 1);
        let blend = |dry: f32, wet: f32| (dry + (wet - dry) * self.mix) * self.output;
        (blend(dry_l, wet_l), blend(dry_r, wet_r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::{Fx, FxKind};

    const SR: f32 = 48_000.0;

    fn fx(set: &[(usize, f32)]) -> Fx {
        let mut p = FxKind::FreqShift.defaults();
        for (i, v) in set {
            p[*i] = *v;
        }
        Fx::new(FxKind::FreqShift, p, false, SR)
    }

    fn tone(hz: f32, amp: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| amp * (TAU * ((hz as f64 * i as f64 / SR as f64) % 1.0) as f32).sin())
            .collect()
    }

    fn run(e: &mut Fx, x: &[f32]) -> Vec<f32> {
        x.iter().map(|&v| e.process(v, v).0).collect()
    }

    /// The level of `hz` in `x` (a single-bin transform), as an amplitude.
    fn level(x: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, v) in x.iter().enumerate() {
            let a = std::f64::consts::TAU * (hz as f64 * i as f64 / SR as f64);
            re += f64::from(*v) * a.cos();
            im += f64::from(*v) * a.sin();
        }
        (2.0 * (re * re + im * im).sqrt() / x.len() as f64) as f32
    }

    fn db(x: f32) -> f32 {
        20.0 * x.max(1e-9).log10()
    }

    #[test]
    fn the_filter_delays_the_sound_and_a_zero_shift_passes_it_on_unchanged() {
        let mut e = fx(&[]);
        let x = tone(1_000.0, 0.5, 4_800);
        let out = run(&mut e, &x);
        for i in DELAY..x.len() {
            assert!((out[i] - x[i - DELAY]).abs() < 1e-6, "{i}");
        }
        assert!(out[..DELAY].iter().all(|v| v.abs() < 1e-6));
    }

    #[test]
    fn every_frequency_moves_by_the_same_number_of_hertz() {
        for (shift, from, to, image) in [
            (100.0, 1_000.0, 1_100.0, 900.0),
            (-100.0, 1_000.0, 900.0, 1_100.0),
            (250.0, 3_000.0, 3_250.0, 2_750.0),
            (-400.0, 5_000.0, 4_600.0, 5_400.0),
        ] {
            let mut e = fx(&[(idx::SHIFT, shift)]);
            let out = run(&mut e, &tone(from, 0.5, 48_000));
            let settled = &out[4_800..];
            let (main, mirror, same) = (
                level(settled, to),
                level(settled, image),
                level(settled, from),
            );
            assert!((main - 0.5).abs() < 0.02, "{shift}: {main}");
            assert!(
                db(mirror / main) < -55.0,
                "{shift}: mirror {}",
                db(mirror / main)
            );
            assert!(
                db(same / main) < -55.0,
                "{shift}: original {}",
                db(same / main)
            );
        }
    }

    #[test]
    fn the_mix_blends_the_late_dry_sound_and_the_output_sets_the_level() {
        let x = tone(1_000.0, 0.5, 4_800);
        let mut dry = fx(&[(idx::SHIFT, 300.0), (idx::MIX, 0.0)]);
        let out = run(&mut dry, &x);
        for i in DELAY..x.len() {
            assert!((out[i] - x[i - DELAY]).abs() < 1e-6, "{i}");
        }
        let mut quiet = fx(&[(idx::OUTPUT, -6.0)]);
        let out = run(&mut quiet, &x);
        let ratio = level(&out[2_400..], 1_000.0) / 0.5;
        assert!((db(ratio) + 6.0).abs() < 0.1, "{}", db(ratio));
    }

    #[test]
    fn the_feedback_repeats_the_shift_and_stays_stable() {
        // A burst shifted by +200 Hz with feedback: the second pass sits at +400 Hz.
        let mut e = fx(&[(idx::SHIFT, 200.0), (idx::FEEDBACK, 60.0)]);
        let mut x = tone(2_000.0, 0.4, 24_000);
        x.extend(std::iter::repeat_n(0.0, 24_000));
        let out = run(&mut e, &x);
        assert!(out.iter().all(|v| v.is_finite() && v.abs() < 2.0));
        // While the burst lasts the sound goes round again and again: the first pass at
        // 2200 Hz (0.4), the second at 2400 Hz (0.6 of that), the third at 2600 Hz (0.36).
        let body = &out[9_600..23_000];
        let first = level(body, 2_200.0);
        let second = level(body, 2_400.0);
        let third = level(body, 2_600.0);
        assert!((first - 0.4).abs() < 0.03, "{first}");
        assert!((second - 0.24).abs() < 0.03, "{second}");
        assert!((third - 0.144).abs() < 0.03, "{third}");
        // At the top of the range it still settles.
        let mut loud = fx(&[(idx::SHIFT, 500.0), (idx::FEEDBACK, 90.0)]);
        let noise: Vec<f32> = (0..96_000)
            .map(|i| ((i as u32).wrapping_mul(2_654_435_761) >> 16) as f32 / 32_768.0 - 1.0)
            .collect();
        let out = run(&mut loud, &noise);
        assert!(out.iter().all(|v| v.is_finite() && v.abs() < 50.0));
    }

    #[test]
    fn stereo_sides_are_shifted_alike_and_reset_clears_the_memory() {
        let mut e = fx(&[(idx::SHIFT, 120.0)]);
        let x = tone(1_500.0, 0.4, 9_600);
        for v in &x {
            let (l, r) = e.process(*v, *v);
            assert!((l - r).abs() < 1e-6);
        }
        e.reset();
        for _ in 0..DELAY {
            assert_eq!(e.process(0.0, 0.0), (0.0, 0.0));
        }
    }

    #[test]
    fn the_filter_weights_are_odd_symmetric_and_small_at_the_ends() {
        let w = weights();
        assert_eq!(w.len(), 64);
        assert!(
            (w[0] - std::f32::consts::FRAC_2_PI).abs() < 0.01,
            "{}",
            w[0]
        );
        assert!(w[w.len() - 1].abs() < 0.001);
        assert!(w.windows(2).all(|p| p[0].abs() > p[1].abs()));
    }
}

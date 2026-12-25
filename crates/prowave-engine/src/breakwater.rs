//! Breakwater: a soft clipper, as an Audio FX slot effect.
//!
//! Logic Pro equivalent: Clip Distortion (the Distortion group), used the way a mastering
//! engineer uses a clipper: to shave the highest peaks off a mix so it can be louder, without a
//! limiter's pumping. A breakwater takes the force of the waves at the harbour mouth; this one
//! takes the peaks. The code is written from scratch.
//!
//! - **Drive:** gain into the clipper, 0 to 24 dB.
//! - **Ceiling:** the level the peaks are held under, -12 to 0 dB.
//! - **Knee:** how it clips. 0 % is a hard clip (the wave is cut flat at the ceiling); more
//!   begins rounding the wave earlier and more gently (at 100 % anything above 20 % of the ceiling
//!   is already bending).
//! - **Mix / Output:** blend with the unclipped sound, and the level after it.
//!
//! The clipper works at four times the sample rate: a clipped wave has harmonics far above the
//! original sound, and at the normal rate those would fold back down as harsh, inharmonic
//! alias tones. The sound is raised to four times the rate, clipped, and brought back down through
//! a filter that removes everything above the top of the band. The two filters delay the sound by
//! 24 samples, which the effect reports to the mixer. Below the knee the sound passes through
//! unchanged (within the filters' tiny ripple). The output stays at the ceiling, except that the
//! filter that brings it back down can overshoot a hard clip by up to about a decibel and a half
//! (the ringing of a flat-topped wave; a softer Knee overshoots less).
//!
//! Everything is allocation free after the effect is made and safe for any parameter value.
use prowave_fx::dsp::kernels::{dot, fir_lanes};
use std::f64::consts::PI;

/// Parameter numbers.
pub mod idx {
    pub const DRIVE: usize = 0;
    pub const CEILING: usize = 1;
    pub const KNEE: usize = 2;
    pub const MIX: usize = 3;
    pub const OUTPUT: usize = 4;
    pub const COUNT: usize = 5;
}

/// The clipper runs this many times faster than the project.
const FACTOR: usize = 4;
/// The anti-alias filter's length at the fast rate. `TAPS - 1` is a multiple of `FACTOR`, so
/// the delay (both filters together) is a whole number of project samples.
const TAPS: usize = 97;
/// How many project samples the effect delays the sound by.
pub const DELAY: usize = (TAPS - 1) / FACTOR;
/// Taps of the longest of the `FACTOR` phases of the interpolator.
const PHASE_TAPS: usize = TAPS.div_ceil(FACTOR);
/// A power of two at least `TAPS` long: the clipped samples are kept in a ring of this size.
const RING: usize = 128;
/// The Kaiser window's beta (about 60 dB of attenuation above the band).
const BETA: f64 = 5.65;

/// Zeroth-order modified Bessel function.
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

/// The low-pass filter at the fast rate, cutting off at 0.43 of the project rate (so the audible
/// band is kept and everything above half the project rate is gone by the end of its slope).
fn filter() -> [f32; TAPS] {
    let mut h = [0.0f32; TAPS];
    let m = (TAPS - 1) as f64 / 2.0;
    // Cut-off in cycles per fast-rate sample.
    let fc = 0.43 / FACTOR as f64;
    for (i, slot) in h.iter_mut().enumerate() {
        let n = i as f64 - m;
        let sinc = if n.abs() < 1e-9 {
            2.0 * fc
        } else {
            (2.0 * PI * fc * n).sin() / (PI * n)
        };
        let r = n / m;
        let window = bessel_i0(BETA * (1.0 - r * r).max(0.0).sqrt()) / bessel_i0(BETA);
        *slot = (sinc * window) as f32;
    }
    // Unity gain at DC.
    let sum: f32 = h.iter().sum();
    h.iter_mut().for_each(|v| *v /= sum);
    h
}

/// The clipping curve for a level `x` (1.0 is the ceiling) and the knee threshold `t` (0 to
/// 1): straight up to `t`, then bending smoothly to the ceiling, which it approaches and never
/// passes. Odd: the same for negative levels.
#[inline]
fn clip(x: f32, t: f32) -> f32 {
    let a = x.abs();
    let y = if a <= t {
        a
    } else if t >= 1.0 {
        1.0
    } else {
        let room = 1.0 - t;
        t + room * ((a - t) / room).tanh()
    };
    y.copysign(x)
}

/// One side: the memory of the interpolator and of the clipped samples.
#[derive(Clone, Debug)]
struct Side {
    /// The last `PHASE_TAPS` input samples, newest first.
    input: [f32; PHASE_TAPS],
    /// The clipped samples at the fast rate, newest at the lowest index and written twice
    /// (`i` and `i + RING`), so that the last `TAPS` of them are always in one run.
    clipped: [f32; 2 * RING],
    /// The delayed dry sound (to mix with).
    dry: [f32; DELAY],
}

impl Side {
    fn new() -> Self {
        Self {
            input: [0.0; PHASE_TAPS],
            clipped: [0.0; 2 * RING],
            dry: [0.0; DELAY],
        }
    }
}

/// The state of one Breakwater.
#[derive(Clone, Debug)]
pub(crate) struct BreakwaterState {
    taps: [f32; TAPS],
    /// The same taps by phase: phase `p` uses taps p, p + 4, ...
    phases: [[f32; FACTOR]; PHASE_TAPS],
    sides: [Side; 2],
    /// Where the next clipped sample goes in the ring, and in the dry delay.
    at: usize,
    dry_at: usize,
    /// Gain in, the ceiling as a level, the knee threshold, the blend and the output factor.
    drive: f32,
    ceiling: f32,
    threshold: f32,
    mix: f32,
    output: f32,
}

impl BreakwaterState {
    pub(crate) fn new() -> Self {
        let taps = filter();
        let phases = std::array::from_fn(|k| {
            std::array::from_fn(|p| taps.get(k * FACTOR + p).copied().unwrap_or(0.0))
        });
        Self {
            taps,
            phases,
            sides: [Side::new(), Side::new()],
            at: 0,
            dry_at: 0,
            drive: 1.0,
            ceiling: 1.0,
            threshold: 0.5,
            mix: 1.0,
            output: 1.0,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.sides = [Side::new(), Side::new()];
        self.at = 0;
        self.dry_at = 0;
    }

    /// Moves the dials: `pr` are the parameters.
    pub(crate) fn retune(&mut self, pr: &[f32; crate::fx::MAX_FX_PARAMS]) {
        let num = |v: f32, lo: f32, hi: f32, default: f32| {
            if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                default
            }
        };
        let db = |v: f32| 10f32.powf(v / 20.0);
        self.drive = db(num(pr[idx::DRIVE], 0.0, 24.0, 6.0));
        self.ceiling = db(num(pr[idx::CEILING], -12.0, 0.0, -1.0));
        let knee = num(pr[idx::KNEE], 0.0, 100.0, 50.0) * 0.01;
        self.threshold = 1.0 - 0.8 * knee;
        self.mix = num(pr[idx::MIX], 0.0, 100.0, 100.0) * 0.01;
        self.output = db(num(pr[idx::OUTPUT], -24.0, 12.0, 0.0));
    }

    /// One channel: takes `x` in, gives the clipped sample and the dry one, both `DELAY`
    /// samples late.
    #[inline]
    fn side(&mut self, ch: usize, x: f32) -> (f32, f32) {
        let x = if x.is_finite() { x } else { 0.0 };
        let (drive, ceiling, threshold) = (self.drive, self.ceiling, self.threshold);
        let side = &mut self.sides[ch];
        side.input.copy_within(0..PHASE_TAPS - 1, 1);
        side.input[0] = x * drive / ceiling;
        // The four fast-rate samples of this input sample, one for each phase. Only phase 0
        // reaches the last tap.
        let mut sums = [0.0; FACTOR];
        let last = PHASE_TAPS - 1;
        fir_lanes(&mut sums, &self.phases[..last], &side.input);
        sums[0] += self.phases[last][0] * side.input[last];
        for (p, sum) in sums.into_iter().enumerate() {
            // Zero-stuffing by FACTOR loses that much level; this puts it back.
            let at = RING - 1 - ((self.at + p) & (RING - 1));
            let y = clip(sum * FACTOR as f32, threshold);
            side.clipped[at] = y;
            side.clipped[at + RING] = y;
        }
        // Down to the project rate: the filter, once, over the last `TAPS` fast samples.
        // The output sample sits on the same grid as the input (the first of the four), so
        // the two filters delay it by exactly `DELAY` project samples.
        let newest = RING - 1 - (self.at & (RING - 1));
        let out = dot(&self.taps, &side.clipped[newest..newest + TAPS]);
        let dry = side.dry[self.dry_at];
        side.dry[self.dry_at] = x;
        (out * ceiling, dry)
    }

    /// One stereo sample through the whole effect.
    #[inline]
    pub(crate) fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let (wl, dl) = self.side(0, l);
        let (wr, dr) = self.side(1, r);
        self.at = (self.at + FACTOR) & (RING - 1);
        self.dry_at = (self.dry_at + 1) % DELAY;
        let blend = |dry: f32, wet: f32| (dry + (wet - dry) * self.mix) * self.output;
        (blend(dl, wl), blend(dr, wr))
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::fx::{Fx, FxKind};
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    fn fx(set: &[(usize, f32)]) -> Fx {
        let mut p = FxKind::SoftClip.defaults();
        for (i, v) in set {
            p[*i] = *v;
        }
        Fx::new(FxKind::SoftClip, p, false, SR)
    }

    fn sine(hz: f32, amp: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| amp * (TAU * ((hz as f64 * i as f64 / SR as f64) % 1.0) as f32).sin())
            .collect()
    }

    fn run(e: &mut Fx, x: &[f32]) -> Vec<f32> {
        x.iter().map(|&v| e.process(v, v).0).collect()
    }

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
    fn the_curve_is_straight_then_bends_to_the_ceiling_and_never_passes_it() {
        for t in [0.2f32, 0.5, 0.9] {
            for x in [0.0f32, 0.1, 0.19, 0.49, 0.89] {
                if x <= t {
                    assert_eq!(clip(x, t), x);
                    assert_eq!(clip(-x, t), -x);
                }
            }
            let mut last = 0.0;
            for i in 0..2_000 {
                let y = clip(i as f32 * 0.01, t);
                assert!(y >= last && y <= 1.0, "{t}: {y}");
                last = y;
            }
            // The slope is 1 at the knee (no corner).
            let (a, b) = (clip(t - 1e-3, t), clip(t + 1e-3, t));
            assert!(((b - a) / 2e-3 - 1.0).abs() < 0.01, "{t}");
        }
        assert_eq!(clip(3.0, 1.0), 1.0);
        assert_eq!(clip(-3.0, 1.0), -1.0);
    }

    #[test]
    fn a_quiet_sound_passes_through_unchanged_and_is_delayed_by_the_filters() {
        let mut e = fx(&[(idx::DRIVE, 0.0), (idx::CEILING, 0.0)]);
        let x = sine(1_000.0, 0.1, 9_600);
        let out = run(&mut e, &x);
        let settled = 2_400;
        for i in settled..x.len() {
            assert!(
                (out[i] - x[i - DELAY]).abs() < 0.003,
                "{i}: {} against {}",
                out[i],
                x[i - DELAY]
            );
        }
    }

    #[test]
    fn a_loud_sound_is_held_under_the_ceiling() {
        for (drive, ceiling) in [(12.0, -1.0), (24.0, -6.0), (24.0, 0.0), (6.0, -12.0)] {
            let mut e = fx(&[
                (idx::DRIVE, drive),
                (idx::CEILING, ceiling),
                (idx::KNEE, 0.0),
            ]);
            let out = run(&mut e, &sine(997.0, 1.0, 24_000));
            let top = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let limit = 10f32.powf((ceiling + 1.5) / 20.0);
            assert!(
                top <= limit,
                "drive {drive} ceiling {ceiling}: peak {top} over {limit}"
            );
            // It is clipped, not quiet: the top is close to the ceiling.
            assert!(top > 10f32.powf((ceiling - 1.0) / 20.0), "{ceiling}: {top}");
        }
    }

    #[test]
    fn oversampling_keeps_the_clipped_wave_free_of_alias_tones() {
        // A 9 kHz sine driven hard: its 5th harmonic (45 kHz) would fold to 3 kHz at 48 kHz.
        let n = 24_000;
        let x = sine(9_000.0, 1.0, n);
        let mut e = fx(&[(idx::DRIVE, 18.0), (idx::CEILING, 0.0), (idx::KNEE, 0.0)]);
        let out = run(&mut e, &x);
        let clipped = &out[2_400..];
        let main = level(clipped, 9_000.0);
        let alias = level(clipped, 3_000.0);
        // The same clip with no oversampling, for comparison.
        let naive: Vec<f32> = x.iter().map(|v| clip(v * 7.943, 1.0)).collect();
        let naive_alias = level(&naive[2_400..], 3_000.0) / level(&naive[2_400..], 9_000.0);
        let ours = alias / main;
        assert!(
            naive_alias > 0.01,
            "the plain clip does alias: {naive_alias}"
        );
        assert!(
            db(ours / naive_alias) < -20.0,
            "ours {} dB, plain {} dB",
            db(ours),
            db(naive_alias)
        );
    }

    #[test]
    fn mix_and_output_blend_and_scale() {
        let x = sine(500.0, 0.8, 9_600);
        let mut dry = fx(&[(idx::MIX, 0.0)]);
        let out = run(&mut dry, &x);
        for i in DELAY..x.len() {
            assert!((out[i] - x[i - DELAY]).abs() < 1e-6, "{i}");
        }
        let mut quiet = fx(&[(idx::MIX, 0.0), (idx::OUTPUT, -6.0)]);
        let out = run(&mut quiet, &x);
        let ratio = level(&out[2_400..], 500.0) / 0.8;
        assert!((db(ratio) + 6.0).abs() < 0.1, "{}", db(ratio));
    }

    #[test]
    fn silence_stays_silent_odd_input_is_safe_and_reset_clears_the_memory() {
        let mut e = fx(&[]);
        for _ in 0..2_000 {
            assert_eq!(e.process(0.0, 0.0), (0.0, 0.0));
        }
        let (l, r) = e.process(f32::NAN, f32::INFINITY);
        let _ = (l, r);
        e.reset();
        for _ in 0..200 {
            let (l, r) = e.process(0.0, 0.0);
            assert_eq!((l, r), (0.0, 0.0));
        }
        let taps = filter();
        // Unity at DC, symmetric (linear phase).
        assert!((taps.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        for i in 0..TAPS {
            assert!((taps[i] - taps[TAPS - 1 - i]).abs() < 1e-7);
        }
        assert_eq!(DELAY, 24);
    }
}

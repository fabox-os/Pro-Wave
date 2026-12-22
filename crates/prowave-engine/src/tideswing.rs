//! Tideswing: a stereo auto-pan, as an Audio FX slot effect.
//!
//! Logic Pro equivalent: the idea of Tremolo's pan mode (the Modulation group). The sound
//! swings from side to side on a slow wave, like a tide coming in and going out. The code is
//! written from scratch.
//!
//! - **Rate:** swings per second, 0.05 to 20 Hz.
//! - **Depth:** how far from the middle it swings (100 % reaches the hard left and right).
//! - **Shape:** 0 Sine, 1 Triangle, 2 Soft Square (it stays on a side for a while, then moves).
//! - **Offset:** moves the middle of the swing to one side (-100 % hard left, +100 % hard right).
//! - **Mix:** blend with the unswung sound.
//!
//! The pan law is equal power with the middle at unity: a sound in the middle is untouched and
//! a sound on one side is 3 dB louder, so the loudness stays the same as it moves. The pan
//! position is smoothed over a few milliseconds, so turning Depth or Offset (or a square wave's
//! edge) never clicks. With Depth and Offset at zero the sound passes through unchanged.
//! Everything is allocation free and safe for any parameter value.
use std::f32::consts::{FRAC_PI_4, TAU};

/// Parameter numbers.
pub mod idx {
    pub const RATE: usize = 0;
    pub const DEPTH: usize = 1;
    pub const SHAPE: usize = 2;
    pub const OFFSET: usize = 3;
    pub const MIX: usize = 4;
    pub const COUNT: usize = 5;
}

/// The lowest and highest Rate, in Hz.
pub const MIN_RATE: f32 = 0.05;
pub const MAX_RATE: f32 = 20.0;
/// How long the pan takes to follow a change, in seconds.
const FOLLOW_SECS: f32 = 0.004;

/// The shape of the swing: -1 to +1 for a phase from 0 to 1 (it starts in the middle going
/// right).
fn wave(shape: u8, phase: f32) -> f32 {
    match shape {
        1 => {
            if phase < 0.25 {
                4.0 * phase
            } else if phase < 0.75 {
                2.0 - 4.0 * phase
            } else {
                4.0 * phase - 4.0
            }
        }
        2 => {
            let s = (TAU * phase).sin();
            (4.0 * s).tanh() / 4.0f32.tanh()
        }
        _ => (TAU * phase).sin(),
    }
}

/// The names of the shapes, in order of the Shape dial.
pub const SHAPES: [&str; 3] = ["Sine", "Triangle", "Soft Square"];

/// The state of one Tideswing.
#[derive(Clone, Debug)]
pub(crate) struct TideswingState {
    /// Where in the wave it is, 0 to 1, and how far it moves each sample.
    phase: f32,
    inc: f32,
    depth: f32,
    shape: u8,
    offset: f32,
    mix: f32,
    /// The pan position now (-1 left to +1 right) and how fast it follows the wave.
    pan: f32,
    follow: f32,
}

impl TideswingState {
    pub(crate) fn new() -> Self {
        Self {
            phase: 0.0,
            inc: 0.0,
            depth: 0.0,
            shape: 0,
            offset: 0.0,
            mix: 1.0,
            pan: 0.0,
            follow: 1.0,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.phase = 0.0;
        self.pan = self.offset;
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
        let sr = sr.max(1.0);
        self.inc = num(pr[idx::RATE], MIN_RATE, MAX_RATE, 1.0) / sr;
        self.depth = num(pr[idx::DEPTH], 0.0, 100.0, 50.0) * 0.01;
        self.shape = num(pr[idx::SHAPE], 0.0, 2.0, 0.0).round() as u8;
        self.offset = num(pr[idx::OFFSET], -100.0, 100.0, 0.0) * 0.01;
        self.mix = num(pr[idx::MIX], 0.0, 100.0, 100.0) * 0.01;
        self.follow = 1.0 - (-1.0 / (FOLLOW_SECS * sr)).exp();
    }

    /// One stereo sample through the whole effect.
    #[inline]
    pub(crate) fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        self.phase += self.inc;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let target = (self.offset + self.depth * wave(self.shape, self.phase)).clamp(-1.0, 1.0);
        self.pan += (target - self.pan) * self.follow;
        // Equal power, unity in the middle: cos and sin of an angle from 0 (left) to a quarter
        // turn (right), times the square root of two.
        let angle = (self.pan + 1.0) * FRAC_PI_4;
        let (gr, gl) = angle.sin_cos();
        let (gl, gr) = (gl * std::f32::consts::SQRT_2, gr * std::f32::consts::SQRT_2);
        if self.mix >= 1.0 {
            (l * gl, r * gr)
        } else {
            (l + (l * gl - l) * self.mix, r + (r * gr - r) * self.mix)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::{Fx, FxKind};

    const SR: f32 = 48_000.0;

    fn fx(set: &[(usize, f32)]) -> Fx {
        let mut p = FxKind::AutoPan.defaults();
        for (i, v) in set {
            p[*i] = *v;
        }
        Fx::new(FxKind::AutoPan, p, false, SR)
    }

    #[test]
    fn with_no_depth_and_no_offset_the_sound_passes_through() {
        let mut e = fx(&[(idx::DEPTH, 0.0)]);
        for i in 0..4_800 {
            let (l, r) = (0.5 * (i as f32 * 0.05).sin(), 0.3 * (i as f32 * 0.07).cos());
            let (a, b) = e.process(l, r);
            assert!((a - l).abs() < 1e-5 && (b - r).abs() < 1e-5, "{i}");
        }
    }

    #[test]
    fn a_steady_sound_swings_from_side_to_side_at_constant_power() {
        let mut e = fx(&[(idx::RATE, 2.0), (idx::DEPTH, 100.0)]);
        let (mut left_top, mut right_top, mut min_power, mut max_power) = (0f32, 0f32, 9f32, 0f32);
        for _ in 0..(SR as usize) {
            let (a, b) = e.process(1.0, 1.0);
            left_top = left_top.max(a);
            right_top = right_top.max(b);
            let power = a * a + b * b;
            min_power = min_power.min(power);
            max_power = max_power.max(power);
        }
        // Each side gets the whole (and 3 dB more) at its end of the swing.
        assert!(
            left_top > 1.38 && right_top > 1.38,
            "{left_top} {right_top}"
        );
        // The total power stays at 2 (the two sides at unity) the whole way.
        assert!(
            (min_power - 2.0).abs() < 0.02 && (max_power - 2.0).abs() < 0.02,
            "{min_power} {max_power}"
        );
    }

    #[test]
    fn the_offset_moves_the_middle_and_the_mix_blends() {
        let mut hard_left = fx(&[(idx::DEPTH, 0.0), (idx::OFFSET, -100.0)]);
        let mut last = (0.0, 0.0);
        for _ in 0..4_800 {
            last = hard_left.process(1.0, 1.0);
        }
        assert!(last.0 > 1.41 && last.1.abs() < 1e-3, "{last:?}");
        let mut dry = fx(&[(idx::DEPTH, 100.0), (idx::OFFSET, -100.0), (idx::MIX, 0.0)]);
        for _ in 0..4_800 {
            assert_eq!(dry.process(0.7, -0.2), (0.7, -0.2));
        }
    }

    #[test]
    fn the_three_shapes_are_waves_that_start_in_the_middle() {
        for shape in 0..3u8 {
            assert!(wave(shape, 0.0).abs() < 1e-6, "{shape}");
            assert!((wave(shape, 0.25) - 1.0).abs() < 1e-3, "{shape}");
            assert!((wave(shape, 0.75) + 1.0).abs() < 1e-3, "{shape}");
            assert!(wave(shape, 0.5).abs() < 1e-5, "{shape}");
        }
        // The soft square spends longer near the ends than the sine.
        assert!(wave(2, 0.15) > wave(0, 0.15));
    }

    #[test]
    fn a_change_of_depth_moves_the_pan_smoothly() {
        let mut e = fx(&[(idx::DEPTH, 0.0), (idx::OFFSET, -100.0)]);
        for _ in 0..4_800 {
            e.process(1.0, 1.0);
        }
        let mut s = TideswingState::new();
        let mut p = FxKind::AutoPan.defaults();
        p[idx::DEPTH] = 0.0;
        p[idx::OFFSET] = -100.0;
        s.retune(&p, SR);
        for _ in 0..4_800 {
            s.process(1.0, 1.0);
        }
        // Jump to hard right: no sample step is larger than a few percent.
        p[idx::OFFSET] = 100.0;
        s.retune(&p, SR);
        let mut prev = s.process(1.0, 1.0);
        for _ in 0..2_000 {
            let now = s.process(1.0, 1.0);
            assert!((now.0 - prev.0).abs() < 0.05 && (now.1 - prev.1).abs() < 0.05);
            prev = now;
        }
        assert!(prev.1 > 1.40 && prev.0 < 0.1, "{prev:?}");
        s.reset();
    }
}

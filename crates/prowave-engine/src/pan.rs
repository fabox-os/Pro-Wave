//! The strip's pan law: Logic's Balance knob, or its Stereo Pan with a position and a width.

use std::f32::consts::{FRAC_PI_4, SQRT_2};

/// The gains a strip plays its two channels with: `[left to left, right to right, left to
/// right, right to left]`.
///
/// `width` is `None` for Balance: the knob fades one side down and the other up (equal power,
/// unity at the centre) and never moves a channel to the other side.
///
/// With `Some(width)` (Stereo Pan) the left and right channels are each placed with an
/// equal-power law: the left one at `pan - width`, the right one at `pan + width`, both kept
/// inside -1..=1. A width of 1 around a centred knob leaves the sound as it is, 0 puts both
/// channels on the knob's position, and a negative width swaps them.
pub fn pan_gains(gain: f32, pan: f32, width: Option<f32>) -> [f32; 4] {
    let angle = |p: f32| (p.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
    let pan = if pan.is_finite() { pan } else { 0.0 };
    match width {
        None => {
            let a = angle(pan);
            [gain * a.cos() * SQRT_2, gain * a.sin() * SQRT_2, 0.0, 0.0]
        }
        Some(width) => {
            let width = if width.is_finite() {
                width.clamp(-1.0, 1.0)
            } else {
                1.0
            };
            let (l, r) = (angle(pan - width), angle(pan + width));
            // Each channel keeps its own level when it is hard on its side.
            [
                gain * l.cos(),
                gain * r.sin(),
                gain * l.sin(),
                gain * r.cos(),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f32; 4], b: [f32; 4]) {
        for (x, y) in a.iter().zip(&b) {
            assert!((x - y).abs() < 1e-5, "{a:?} {b:?}");
        }
    }

    #[test]
    fn balance_is_unity_in_the_centre_and_never_crosses_the_channels() {
        near(pan_gains(1.0, 0.0, None), [1.0, 1.0, 0.0, 0.0]);
        near(pan_gains(1.0, 1.0, None), [0.0, SQRT_2, 0.0, 0.0]);
    }

    #[test]
    fn stereo_pan_at_full_width_and_centre_changes_nothing() {
        near(pan_gains(0.5, 0.0, Some(1.0)), [0.5, 0.5, 0.0, 0.0]);
    }

    #[test]
    fn a_negative_width_swaps_the_channels_and_zero_width_is_mono() {
        near(pan_gains(1.0, 0.0, Some(-1.0)), [0.0, 0.0, 1.0, 1.0]);
        let [ll, rr, lr, rl] = pan_gains(1.0, 0.0, Some(0.0));
        assert!((ll - rl).abs() < 1e-6 && (lr - rr).abs() < 1e-6);
    }

    #[test]
    fn stereo_pan_hard_left_puts_the_right_channel_on_the_left_too() {
        // Both channels end up on the left: nothing comes out of the right.
        let [ll, rr, lr, rl] = pan_gains(1.0, -1.0, Some(0.0));
        assert!((ll - 1.0).abs() < 1e-6 && (rl - 1.0).abs() < 1e-6);
        assert!(rr.abs() < 1e-6 && lr.abs() < 1e-6);
    }
}

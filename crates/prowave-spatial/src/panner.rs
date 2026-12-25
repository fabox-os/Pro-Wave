//! The room panner: how much of a sound at a place each speaker of the 7.1.2 bed plays.
//!
//! The speakers lie in rows: front (L C R), sides (Lss Rss), back (Lrs Rrs), and the two top
//! side speakers overhead. A sound is faded with equal power between the two rows around it,
//! along its row between the two speakers around it, and between the floor and the top.

use crate::{BED_CHANNELS, LFE};
use std::f32::consts::FRAC_PI_2;

const L: usize = 0;
const R: usize = 1;
const C: usize = 2;
const LSS: usize = 4;
const RSS: usize = 5;
const LRS: usize = 6;
const RRS: usize = 7;
const LTS: usize = 8;
const RTS: usize = 9;

/// The equal-power gains of the two ends of a fade, `at` from 0 (first) to 1 (second).
fn pair(at: f32) -> (f32, f32) {
    // The quarter circle's cosine is not exactly zero at its end in 32 bits.
    let at = at.clamp(0.0, 1.0);
    if at >= 1.0 {
        (0.0, 1.0)
    } else {
        ((at * FRAC_PI_2).cos(), (at * FRAC_PI_2).sin())
    }
}

/// The gains of a point source, and of a source of `size` 0..1 spread towards all speakers
/// but the LFE. Their squares add up to 1; the LFE gets nothing.
pub fn gains(position: [f32; 3], size: f32) -> [f32; BED_CHANNELS] {
    let finite = |v: f32, lo: f32| if v.is_finite() { v.clamp(lo, 1.0) } else { 0.0 };
    let [x, y, z] = [
        finite(position[0], -1.0),
        finite(position[1], -1.0),
        finite(position[2], 0.0),
    ];
    let mut g = [0.0; BED_CHANNELS];
    let (floor, top) = pair(z);
    let (top_left, top_right) = pair((x + 1.0) / 2.0);
    g[LTS] = top * top_left;
    g[RTS] = top * top_right;
    // From the side row towards the front or the back row.
    let (side, end) = pair(y.abs());
    let (left, right) = pair((x + 1.0) / 2.0);
    g[LSS] = floor * side * left;
    g[RSS] = floor * side * right;
    if y >= 0.0 {
        // The front row has a centre speaker.
        if x <= 0.0 {
            let (a, b) = pair(x + 1.0);
            g[L] = floor * end * a;
            g[C] = floor * end * b;
        } else {
            let (a, b) = pair(x);
            g[C] = floor * end * a;
            g[R] = floor * end * b;
        }
    } else {
        g[LRS] = floor * end * left;
        g[RRS] = floor * end * right;
    }
    let size = finite(size, 0.0);
    if size > 0.0 {
        let each = 1.0 / ((BED_CHANNELS - 1) as f32).sqrt();
        let mut power = 0.0;
        for (i, g) in g.iter_mut().enumerate() {
            if i != LFE {
                *g += (each - *g) * size;
                power += *g * *g;
            }
        }
        let norm = power.sqrt().recip();
        g.iter_mut().for_each(|g| *g *= norm);
    }
    g
}

/// The gains a two channel strip in the bed plays with: `[left channel, right channel]`, each
/// to the ten speakers, `lfe` of the two halves going to the LFE.
pub fn stereo_gains(
    left: [f32; 3],
    right: [f32; 3],
    size: f32,
    lfe: f32,
) -> [[f32; BED_CHANNELS]; 2] {
    let lfe = if lfe.is_finite() {
        lfe.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut out = [gains(left, size), gains(right, size)];
    for g in out.iter_mut() {
        g[LFE] = lfe * 0.5;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SPEAKERS;

    fn power(g: &[f32]) -> f32 {
        g.iter().map(|g| g * g).sum()
    }

    #[test]
    fn a_sound_on_a_speaker_comes_from_that_speaker_only() {
        for (i, s) in SPEAKERS.iter().enumerate() {
            if i == LFE {
                continue;
            }
            let g = gains(s.position, 0.0);
            for (k, g) in g.iter().enumerate() {
                let want = if k == i { 1.0 } else { 0.0 };
                assert!((g - want).abs() < 1e-6, "{} at {k}: {g}", s.label);
            }
        }
    }

    #[test]
    fn the_power_stays_the_same_all_over_the_room() {
        for x in -4..=4 {
            for y in -4..=4 {
                for z in 0..=4 {
                    for size in [0.0, 0.3, 1.0] {
                        let p = [x as f32 / 4.0, y as f32 / 4.0, z as f32 / 4.0];
                        let g = gains(p, size);
                        assert!((power(&g) - 1.0).abs() < 1e-5, "{p:?} {size}: {g:?}");
                        assert_eq!(g[LFE], 0.0);
                        assert!(g.iter().all(|g| *g >= 0.0));
                    }
                }
            }
        }
    }

    #[test]
    fn moving_right_up_and_back_moves_the_level_there() {
        let half = gains([0.5, 1.0, 0.0], 0.0);
        assert!(half[C] > 0.6 && half[R] > 0.6 && half[L] == 0.0);
        let back = gains([0.0, -0.5, 0.0], 0.0);
        assert!(back[LRS] > 0.4 && back[LSS] > 0.4 && back[C] == 0.0);
        let high = gains([-1.0, 1.0, 0.5], 0.0);
        assert!(high[L] > 0.6 && high[LTS] > 0.6 && high[RTS] == 0.0);
        let big = gains([-1.0, 1.0, 0.0], 1.0);
        assert!((big[L] - big[RRS]).abs() < 1e-6 && big[RTS] > 0.3);
    }

    #[test]
    fn broken_values_give_finite_gains() {
        let g = gains([f32::NAN, f32::INFINITY, -3.0], f32::NAN);
        assert!(g.iter().all(|g| g.is_finite()));
        assert!((power(&g) - 1.0).abs() < 1e-5);
        let s = stereo_gains([-1.0, 1.0, 0.0], [1.0, 1.0, 0.0], 0.0, f32::NAN);
        assert_eq!((s[0][L], s[1][R], s[0][LFE]), (1.0, 1.0, 0.0));
    }
}

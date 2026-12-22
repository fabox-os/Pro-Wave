//! The bed's ten speakers heard on headphones.
//!
//! Each speaker is a source around a spherical head: the far ear hears it later (Woodworth's
//! formula for the time between the ears) and duller (the one pole, one zero head shadow of
//! C. P. Brown and R. O. Duda, "A Structural Model for Binaural Sound Synthesis", 1998). No
//! measured ear responses are used, so it places left, right and, less clearly, height, but
//! front and back sound alike.

use crate::{BED_CHANNELS, LFE, SPEAKERS};
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};

/// Head radius in metres and the speed of sound in metres a second.
const HEAD: f32 = 0.0875;
const SOUND: f32 = 343.0;
/// The head shadow's least high frequency gain, and the angle where it is.
const SHADOW_MIN: f32 = 0.1;
const SHADOW_ANGLE: f32 = 150.0 * PI / 180.0;
/// Samples of the delay lines: the longest delay between the ears is 0.66 ms.
const LINE: usize = 256;
/// The LFE has no direction: both ears get this much of it.
const LFE_GAIN: f32 = 0.5;

#[derive(Clone, Copy, Default)]
struct Ear {
    delay: usize,
    frac: f32,
    b0: f32,
    b1: f32,
    a1: f32,
    x1: f32,
    y1: f32,
}

impl Ear {
    /// The ear that sees the source `angle` away from where it points.
    fn new(angle: f32, sample_rate: f32) -> Self {
        let around = HEAD / SOUND;
        let itd = if angle < FRAC_PI_2 {
            -around * angle.cos()
        } else {
            around * (angle - FRAC_PI_2)
        };
        let samples = ((itd + around) * sample_rate).clamp(0.0, (LINE - 2) as f32);
        let alpha =
            1.0 + SHADOW_MIN / 2.0 + (1.0 - SHADOW_MIN / 2.0) * (angle / SHADOW_ANGLE * PI).cos();
        let beta = 2.0 * SOUND / HEAD;
        let k = 2.0 * sample_rate;
        Self {
            delay: samples as usize,
            frac: samples.fract(),
            b0: (alpha * k + beta) / (k + beta),
            b1: (beta - alpha * k) / (k + beta),
            a1: (beta - k) / (k + beta),
            x1: 0.0,
            y1: 0.0,
        }
    }

    #[inline]
    fn tick(&mut self, line: &[f32; LINE], at: usize) -> f32 {
        let read = |back: usize| line[(at + LINE - back) % LINE];
        let x = read(self.delay) * (1.0 - self.frac) + read(self.delay + 1) * self.frac;
        let y = self.b0 * x + self.b1 * self.x1 - self.a1 * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }
}

#[derive(Clone, Copy)]
struct Source {
    line: [f32; LINE],
    left: Ear,
    right: Ear,
}

/// The state of the headphone rendering of the bed. Making it allocates; [`Binaural::tick`]
/// does not.
pub struct Binaural {
    sources: Vec<Source>,
    at: usize,
}

impl Binaural {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() {
            sample_rate.clamp(8_000.0, 384_000.0)
        } else {
            48_000.0
        };
        let sources = SPEAKERS
            .iter()
            .map(|s| {
                let [x, y, z] = s.position;
                let length = (x * x + y * y + z * z).sqrt().max(1e-6);
                // The ears point straight left and right.
                let angle = |ear: f32| (ear * x / length).clamp(-1.0, 1.0).acos();
                Source {
                    line: [0.0; LINE],
                    left: Ear::new(angle(-1.0), sample_rate),
                    right: Ear::new(angle(1.0), sample_rate),
                }
            })
            .collect();
        Self { sources, at: 0 }
    }

    /// One sample of the ten speakers as the two ears hear it.
    pub fn tick(&mut self, bed: &[f32; BED_CHANNELS]) -> (f32, f32) {
        self.at = (self.at + 1) % LINE;
        let (mut l, mut r) = (0.0, 0.0);
        for (i, (s, x)) in self.sources.iter_mut().zip(bed).enumerate() {
            if i == LFE {
                l += x * LFE_GAIN;
                r += x * LFE_GAIN;
                continue;
            }
            s.line[self.at] = *x;
            l += s.left.tick(&s.line, self.at);
            r += s.right.tick(&s.line, self.at);
        }
        (l * FRAC_1_SQRT_2, r * FRAC_1_SQRT_2)
    }
}

/// One sample of the ten speakers folded down to two (ITU-R BS.775's -3 dB for the centre
/// and the surrounds; the LFE is left out, as usual).
pub(crate) fn fold_down(bed: &[f32; BED_CHANNELS]) -> (f32, f32) {
    let [l, r, c, _lfe, lss, rss, lrs, rrs, lts, rts] = *bed;
    let k = FRAC_1_SQRT_2;
    (l + k * (c + lss + lrs + lts), r + k * (c + rss + rrs + rts))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ears' signals for `n` samples of `x` on speaker `speaker`.
    fn hear(speaker: usize, n: usize, x: impl Fn(usize) -> f32) -> (Vec<f32>, Vec<f32>) {
        let mut b = Binaural::new(48_000.0);
        (0..n)
            .map(|i| {
                let mut bed = [0.0; BED_CHANNELS];
                bed[speaker] = x(i);
                b.tick(&bed)
            })
            .unzip()
    }

    fn first_loud(v: &[f32]) -> usize {
        v.iter().position(|v| v.abs() > 1e-4).unwrap_or(v.len())
    }

    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|v| v * v).sum::<f32>() / v.len() as f32).sqrt()
    }

    #[test]
    fn a_side_speaker_reaches_the_far_ear_later_and_duller() {
        let (l, r) = hear(4, 512, |i| if i == 0 { 1.0 } else { 0.0 });
        let between = first_loud(&r) - first_loud(&l);
        // Woodworth: a/c (pi/2 + 1) = 0.66 ms = 31.5 samples at 48 kHz.
        assert!((30..=33).contains(&between), "{between}");
        let tone = |f: f32| move |i: usize| (i as f32 * f / 48_000.0 * 2.0 * PI).sin();
        let at = |f: f32| {
            let (l, r) = hear(4, 9600, tone(f));
            (rms(&l[4800..]), rms(&r[4800..]))
        };
        let (low_l, low_r) = at(100.0);
        let (high_l, high_r) = at(8_000.0);
        assert!((low_l / low_r - 1.0).abs() < 0.1, "{low_l} {low_r}");
        assert!(high_l / high_r > 3.0, "{high_l} {high_r}");
    }

    #[test]
    fn the_centre_and_the_lfe_sound_the_same_in_both_ears() {
        for speaker in [2, LFE] {
            let (l, r) = hear(speaker, 256, |i| ((i * 7) % 13) as f32 / 13.0 - 0.5);
            assert_eq!(l, r);
            assert!(rms(&l) > 0.05);
        }
    }

    #[test]
    fn the_fold_down_keeps_sides_on_their_side() {
        let mut bed = [0.0; BED_CHANNELS];
        bed[6] = 1.0;
        assert_eq!(fold_down(&bed), (FRAC_1_SQRT_2, 0.0));
        bed = [0.0; BED_CHANNELS];
        bed[2] = 1.0;
        bed[LFE] = 1.0;
        assert_eq!(fold_down(&bed), (FRAC_1_SQRT_2, FRAC_1_SQRT_2));
    }
}

//! The synthesized drums, one sample at a time: oscillators and noise in the manner of the
//! classic analogue machines, and no recordings.

use std::f32::consts::{PI, TAU};

use super::{PadKind, Voice};

/// A one-pole filter's memory.
#[derive(Clone, Copy, Default)]
pub(super) struct OnePole(pub(super) f32);

impl OnePole {
    #[inline]
    pub(super) fn low(&mut self, x: f32, k: f32) -> f32 {
        self.0 += (x - self.0) * k;
        self.0
    }
    #[inline]
    pub(super) fn high(&mut self, x: f32, k: f32) -> f32 {
        x - self.low(x, k)
    }
}

/// The one-pole coefficient for a corner of `hz` at `sr`.
pub(super) fn corner(hz: f32, sr: f32) -> f32 {
    1.0 - (-TAU * hz.min(sr * 0.45) / sr).exp()
}

/// The frequencies of the six oscillators of the metallic sound, in Hz (the classic ratios).
const METAL: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];

/// The metallic mix: six square oscillators at the classic ratios.
fn metal(v: &mut Voice, sr: f32) -> f32 {
    let mut sum = 0.0;
    for (k, hz) in METAL.iter().enumerate() {
        v.ph[k] += TAU * hz * v.tune_ratio * 1.6 / sr;
        if v.ph[k] > TAU {
            v.ph[k] -= TAU;
        }
        sum += if v.ph[k] < PI { 1.0 } else { -1.0 };
    }
    sum / 6.0
}

/// The next sample of the synthesized voice `v`; sets `v.active` false when the drum is over.
pub(super) fn next(v: &mut Voice, noise: f32, sr: f32) -> f32 {
    let t = v.n as f32 / sr;
    let d = v.decay;
    // 60 dB down: the drum is over.
    let end = |v: &mut Voice, tau: f32| {
        if t > 6.9 * tau {
            v.active = false;
        }
    };
    let step = |ph: &mut f32, hz: f32| {
        *ph += TAU * hz / sr;
        if *ph > TAU {
            *ph -= TAU;
        }
        *ph
    };
    match v.kind {
        PadKind::Kick => {
            let tau = 0.16 * d;
            let base = 46.0 * v.tune_ratio;
            let punch = 1.0 + (2.5 + 3.0 * v.vel) * (-t / 0.035).exp();
            let ph = step(&mut v.ph[0], base * punch);
            let body = ph.sin() * (-t / tau).exp();
            let click = noise * (-t / 0.0025).exp() * 0.35 * v.tone;
            end(v, tau);
            ((body * 1.4 + click).tanh()) * 0.85
        }
        PadKind::Snare => {
            let tau_b = 0.07 * d;
            let tau_n = 0.16 * d;
            let f = 185.0 * v.tune_ratio;
            let drop = 1.0 + 0.4 * (-t / 0.02).exp();
            let a = step(&mut v.ph[0], f * drop).sin();
            let b = step(&mut v.ph[1], f * 1.78 * drop).sin();
            let body = (a * 0.7 + b * 0.4) * (-t / tau_b).exp();
            let hp = v.f1.high(noise, corner(1_800.0, sr));
            let hiss = v.f2.low(hp, corner(9_000.0, sr)) * (-t / tau_n).exp();
            end(v, tau_n);
            (body * (1.0 - 0.4 * v.tone) + hiss * (0.35 + 0.9 * v.tone)) * 0.9
        }
        PadKind::Clap => {
            let tail = 0.18 * d;
            let burst = [0.0, 0.011, 0.022]
                .iter()
                .map(|t0| {
                    if t >= *t0 {
                        (-(t - *t0) / 0.004).exp()
                    } else {
                        0.0
                    }
                })
                .sum::<f32>();
            let env = if t < 0.033 {
                burst * 0.6
            } else {
                0.6 * (-(t - 0.033) / tail).exp()
            };
            let band = v.f2.low(
                v.f1.high(noise, corner(700.0, sr)),
                corner(2_800.0 + 2_000.0 * v.tone, sr),
            );
            end(v, tail + 0.033);
            band * env * 1.8
        }
        PadKind::ClosedHat | PadKind::OpenHat => {
            let tau = if v.kind == PadKind::OpenHat {
                0.32
            } else {
                0.035
            } * d;
            let metal = metal(v, sr) + noise * 0.3;
            let out =
                v.f2.high(v.f1.high(metal, corner(6_500.0, sr)), corner(6_500.0, sr));
            // A little attack so the hit does not click.
            let attack = (t / 0.0008).min(1.0);
            end(v, tau);
            out * (-t / tau).exp() * attack * (0.35 + 0.5 * v.tone) * 7.0
        }
        PadKind::Cymbal => {
            let tau = 0.6 * d;
            let metal = metal(v, sr) * 0.7 + noise * 0.5;
            let out = v.f2.high(
                v.f1.high(metal, corner(3_500.0 + 3_500.0 * v.tone, sr)),
                corner(3_500.0, sr),
            );
            let attack = (t / 0.002).min(1.0);
            end(v, tau);
            out * (-t / tau).exp() * attack * 0.45 * 5.0
        }
        PadKind::Tom => {
            let tau = 0.26 * d;
            let base = 105.0 * v.tune_ratio;
            let drop = 1.0 + 0.9 * (-t / 0.045).exp();
            let body = step(&mut v.ph[0], base * drop).sin() * (-t / tau).exp();
            let click = noise * (-t / 0.003).exp() * 0.2 * v.tone;
            end(v, tau);
            (body + click) * 0.9
        }
        PadKind::Cowbell => {
            let tau = 0.3 * d;
            let sq = |p: f32| if p.sin() >= 0.0 { 1.0 } else { -1.0 };
            let a = sq(step(&mut v.ph[0], 540.0 * v.tune_ratio));
            let b = sq(step(&mut v.ph[1], 800.0 * v.tune_ratio));
            let band = v.f2.low(
                v.f1.high(a + b, corner(500.0, sr)),
                corner(2_500.0 + 3_000.0 * v.tone, sr),
            );
            let env = 0.6 * (-t / 0.012).exp() + 0.4 * (-t / tau).exp();
            end(v, tau);
            band * env * 0.5
        }
        PadKind::Rim => {
            let tau = 0.012 * d;
            let body = step(&mut v.ph[0], 1_750.0 * v.tune_ratio).sin() * (-t / tau).exp();
            let click = noise * (-t / 0.0015).exp() * 0.3;
            end(v, tau);
            (body * 0.9 + click) * (0.6 + 0.4 * v.tone)
        }
        PadKind::Shaker => {
            let tau = 0.045 * d;
            let hp = v.f1.high(noise, corner(4_000.0 + 4_000.0 * v.tone, sr));
            let out = v.f2.high(hp, corner(3_000.0, sr));
            let attack = (t / 0.012).min(1.0);
            end(v, tau + 0.012);
            out * attack * (-(t - 0.012).max(0.0) / tau).exp() * 0.9
        }
        PadKind::Tambourine => {
            let tau = 0.09 * d;
            let jingles: f32 = [4_100.0, 5_300.0, 6_700.0, 7_900.0, 9_100.0]
                .iter()
                .enumerate()
                .map(|(k, hz)| step(&mut v.ph[k], hz * v.tune_ratio).sin())
                .sum::<f32>()
                / 5.0;
            let hiss = v.f1.high(noise, corner(6_000.0, sr));
            // Two shakes a few milliseconds apart.
            let env = (-t / tau).exp() + 0.6 * (-(t - 0.03).abs() / 0.006).exp();
            end(v, tau);
            (jingles * 0.7 + hiss * (0.3 + 0.5 * v.tone)) * env * 0.45
        }
        PadKind::Conga => {
            let tau = 0.16 * d;
            let base = 220.0 * v.tune_ratio;
            let drop = 1.0 + 0.25 * (-t / 0.02).exp();
            let a = step(&mut v.ph[0], base * drop).sin();
            let b = step(&mut v.ph[1], base * 1.59 * drop).sin() * (-t / (tau * 0.4)).exp();
            let slap = v.f1.high(noise, corner(2_000.0, sr)) * (-t / 0.006).exp() * v.tone;
            end(v, tau);
            ((a + 0.4 * b) * (-t / tau).exp() + slap * 0.6) * 0.6
        }
        PadKind::Woodblock => {
            let tau = 0.028 * d;
            let a = step(&mut v.ph[0], 880.0 * v.tune_ratio).sin();
            let b = step(&mut v.ph[1], 2_210.0 * v.tune_ratio).sin();
            let click = noise * (-t / 0.001).exp() * 0.3 * v.tone;
            end(v, tau);
            ((a + 0.5 * b * v.tone) * (-t / tau).exp() + click) * 0.6
        }
        PadKind::Triangle => {
            let tau = 0.65 * d;
            let out: f32 = [(4_160.0, 1.0), (6_420.0, 0.7), (9_730.0, 0.45)]
                .iter()
                .enumerate()
                .map(|(k, (hz, a))| step(&mut v.ph[k], hz * v.tune_ratio).sin() * a)
                .sum();
            end(v, tau);
            out * (-t / tau).exp() * (0.14 + 0.1 * v.tone)
        }
        PadKind::Empty | PadKind::Sample => {
            v.active = false;
            0.0
        }
    }
}

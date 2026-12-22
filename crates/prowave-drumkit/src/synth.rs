//! Offline synthesis of one strike: a set of decaying vibration modes (the drum head or the
//! cymbal plate) plus filtered noise (stick, beater, snare wires, sizzle).

use std::f32::consts::TAU;

use crate::model::Piece;

/// A small deterministic random generator (xorshift): the same kit sounds the same every time.
pub(crate) struct Rng(u32);

impl Rng {
    pub(crate) fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(2_654_435_761).max(1))
    }

    /// -1 to 1.
    pub(crate) fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// 0 to 1.
    pub(crate) fn unit(&mut self) -> f32 {
        (self.next() + 1.0) * 0.5
    }
}

/// Modes rotated together (the compiler turns the lanes into vector instructions).
const LANES: usize = 8;
/// Frames between two updates of the pitch of a bending mode.
const BEND_EVERY: usize = 32;

/// One vibration: a decaying sine; `t60` is the time to fall 60 dB. `bend` raises the pitch at
/// the start (a struck head is tighter at first).
#[derive(Clone, Copy, Default)]
struct Mode {
    hz: f32,
    amp: f32,
    t60: f32,
    phase: f32,
    bend: f32,
}

/// The modes of one strike, rendered together at the end.
#[derive(Default)]
struct Modes(Vec<Mode>);

impl Modes {
    fn add(&mut self, hz: f32, amp: f32, t60: f32, phase: f32, bend: f32) {
        self.0.push(Mode {
            hz,
            amp,
            t60,
            phase,
            bend,
        });
    }

    /// Adds every mode under the Nyquist frequency to `out`, each as a rotating phasor.
    fn render(&self, out: &mut [f32], sr: f32) {
        let audible: Vec<Mode> = self
            .0
            .iter()
            .copied()
            .filter(|m| m.hz > 0.0 && m.hz < sr * 0.45)
            .collect();
        for group in audible.chunks(LANES) {
            let mut m = [Mode::default(); LANES];
            m[..group.len()].copy_from_slice(group);
            let r = m.map(|m| (-6.9078 / (m.t60.max(0.005) * sr)).exp());
            let mut x = m.map(|m| m.amp * m.phase.cos());
            let mut y = m.map(|m| m.amp * m.phase.sin());
            let (mut c, mut s) = ([0.0f32; LANES], [0.0f32; LANES]);
            for (block, frames) in out.chunks_mut(BEND_EVERY).enumerate() {
                let t = (block * BEND_EVERY) as f32 / sr;
                let settle = (-t / 0.028).exp();
                if block == 0 || (m.iter().any(|m| m.bend != 0.0) && settle > 1e-3) {
                    for k in 0..LANES {
                        let w = TAU * m[k].hz * (1.0 + m[k].bend * settle) / sr;
                        (c[k], s[k]) = (w.cos() * r[k], w.sin() * r[k]);
                    }
                }
                for o in frames {
                    let mut sum = 0.0;
                    for k in 0..LANES {
                        sum += y[k];
                        let next = x[k] * c[k] - y[k] * s[k];
                        y[k] = x[k] * s[k] + y[k] * c[k];
                        x[k] = next;
                    }
                    *o += sum;
                }
            }
        }
    }
}

/// Noise between `low` and `high` Hz (one-pole edges, twice) rising over `attack` and falling
/// 60 dB over `t60`, added to `out`.
#[allow(clippy::too_many_arguments)] // Each argument is one dimension of the noise burst.
fn noise(
    out: &mut [f32],
    sr: f32,
    rng: &mut Rng,
    low: f32,
    high: f32,
    amp: f32,
    attack: f32,
    t60: f32,
) {
    let k = |hz: f32| 1.0 - (-TAU * hz.min(sr * 0.45) / sr).exp();
    let (kl, kh) = (k(low), k(high));
    let (mut a, mut b, mut c, mut d) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let fall = (-6.9078 / (t60.max(0.002) * sr)).exp();
    let mut env = 1.0f32;
    for (n, o) in out.iter_mut().enumerate() {
        let x = rng.next();
        a += (x - a) * kh;
        b += (a - b) * kh;
        c += (b - c) * kl;
        let hp = b - c;
        d += (hp - d) * kl;
        let rise = (n as f32 / (attack * sr).max(1.0)).min(1.0);
        *o += (hp - d) * amp * env * rise;
        env *= fall;
    }
}

/// The vibration ratios of an ideal circular membrane (from its Bessel zeros).
const MEMBRANE: [f32; 10] = [
    1.0, 1.593, 2.136, 2.296, 2.653, 2.918, 3.156, 3.501, 3.600, 4.060,
];

/// A drum head: fundamental `f0`, ring time `t60`, how much the upper modes sound (`bright`).
fn head(modes: &mut Modes, rng: &mut Rng, f0: f32, t60: f32, bright: f32, bend: f32) {
    for (i, ratio) in MEMBRANE.iter().enumerate() {
        let k = i as f32;
        let amp = (-k * (0.9 - 0.6 * bright)).exp() * (1.0 + 0.15 * rng.next());
        let decay = t60 / (1.0 + 0.55 * k);
        let hz = f0 * ratio * (1.0 + 0.004 * rng.next());
        modes.add(hz, amp * 0.5, decay, 0.3 * rng.next(), bend);
    }
}

/// A cymbal: `count` inharmonic modes between `low` and `high` Hz. The mode frequencies come
/// from `shape` (the cymbal), their strengths and phases from `rng` (the strike).
#[allow(clippy::too_many_arguments)] // A cymbal is described by these.
fn plate(
    modes: &mut Modes,
    rng: &mut Rng,
    shape: u32,
    count: usize,
    low: f32,
    high: f32,
    t60: f32,
    bright: f32,
) {
    let mut cymbal = Rng::new(shape);
    for i in 0..count {
        let u = (i as f32 + cymbal.unit()) / count as f32;
        let hz = low * (high / low).powf(u);
        // Higher modes die sooner, and sound more with a harder strike.
        let amp = (0.35 + 0.65 * rng.unit()) * (1.0 - u * (1.0 - bright)) / (count as f32).sqrt();
        let decay = t60 * (1.0 - 0.7 * u);
        modes.add(hz, amp * 1.6, decay, TAU * rng.unit(), 0.0);
    }
}

/// What one take is made of.
pub(crate) struct Strike {
    pub piece: Piece,
    pub articulation: usize,
    pub model: usize,
    /// Velocity layer 0 (soft) to 2 (hard).
    pub layer: usize,
    pub take: usize,
}

/// How long a take is, in seconds.
fn length(s: &Strike) -> f32 {
    match (s.piece, s.articulation) {
        (Piece::Kick, _) => 0.9,
        (Piece::Snare, 1) => 0.2,
        (Piece::Snare, _) => 0.6,
        (Piece::HiHat, 2) => 1.4,
        (Piece::HiHat, _) => 0.2,
        (Piece::HighTom, _) => 0.9,
        (Piece::MidTom, _) => 1.1,
        (Piece::FloorTom, _) => 1.4,
        (Piece::Crash, _) => 2.6,
        (Piece::Ride, _) => 2.4,
    }
}

/// The level the loudest sample of each velocity layer is brought to.
pub(crate) const LAYER_PEAK: [f32; 3] = [0.22, 0.45, 0.8];

/// Synthesizes one take at `sr` Hz, mono, with its peak at the layer's level times the piece's
/// own place in the balance.
pub(crate) fn render(s: &Strike, sr: f32) -> Vec<f32> {
    let n = (length(s) * sr) as usize;
    let mut out = vec![0.0f32; n];
    let hard = s.layer as f32 / 2.0;
    let seed = (s.piece.index() * 1000 + s.articulation * 100 + s.model * 10) as u32;
    let mut rng = Rng::new(seed + 7 * s.layer as u32 + 31 * s.take as u32 + 1);
    let m = s.model.min(2);
    let mut modes = Modes::default();
    let balance = match s.piece {
        Piece::Kick => {
            let f0 = [52.0, 60.0, 47.0][m];
            let t60 = [0.45, 0.3, 0.75][m];
            head(
                &mut modes,
                &mut rng,
                f0,
                t60,
                0.15 + 0.2 * hard,
                0.5 + 0.7 * hard,
            );
            noise(
                &mut out,
                sr,
                &mut rng,
                900.0,
                3_500.0 + 3_000.0 * hard,
                0.25 + 0.9 * hard,
                0.0003,
                0.018,
            );
            noise(&mut out, sr, &mut rng, 80.0, 600.0, 0.5, 0.001, 0.07);
            1.0
        }
        Piece::Snare if s.articulation == 1 => {
            // Side stick: the stick across the rim.
            for (hz, a) in [(420.0, 0.5), (1_180.0, 0.9), (2_350.0, 0.4)] {
                modes.add(hz * (1.0 + 0.01 * rng.next()), a, 0.07, 0.0, 0.0);
            }
            noise(&mut out, sr, &mut rng, 1_500.0, 6_000.0, 0.8, 0.0002, 0.012);
            0.6
        }
        Piece::Snare => {
            let f0 = [200.0, 180.0, 270.0][m];
            let t60 = [0.22, 0.28, 0.16][m];
            let rim = s.articulation == 2;
            head(
                &mut modes,
                &mut rng,
                f0,
                t60,
                0.3 + 0.4 * hard,
                0.12 + 0.1 * hard,
            );
            let wires = [0.9, 0.7, 1.0][m];
            noise(
                &mut out,
                sr,
                &mut rng,
                1_800.0,
                6_000.0 + 5_000.0 * hard,
                wires * 1.6,
                0.0015,
                0.3,
            );
            noise(
                &mut out,
                sr,
                &mut rng,
                3_000.0,
                11_000.0,
                0.6 * hard,
                0.0002,
                0.03,
            );
            if rim {
                for (hz, a) in [(820.0, 0.45), (1_650.0, 0.35), (3_100.0, 0.2)] {
                    modes.add(hz, a, 0.18, 0.0, 0.0);
                }
            }
            0.85
        }
        Piece::HiHat => {
            let (low, t60, level) = match s.articulation {
                0 => (3_200.0, 0.09, 0.5),
                1 => (2_600.0, 0.06, 0.35),
                _ => (2_200.0, 1.1, 0.55),
            };
            let low = low * [1.0, 0.8, 1.25][m];
            plate(
                &mut modes,
                &mut rng,
                500 + m as u32,
                42,
                low,
                15_000.0,
                t60,
                0.4 + 0.5 * hard,
            );
            noise(
                &mut out,
                sr,
                &mut rng,
                6_500.0,
                16_000.0,
                0.7,
                0.0005,
                t60 * 0.8,
            );
            if s.articulation == 1 {
                // The two plates closing.
                noise(&mut out, sr, &mut rng, 500.0, 2_500.0, 0.3, 0.002, 0.03);
            }
            level
        }
        Piece::HighTom | Piece::MidTom | Piece::FloorTom => {
            let f0 = match s.piece {
                Piece::HighTom => 160.0,
                Piece::MidTom => 122.0,
                _ => 84.0,
            } * [1.0, 1.04, 0.96][m];
            let t60 = [0.6, 0.45, 0.75][m]
                * match s.piece {
                    Piece::HighTom => 0.85,
                    Piece::MidTom => 1.0,
                    _ => 1.3,
                };
            head(
                &mut modes,
                &mut rng,
                f0,
                t60,
                0.2 + 0.3 * hard,
                0.08 + 0.12 * hard,
            );
            noise(
                &mut out,
                sr,
                &mut rng,
                1_000.0,
                5_000.0 + 3_000.0 * hard,
                0.2 + 0.5 * hard,
                0.0003,
                0.02,
            );
            0.8
        }
        Piece::Crash => {
            let low = [420.0, 340.0, 280.0][m];
            let t60 = [1.8, 2.3, 2.0][m];
            let top = [13_000.0, 12_000.0, 9_000.0][m];
            plate(
                &mut modes,
                &mut rng,
                600 + m as u32,
                90,
                low,
                top,
                t60,
                0.3 + 0.6 * hard,
            );
            noise(
                &mut out,
                sr,
                &mut rng,
                4_000.0,
                14_000.0,
                0.35 + 0.35 * hard,
                0.006,
                t60 * 0.6,
            );
            0.55
        }
        Piece::Ride => {
            let pitch = [1.0, 0.8, 1.2][m];
            if s.articulation == 1 {
                // The bell: a few strong, long partials.
                for (ratio, a) in [
                    (1.0, 0.7),
                    (1.47, 0.45),
                    (2.09, 0.5),
                    (2.96, 0.35),
                    (4.1, 0.2),
                ] {
                    let hz = 640.0 * pitch * ratio * (1.0 + 0.003 * rng.next());
                    modes.add(hz, a, 2.0 / ratio.sqrt(), 0.0, 0.0);
                }
                plate(
                    &mut modes,
                    &mut rng,
                    700 + m as u32,
                    30,
                    1_500.0 * pitch,
                    9_000.0,
                    1.4,
                    0.4,
                );
                0.55
            } else {
                plate(
                    &mut modes,
                    &mut rng,
                    700 + m as u32,
                    70,
                    380.0 * pitch,
                    11_000.0,
                    2.2,
                    0.2 + 0.5 * hard,
                );
                // The stick's ping.
                for (hz, a) in [(3_150.0, 0.35), (4_720.0, 0.25)] {
                    modes.add(hz * pitch, a, 0.5, 0.0, 0.0);
                }
                noise(
                    &mut out, sr, &mut rng, 5_000.0, 12_000.0, 0.5, 0.0002, 0.025,
                );
                0.45
            }
        }
    };
    modes.render(&mut out, sr);
    // No DC, a fade over the last 30 ms, and the peak where the layer belongs.
    let mut last = 0.0f32;
    let mut held = 0.0f32;
    let keep = 1.0 - (TAU * 20.0 / sr);
    for x in &mut out {
        let y = *x - last + keep * held;
        last = *x;
        held = y;
        *x = y;
    }
    let fade = ((0.03 * sr) as usize).min(n);
    for (i, x) in out.iter_mut().rev().take(fade).enumerate() {
        *x *= i as f32 / fade as f32;
    }
    let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    if peak > 0.0 {
        let g = LAYER_PEAK[s.layer.min(2)] * balance / peak;
        for x in &mut out {
            *x *= g;
        }
    }
    out
}

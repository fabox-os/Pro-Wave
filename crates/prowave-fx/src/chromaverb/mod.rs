//! ChromaVerb: an algorithmic reverb (Logic: ChromaVerb) with fourteen room models, a decay
//! time for each of three bands, modulation, early reflections and an output EQ.
//!
//! The input goes through a predelay and four all-passes into a feedback network of sixteen
//! delay lines mixed by a Hadamard matrix; each line's loop has a low and a high shelf, so
//! each band decays in its own time. Early reflections are taps of the predelayed input.
// The channel (or line) number indexes several arrays at once.
#![allow(clippy::needless_range_loop)]

mod rooms;

pub use rooms::{Room, NAMES, ROOMS};

use crate::dsp::{db_to_gain, Biquad, Line, Shape, Smooth};
use crate::{p, pl, ParamInfo, Processor};
use std::f32::consts::TAU;

pub mod idx {
    pub const ROOM: usize = 0;
    pub const PREDELAY: usize = 1;
    pub const SIZE: usize = 2;
    pub const DECAY: usize = 3;
    pub const ATTACK: usize = 4;
    pub const DENSITY: usize = 5;
    pub const DISTANCE: usize = 6;
    pub const MOD_DEPTH: usize = 7;
    pub const MOD_SPEED: usize = 8;
    pub const LOW_RATIO: usize = 9;
    pub const LOW_FREQ: usize = 10;
    pub const MID_RATIO: usize = 11;
    pub const HIGH_RATIO: usize = 12;
    pub const HIGH_FREQ: usize = 13;
    pub const WIDTH: usize = 14;
    pub const MONO_MAKER: usize = 15;
    pub const FREEZE: usize = 16;
    pub const DRY: usize = 17;
    pub const WET: usize = 18;
    pub const EQ_LOW: usize = 19;
    pub const EQ_HIGH: usize = 20;
}

pub const PARAMS: [ParamInfo; 21] = [
    p("Room Type", 0.0, 13.0, 2.0, ""),
    p("Predelay", 0.0, 250.0, 10.0, "ms"),
    p("Size", 0.0, 100.0, 50.0, "%"),
    pl("Decay", 0.2, 20.0, 2.2, "s"),
    p("Attack", 0.0, 100.0, 20.0, "%"),
    p("Density", 0.0, 100.0, 75.0, "%"),
    p("Distance", 0.0, 100.0, 50.0, "%"),
    p("Mod Depth", 0.0, 100.0, 40.0, "%"),
    pl("Mod Speed", 0.05, 5.0, 0.7, "Hz"),
    p("Low Decay", 0.2, 2.0, 1.0, "x"),
    pl("Low Freq", 60.0, 1_500.0, 300.0, "Hz"),
    p("Mid Decay", 0.2, 2.0, 1.0, "x"),
    p("High Decay", 0.1, 1.5, 1.0, "x"),
    pl("High Freq", 1_500.0, 16_000.0, 6_000.0, "Hz"),
    p("Width", 0.0, 200.0, 100.0, "%"),
    pl("Mono Maker", 20.0, 700.0, 20.0, "Hz"),
    p("Freeze", 0.0, 1.0, 0.0, ""),
    p("Dry", -96.0, 6.0, 0.0, "dB"),
    p("Wet", -96.0, 6.0, -10.0, "dB"),
    p("EQ Low Gain", -18.0, 18.0, 0.0, "dB"),
    p("EQ High Gain", -18.0, 18.0, 0.0, "dB"),
];

const N: usize = 16;
const EARLY: usize = 8;
/// The longest delay of a line in seconds (the biggest room at 100 % Size, with wobble).
const MAX_LINE: f32 = 0.35;
const MAX_PRE: f32 = 0.6;

#[derive(Debug, Clone)]
struct Tank {
    line: Line,
    /// Length in samples.
    len: f32,
    low: Biquad,
    high: Biquad,
    gain: f32,
    phase: f32,
}

#[derive(Debug, Clone)]
struct Allpass {
    line: Line,
    len: f32,
}

impl Allpass {
    #[inline]
    fn tick(&mut self, x: f32, g: f32) -> f32 {
        let delayed = self.line.read(self.len);
        let v = x - g * delayed;
        self.line.push(v);
        delayed + g * v
    }
}

#[derive(Debug, Clone)]
pub struct ChromaVerb {
    sr: f32,
    v: [f32; 21],
    pre: [Line; 2],
    diffusers: [[Allpass; 4]; 2],
    tanks: Vec<Tank>,
    early: [[(f32, f32); EARLY]; 2],
    out_eq: [[Biquad; 2]; 2],
    mono: [Biquad; 2],
    dry: Smooth,
    wet: Smooth,
    predelay: Smooth,
    diffusion: f32,
    wobble: f32,
    step: f32,
}

impl ChromaVerb {
    pub fn new(sr: f32) -> Self {
        let pre = || Line::new((MAX_PRE * sr) as usize);
        let ap = || Allpass {
            line: Line::new((0.04 * sr) as usize),
            len: 1.0,
        };
        let tank = |k: usize| Tank {
            line: Line::new((MAX_LINE * sr) as usize),
            len: 100.0,
            low: Biquad::unity(),
            high: Biquad::unity(),
            gain: 0.5,
            phase: k as f32 / N as f32,
        };
        let smooth = |ms: f32| {
            let mut s = Smooth::default();
            s.time(ms, sr);
            s
        };
        let mut c = Self {
            sr,
            v: std::array::from_fn(|i| PARAMS[i].default),
            pre: [pre(), pre()],
            diffusers: [[ap(), ap(), ap(), ap()], [ap(), ap(), ap(), ap()]],
            tanks: (0..N).map(tank).collect(),
            early: [[(1.0, 0.0); EARLY]; 2],
            out_eq: [[Biquad::unity(); 2]; 2],
            mono: [Biquad::unity(); 2],
            dry: smooth(10.0),
            wet: smooth(10.0),
            predelay: smooth(80.0),
            diffusion: 0.6,
            wobble: 0.0,
            step: 0.0,
        };
        let v = c.v;
        c.set(&v);
        c
    }

    fn retune(&mut self) {
        let v = self.v;
        let sr = self.sr;
        let room = &ROOMS[(v[idx::ROOM].round().max(0.0) as usize).min(ROOMS.len() - 1)];
        // Size runs from a third of the room to all of it.
        let scale = 0.35 + 0.65 * v[idx::SIZE] / 100.0;
        let (lo, hi) = room.delays;
        let decay = v[idx::DECAY] * v[idx::MID_RATIO];
        let freeze = v[idx::FREEZE] >= 0.5;
        for (k, t) in self.tanks.iter_mut().enumerate() {
            // Lengths spread geometrically, with a jitter so no two share a multiple.
            let x = k as f32 / (N - 1) as f32;
            let jitter = 1.0 + 0.031 * ((k * 7 % 11) as f32 / 11.0 - 0.5);
            let ms = lo * (hi / lo).powf(x) * jitter * scale;
            // Whole samples: a still line then loses no highs to interpolation.
            t.len = (ms * 0.001 * sr)
                .round()
                .max(8.0)
                .min((MAX_LINE * sr) * 0.95);
            let seconds = t.len / sr;
            let db = |time: f32| -60.0 * seconds / time.max(0.05);
            let mid = db(decay);
            let low = db(decay * room.low * v[idx::LOW_RATIO]);
            let high = db(decay * room.high * v[idx::HIGH_RATIO]);
            let (mid, low, high) = if freeze {
                (0.0, 0.0, 0.0)
            } else {
                (mid, low - mid, high - mid)
            };
            t.gain = db_to_gain(mid).min(1.0);
            let low_hz = v[idx::LOW_FREQ];
            let high_hz = v[idx::HIGH_FREQ];
            t.low = t.low.retuned(Biquad::make(
                Shape::LowShelf,
                low_hz,
                0.6,
                low.min(24.0),
                sr,
            ));
            t.high = t.high.retuned(Biquad::make(
                Shape::HighShelf,
                high_hz,
                0.6,
                high.max(-60.0),
                sr,
            ));
        }
        for (ch, set) in self.diffusers.iter_mut().enumerate() {
            for (k, ap) in set.iter_mut().enumerate() {
                let base = [4.3, 6.9, 10.7, 17.3][k] * (1.0 + 0.11 * ch as f32);
                ap.len = (base * scale * 0.001 * sr).max(2.0);
            }
        }
        for (ch, taps) in self.early.iter_mut().enumerate() {
            for (k, tap) in taps.iter_mut().enumerate() {
                let x = (k as f32 + 1.0) / EARLY as f32;
                // Irregular, different on each side, fading with time.
                let wobble = 1.0 + 0.23 * (((k + 3 * ch) * 5 % 7) as f32 / 7.0 - 0.5);
                let ms = room.early * scale * x.powf(1.3) * wobble + 1.0;
                let sign = if (k + ch) % 3 == 0 { -1.0 } else { 1.0 };
                *tap = (ms * 0.001 * sr, sign * room.early_level * (1.0 - 0.75 * x));
            }
        }
        let density = v[idx::DENSITY] / 100.0;
        self.diffusion = room.diffusion * (0.35 + 0.65 * density);
        self.wobble = room.wobble * v[idx::MOD_DEPTH] / 100.0 * 0.001 * sr;
        self.step = v[idx::MOD_SPEED] / sr;
        for ch in 0..2 {
            self.out_eq[ch][0] = self.out_eq[ch][0].retuned(Biquad::make(
                Shape::LowShelf,
                150.0,
                0.7,
                v[idx::EQ_LOW],
                sr,
            ));
            self.out_eq[ch][1] = self.out_eq[ch][1].retuned(Biquad::make(
                Shape::HighShelf,
                6_000.0,
                0.7,
                v[idx::EQ_HIGH],
                sr,
            ));
        }
        for m in self.mono.iter_mut() {
            *m = m.retuned(Biquad::make(
                Shape::High,
                v[idx::MONO_MAKER],
                0.707,
                0.0,
                sr,
            ));
        }
        self.dry.aim(db_to_gain(v[idx::DRY]));
        self.wet.aim(db_to_gain(v[idx::WET]));
        let swell = room.swell * scale;
        self.predelay
            .aim((v[idx::PREDELAY] * 0.001 * sr).max(1.0) + swell * 0.001 * sr);
    }
}

/// The 16-point Hadamard transform, scaled to keep the energy.
#[inline]
fn hadamard(x: &mut [f32; N]) {
    let mut h = 1;
    while h < N {
        for i in (0..N).step_by(2 * h) {
            for j in i..i + h {
                let (a, b) = (x[j], x[j + h]);
                x[j] = a + b;
                x[j + h] = a - b;
            }
        }
        h *= 2;
    }
    for v in x.iter_mut() {
        *v *= 0.25;
    }
}

impl Processor for ChromaVerb {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.v.iter_mut().zip(v) {
            *slot = *x;
        }
        self.retune();
    }

    fn process(&mut self, l: f32, r: f32, _key: Option<(f32, f32)>) -> (f32, f32) {
        let v = self.v;
        let freeze = v[idx::FREEZE] >= 0.5;
        let pre = self.predelay.next();
        let distance = v[idx::DISTANCE] / 100.0;
        let early_gain = 1.0 - 0.8 * distance;
        let late_gain = 0.35 + 0.65 * distance;
        self.pre[0].push(l);
        self.pre[1].push(r);
        // Attack: the tail's input builds up over several taps instead of starting at once.
        let attack = v[idx::ATTACK] / 100.0 * 0.12 * self.sr;
        let mut early = [0.0f32; 2];
        let mut inject = [0.0f32; 2];
        for ch in 0..2 {
            for &(at, gain) in &self.early[ch] {
                early[ch] += self.pre[ch].read(pre + at) * gain;
            }
            let mut x = 0.0;
            if attack < 1.0 {
                x = self.pre[ch].read(pre);
            } else {
                for (k, w) in [0.1, 0.2, 0.3, 0.4].into_iter().enumerate() {
                    x += self.pre[ch].read(pre + attack * k as f32 / 3.0) * w;
                }
            }
            if freeze {
                x = 0.0;
            }
            for ap in self.diffusers[ch].iter_mut() {
                x = ap.tick(x, self.diffusion);
            }
            inject[ch] = x;
        }
        let mut taps = [0.0f32; N];
        for (k, t) in self.tanks.iter_mut().enumerate() {
            t.phase += self.step;
            if t.phase >= 1.0 {
                t.phase -= 1.0;
            }
            // Every other line moves, which smears the modes without wobbling the pitch much.
            let out = if k % 2 == 0 && self.wobble > 0.0 && !freeze {
                t.line
                    .read_cubic(t.len + self.wobble * (t.phase * TAU).sin())
            } else {
                t.line.read(t.len)
            };
            taps[k] = if freeze {
                out
            } else {
                t.high.tick(t.low.tick(out)) * t.gain
            };
        }
        let mut wet = [0.0f32; 2];
        for k in 0..N {
            let ch = k % 2;
            let sign = if (k / 2) % 2 == 0 { 1.0 } else { -1.0 };
            wet[ch] += taps[k] * sign;
        }
        wet[0] *= 0.35;
        wet[1] *= 0.35;
        hadamard(&mut taps);
        for (k, t) in self.tanks.iter_mut().enumerate() {
            t.line.push(taps[k] + inject[k % 2] * 0.35);
        }
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let mut s = early[ch] * early_gain * 0.35 + wet[ch] * late_gain;
            for f in self.out_eq[ch].iter_mut() {
                s = f.tick(s);
            }
            out[ch] = s;
        }
        // Width, then everything below Mono Maker to the middle.
        let mid = 0.5 * (out[0] + out[1]);
        let side = 0.5 * (out[0] - out[1]) * v[idx::WIDTH] / 100.0;
        let (mut a, mut b) = (mid + side, mid - side);
        if v[idx::MONO_MAKER] > 20.5 {
            let s = 0.5 * (a - b);
            let first = self.mono[0].tick(s);
            let s = self.mono[1].tick(first);
            let m = 0.5 * (a + b);
            a = m + s;
            b = m - s;
        }
        let (dry, wet_g) = (self.dry.next(), self.wet.next());
        (l * dry + a * wet_g, r * dry + b * wet_g)
    }

    fn reset(&mut self) {
        self.pre.iter_mut().for_each(Line::clear);
        self.diffusers
            .iter_mut()
            .flatten()
            .for_each(|a| a.line.clear());
        for t in self.tanks.iter_mut() {
            t.line.clear();
            t.low = t.low.cleared();
            t.high = t.high.cleared();
        }
        for f in self.out_eq.iter_mut().flatten().chain(self.mono.iter_mut()) {
            *f = f.cleared();
        }
        self.predelay.reset();
        self.dry.reset();
        self.wet.reset();
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::with;

    fn impulse(set: &[(usize, f32)], secs: f32) -> Vec<[f32; 2]> {
        let mut base = vec![(idx::DRY, -96.0), (idx::WET, 0.0)];
        base.extend_from_slice(set);
        let mut fx = with(ChromaVerb::new(48_000.0), &PARAMS, &base);
        (0..(secs * 48_000.0) as usize)
            .map(|i| {
                let x = if i == 0 { 1.0 } else { 0.0 };
                let (l, r) = fx.process(x, x, None);
                [l, r]
            })
            .collect()
    }

    /// RT60 at 1 kHz from the energy decay curve between -5 and -25 dB.
    fn rt60(x: &[[f32; 2]]) -> f32 {
        let mut band = Biquad::make(Shape::Band, 1_000.0, 1.4, 0.0, 48_000.0);
        let x: Vec<f32> = x.iter().map(|v| band.tick(v[0])).collect();
        let mut curve = vec![0.0f64; x.len()];
        let mut sum = 0.0;
        for (i, v) in x.iter().enumerate().rev() {
            sum += f64::from(v * v);
            curve[i] = sum;
        }
        let db = |v: f64| 10.0 * (v / curve[0]).log10();
        let at = |level: f64| curve.iter().position(|&v| db(v) < level).unwrap_or(x.len());
        (at(-25.0) - at(-5.0)) as f32 * 3.0 / 48_000.0
    }

    #[test]
    fn decay_sets_the_reverb_time() {
        for (set, decay) in [(1.0, 1.0), (4.0, 4.0)] {
            let t = rt60(&impulse(
                &[
                    (idx::DECAY, set),
                    (idx::LOW_RATIO, 1.0),
                    (idx::HIGH_RATIO, 1.5),
                ],
                decay * 2.0 + 1.0,
            ));
            assert!(t > decay * 0.6 && t < decay * 1.4, "{set} s gave {t} s");
        }
    }

    #[test]
    fn every_room_sounds_and_dies_away() {
        for room in 0..ROOMS.len() {
            let out = impulse(&[(idx::ROOM, room as f32), (idx::DECAY, 1.0)], 4.0);
            let early: f32 = out[..24_000].iter().map(|v| v[0].abs()).fold(0.0, f32::max);
            let late: f32 = out[168_000..]
                .iter()
                .map(|v| v[0].abs())
                .fold(0.0, f32::max);
            assert!(early > 0.01, "{} is silent: {early}", ROOMS[room].name);
            assert!(
                late < early / 20.0,
                "{} rings on: {early} {late}",
                ROOMS[room].name
            );
            assert!(out.iter().all(|v| v[0].is_finite() && v[0].abs() < 4.0));
        }
    }

    #[test]
    fn high_decay_darkens_the_tail_and_freeze_holds_it() {
        let high = |ratio: f32| {
            let out = impulse(&[(idx::HIGH_RATIO, ratio), (idx::DECAY, 3.0)], 2.0);
            let mut hp = Biquad::make(Shape::High, 8_000.0, 0.7, 0.0, 48_000.0);
            out.iter()
                .map(|v| hp.tick(v[0]))
                .skip(48_000)
                .map(|v| v * v)
                .sum::<f32>()
        };
        assert!(high(0.1) < high(1.5) / 10.0);
        let mut fx = with(ChromaVerb::new(48_000.0), &PARAMS, &[(idx::DRY, -96.0)]);
        for i in 0..48_000 {
            let x = if i < 4_800 {
                (i as f32 * 0.2).sin()
            } else {
                0.0
            };
            fx.process(x, x, None);
        }
        let mut v: Vec<f32> = PARAMS.iter().map(|p| p.default).collect();
        v[idx::FREEZE] = 1.0;
        v[idx::DRY] = -96.0;
        fx.set(&v);
        let energy = |fx: &mut ChromaVerb| {
            (0..48_000)
                .map(|_| fx.process(0.0, 0.0, None).0.powi(2))
                .sum::<f32>()
        };
        let first = energy(&mut fx);
        for _ in 0..3 {
            energy(&mut fx);
        }
        let later = energy(&mut fx);
        assert!(later > first * 0.5, "{first} {later}");
    }
}

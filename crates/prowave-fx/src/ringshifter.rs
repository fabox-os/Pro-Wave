//! Ringshifter: frequency shifting and ring modulation, with an envelope follower and an
//! oscillator on the frequency, and feedback through a delay (Logic: Ringshifter).
use crate::dsp::{db_to_gain, one_pole, Lfo, Line, Smooth, Wave};
use crate::{p, pl, ParamInfo, Processor};
use std::f32::consts::TAU;

pub mod idx {
    pub const MODE: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const FINE: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const DELAY: usize = 4;
    pub const ENV_AMOUNT: usize = 5;
    pub const ATTACK: usize = 6;
    pub const RELEASE: usize = 7;
    pub const LFO_RATE: usize = 8;
    pub const LFO_DEPTH: usize = 9;
    pub const WAVE: usize = 10;
    pub const MIX: usize = 11;
    pub const OUTPUT: usize = 12;
}

pub const PARAMS: [ParamInfo; 13] = [
    p("Mode", 0.0, 3.0, 0.0, ""),
    p("Frequency", -1_000.0, 1_000.0, 50.0, "Hz"),
    p("Fine", -10.0, 10.0, 0.0, "Hz"),
    p("Feedback", 0.0, 90.0, 0.0, "%"),
    pl("Delay", 1.0, 1_000.0, 100.0, "ms"),
    p("Env Amount", -1_000.0, 1_000.0, 0.0, "Hz"),
    pl("Attack", 1.0, 1_000.0, 10.0, "ms"),
    pl("Release", 5.0, 3_000.0, 200.0, "ms"),
    pl("LFO Rate", 0.01, 20.0, 1.0, "Hz"),
    p("LFO Depth", 0.0, 1_000.0, 0.0, "Hz"),
    p("Waveform", 0.0, 5.0, 0.0, ""),
    p("Mix", 0.0, 100.0, 100.0, "%"),
    p("Output", -24.0, 12.0, 0.0, "dB"),
];

pub const MODES: [&str; 4] = [
    "Frequency Shift",
    "Dual Shift",
    "Ring Modulate",
    "Ring + Dry",
];

const A: [f32; 4] = [0.692_387_8, 0.936_065_43, 0.988_229_5, 0.998_748_84];
const B: [f32; 4] = [0.402_192_12, 0.856_171_1, 0.972_290_96, 0.995_288_5];

/// A cascade of second-order all-passes; the two cascades differ by 90 degrees.
#[derive(Clone, Copy, Debug, Default)]
struct Chain {
    x1: [f32; 4],
    x2: [f32; 4],
    y1: [f32; 4],
    y2: [f32; 4],
}

impl Chain {
    #[inline]
    fn tick(&mut self, coeffs: &[f32; 4], mut x: f32) -> f32 {
        for (i, c) in coeffs.iter().enumerate() {
            let a = c * c;
            let y = a * (x + self.y2[i]) - self.x2[i];
            self.x2[i] = self.x1[i];
            self.x1[i] = x;
            self.y2[i] = self.y1[i];
            self.y1[i] = y;
            x = y;
        }
        x
    }
}

/// A signal and its copy 90 degrees behind.
#[derive(Clone, Copy, Debug, Default)]
struct Hilbert {
    a: Chain,
    b: Chain,
    delayed: f32,
}

impl Hilbert {
    #[inline]
    fn tick(&mut self, x: f32) -> (f32, f32) {
        let real = self.delayed;
        self.delayed = self.a.tick(&A, x);
        let imag = self.b.tick(&B, x);
        (real, imag)
    }
}

#[derive(Debug, Clone)]
pub struct Ringshifter {
    sr: f32,
    v: [f32; 13],
    hilbert: [Hilbert; 2],
    delay: [Line; 2],
    phase: f32,
    lfo: Lfo,
    env: f32,
    freq: Smooth,
    mix: Smooth,
    output: Smooth,
}

impl Ringshifter {
    pub fn new(sr: f32) -> Self {
        let line = || Line::new((1.01 * sr) as usize);
        let smooth = |ms: f32| {
            let mut s = Smooth::default();
            s.time(ms, sr);
            s
        };
        Self {
            sr,
            v: std::array::from_fn(|i| PARAMS[i].default),
            hilbert: Default::default(),
            delay: [line(), line()],
            phase: 0.0,
            lfo: Lfo::default(),
            env: 0.0,
            freq: smooth(10.0),
            mix: smooth(10.0),
            output: smooth(10.0),
        }
    }
}

impl Processor for Ringshifter {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.v.iter_mut().zip(v) {
            *slot = *x;
        }
        self.lfo.set_rate(self.v[idx::LFO_RATE], self.sr);
        self.freq.aim(self.v[idx::FREQUENCY] + self.v[idx::FINE]);
        self.mix.aim(self.v[idx::MIX] / 100.0);
        self.output.aim(db_to_gain(self.v[idx::OUTPUT]));
    }

    fn process(&mut self, l: f32, r: f32, key: Option<(f32, f32)>) -> (f32, f32) {
        let v = self.v;
        let (kl, kr) = key.unwrap_or((l, r));
        let level = kl.abs().max(kr.abs());
        let k = one_pole(
            if level > self.env {
                v[idx::ATTACK]
            } else {
                v[idx::RELEASE]
            },
            self.sr,
        );
        self.env += (level - self.env) * k;
        self.lfo.advance();
        let wave = Wave::from_index(v[idx::WAVE]);
        let hz = self.freq.next()
            + v[idx::ENV_AMOUNT] * self.env.min(1.0)
            + v[idx::LFO_DEPTH] * self.lfo.value(wave, 0.0);
        self.phase += hz / self.sr;
        self.phase -= self.phase.floor();
        let (sin, cos) = (self.phase * TAU).sin_cos();
        let mode = (v[idx::MODE].round() as usize).min(3);
        let delay = v[idx::DELAY] * 0.001 * self.sr;
        let feedback = v[idx::FEEDBACK] / 100.0;
        let mix = self.mix.next();
        let gain = self.output.next();
        let input = [l, r];
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let x = input[ch] + self.delay[ch].read(delay) * feedback;
            let wet = match mode {
                2 | 3 => {
                    let m = x * sin;
                    if mode == 3 {
                        0.5 * (m + x)
                    } else {
                        m
                    }
                }
                _ => {
                    let (re, im) = self.hilbert[ch].tick(x);
                    // Dual Shift moves the right side down by what the left goes up.
                    let down = mode == 1 && ch == 1;
                    if down {
                        re * cos - im * sin
                    } else {
                        re * cos + im * sin
                    }
                }
            };
            self.delay[ch].push(wet.clamp(-4.0, 4.0));
            out[ch] = (input[ch] * (1.0 - mix) + wet * mix) * gain;
        }
        (out[0], out[1])
    }

    fn reset(&mut self) {
        self.hilbert = Default::default();
        self.delay.iter_mut().for_each(Line::clear);
        self.phase = 0.0;
        self.env = 0.0;
        self.lfo.reset();
        self.freq.reset();
        self.mix.reset();
        self.output.reset();
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{sine, tone, with};

    fn shifted(set: &[(usize, f32)], right: bool) -> Vec<f32> {
        let mut fx = with(Ringshifter::new(48_000.0), &PARAMS, set);
        let input = sine(440.0, 1.0, 0.5, 48_000.0);
        input
            .iter()
            .map(|&x| {
                let o = fx.process(x, x, None);
                if right {
                    o.1
                } else {
                    o.0
                }
            })
            .skip(24_000)
            .collect()
    }

    #[test]
    fn a_frequency_shift_moves_the_tone_and_leaves_almost_no_image() {
        let out = shifted(&[(idx::FREQUENCY, 100.0)], false);
        let up = tone(&out, 540.0, 48_000.0);
        let image = tone(&out, 340.0, 48_000.0);
        assert!(up > 0.4, "{up}");
        assert!(image < up / 30.0, "image {image} against {up}");
    }

    #[test]
    fn dual_shift_goes_down_on_the_right() {
        let out = shifted(&[(idx::MODE, 1.0), (idx::FREQUENCY, 100.0)], true);
        assert!(tone(&out, 340.0, 48_000.0) > 0.4);
        assert!(tone(&out, 540.0, 48_000.0) < 0.02);
    }

    #[test]
    fn ring_modulation_gives_the_sum_and_the_difference() {
        let out = shifted(&[(idx::MODE, 2.0), (idx::FREQUENCY, 100.0)], false);
        assert!((tone(&out, 540.0, 48_000.0) - 0.25).abs() < 0.03);
        assert!((tone(&out, 340.0, 48_000.0) - 0.25).abs() < 0.03);
        assert!(tone(&out, 440.0, 48_000.0) < 0.02);
    }
}

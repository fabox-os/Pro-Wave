//! AutoFilter: a resonant multimode filter moved by the level of the sound (envelope) and by an
//! oscillator, with drive in front (Logic: AutoFilter).
use crate::dsp::{db_to_gain, one_pole, Lfo, Smooth, Wave};
use crate::{p, pl, ParamInfo, Processor};
use std::f32::consts::PI;

pub mod idx {
    pub const CUTOFF: usize = 0;
    pub const RESONANCE: usize = 1;
    pub const FATNESS: usize = 2;
    pub const SLOPE: usize = 3;
    pub const TYPE: usize = 4;
    pub const THRESHOLD: usize = 5;
    pub const ATTACK: usize = 6;
    pub const RELEASE: usize = 7;
    pub const ENV_MOD: usize = 8;
    pub const LFO_RATE: usize = 9;
    pub const LFO_MOD: usize = 10;
    pub const WAVE: usize = 11;
    pub const RETRIGGER: usize = 12;
    pub const DRIVE: usize = 13;
    pub const MIX: usize = 14;
    pub const OUTPUT: usize = 15;
}

pub const PARAMS: [ParamInfo; 16] = [
    pl("Cutoff", 20.0, 20_000.0, 800.0, "Hz"),
    p("Resonance", 0.0, 100.0, 40.0, "%"),
    p("Fatness", 0.0, 100.0, 50.0, "%"),
    p("Slope", 0.0, 3.0, 1.0, ""),
    p("Type", 0.0, 2.0, 0.0, ""),
    p("Threshold", -60.0, 0.0, -30.0, "dB"),
    pl("Attack", 1.0, 1_000.0, 10.0, "ms"),
    pl("Release", 5.0, 3_000.0, 250.0, "ms"),
    p("Env Cutoff Mod", -100.0, 100.0, 40.0, "%"),
    pl("LFO Rate", 0.01, 20.0, 1.0, "Hz"),
    p("LFO Cutoff Mod", -100.0, 100.0, 0.0, "%"),
    p("Waveform", 0.0, 5.0, 0.0, ""),
    p("Retrigger", 0.0, 1.0, 0.0, ""),
    p("Drive", 0.0, 40.0, 0.0, "dB"),
    p("Mix", 0.0, 100.0, 100.0, "%"),
    p("Output", -24.0, 12.0, 0.0, "dB"),
];

pub const SLOPES: [&str; 4] = ["6 dB", "12 dB", "18 dB", "24 dB"];
pub const TYPES: [&str; 3] = ["Low Pass", "Band Pass", "High Pass"];

/// Octaves the modulators move the cutoff by at 100 %.
const MOD_OCTAVES: f32 = 5.0;

/// A trapezoidal state-variable filter (stable while its cutoff moves every sample).
#[derive(Clone, Copy, Debug, Default)]
struct Svf {
    s1: f32,
    s2: f32,
}

impl Svf {
    #[inline]
    fn tick(&mut self, x: f32, g: f32, k: f32) -> [f32; 3] {
        let a = 1.0 / (1.0 + g * (g + k));
        let hp = (x - self.s1 * (g + k) - self.s2) * a;
        let v1 = g * hp;
        let bp = v1 + self.s1;
        self.s1 = bp + v1;
        let v2 = g * bp;
        let lp = v2 + self.s2;
        self.s2 = lp + v2;
        [lp, bp * k, hp]
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone)]
pub struct AutoFilter {
    sr: f32,
    v: [f32; 16],
    env: f32,
    over: bool,
    lfo: Lfo,
    stages: [[Svf; 2]; 2],
    one_pole: [f32; 2],
    cutoff: Smooth,
    now: f32,
    output: Smooth,
}

impl AutoFilter {
    pub fn new(sr: f32) -> Self {
        let mut cutoff = Smooth::default();
        let mut output = Smooth::default();
        cutoff.time(5.0, sr);
        output.time(10.0, sr);
        Self {
            sr,
            v: std::array::from_fn(|i| PARAMS[i].default),
            env: 0.0,
            over: false,
            lfo: Lfo::default(),
            stages: Default::default(),
            one_pole: [0.0; 2],
            cutoff,
            now: 800.0,
            output,
        }
    }

    /// The cutoff the filter is at now, in Hz.
    pub fn cutoff_now(&self) -> f32 {
        self.now
    }
}

impl Processor for AutoFilter {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.v.iter_mut().zip(v) {
            *slot = *x;
        }
        self.lfo.set_rate(self.v[idx::LFO_RATE], self.sr);
        self.cutoff.aim(self.v[idx::CUTOFF].log2());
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
        let over = self.env > db_to_gain(v[idx::THRESHOLD]);
        if over && !self.over && v[idx::RETRIGGER] >= 0.5 {
            self.lfo.reset();
        }
        self.over = over;
        self.lfo.advance();
        // How far over the threshold, as a share of the threshold's range to full scale.
        let drive_env = if over {
            let db = 20.0 * self.env.max(1e-6).log10();
            ((db - v[idx::THRESHOLD]) / (-v[idx::THRESHOLD]).max(6.0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let wave = Wave::from_index(v[idx::WAVE]);
        let octaves = MOD_OCTAVES
            * (drive_env * v[idx::ENV_MOD] / 100.0
                + self.lfo.value(wave, 0.0) * v[idx::LFO_MOD] / 100.0);
        let hz = 2f32
            .powf(self.cutoff.next() + octaves)
            .clamp(20.0, self.sr * 0.45);
        self.now = hz;
        let g = (PI * hz / self.sr).tan();
        let res = v[idx::RESONANCE] / 100.0;
        let damp = 2.0 - 1.96 * res;
        let slope = v[idx::SLOPE].round() as usize;
        let kind = (v[idx::TYPE].round() as usize).min(2);
        let drive = db_to_gain(v[idx::DRIVE]);
        let fat = v[idx::FATNESS] / 100.0 * res;
        let mix = v[idx::MIX] / 100.0;
        let gain = self.output.next();
        let input = [l, r];
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let dry = input[ch];
            let mut x = dry;
            if v[idx::DRIVE] > 0.0 {
                x = (x * drive).tanh() / drive.tanh().max(0.5);
            }
            // Resonance thins the bass; fatness puts it back.
            x *= 1.0 + fat;
            let mut y = x;
            // Two state-variable sections give 12 or 24 dB, a one-pole adds 6 dB.
            if slope >= 1 {
                y = self.stages[ch][0].tick(y, g, damp)[kind];
            }
            if slope == 3 {
                y = self.stages[ch][1].tick(y, g, 1.4)[kind];
            }
            if slope == 0 || slope == 2 {
                let a = g / (1.0 + g);
                let s = &mut self.one_pole[ch];
                let v1 = (y - *s) * a;
                let lp = v1 + *s;
                *s = lp + v1;
                y = if kind == 2 { y - lp } else { lp };
            }
            out[ch] = (dry * (1.0 - mix) + y * mix) * gain;
        }
        (out[0], out[1])
    }

    fn reset(&mut self) {
        self.env = 0.0;
        self.over = false;
        self.lfo.reset();
        self.stages.iter_mut().flatten().for_each(Svf::clear);
        self.one_pole = [0.0; 2];
        self.cutoff.reset();
        self.output.reset();
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{rms, run_mono, sine, with};

    #[test]
    fn each_type_and_slope_cuts_the_right_side() {
        let level = |hz: f32, set: &[(usize, f32)]| {
            let mut s = vec![
                (idx::CUTOFF, 1_000.0),
                (idx::RESONANCE, 0.0),
                (idx::ENV_MOD, 0.0),
            ];
            s.extend_from_slice(set);
            let mut fx = with(AutoFilter::new(48_000.0), &PARAMS, &s);
            let out = run_mono(&mut fx, &sine(hz, 0.5, 0.25, 48_000.0));
            rms(&out[12_000..]) / (0.25 / 2f32.sqrt())
        };
        assert!(level(8_000.0, &[(idx::SLOPE, 3.0)]) < 0.02);
        assert!(level(100.0, &[(idx::SLOPE, 3.0)]) > 0.7);
        // A steeper slope cuts more.
        assert!(level(4_000.0, &[(idx::SLOPE, 0.0)]) > 3.0 * level(4_000.0, &[(idx::SLOPE, 3.0)]));
        assert!(level(100.0, &[(idx::TYPE, 2.0)]) < 0.05);
        assert!(level(1_000.0, &[(idx::TYPE, 1.0)]) > 3.0 * level(100.0, &[(idx::TYPE, 1.0)]));
    }

    #[test]
    fn a_loud_sound_opens_the_filter() {
        let mut fx = AutoFilter::new(48_000.0);
        let mut v: Vec<f32> = PARAMS.iter().map(|p| p.default).collect();
        v[idx::CUTOFF] = 500.0;
        v[idx::ENV_MOD] = 80.0;
        fx.set(&v);
        for x in sine(200.0, 0.2, 0.001, 48_000.0) {
            fx.process(x, x, None);
        }
        let quiet = fx.cutoff_now();
        for x in sine(200.0, 0.5, 0.8, 48_000.0) {
            fx.process(x, x, None);
        }
        assert!(fx.cutoff_now() > 3.0 * quiet, "{quiet} {}", fx.cutoff_now());
    }
}

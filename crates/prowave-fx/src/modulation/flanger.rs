//! Flanger: a short swept delay fed back, a comb that moves (Logic: Flanger).
use crate::dsp::{db_to_gain, Lfo, Line, Smooth, Wave};
use crate::{p, pl, ParamInfo, Processor};

pub mod idx {
    pub const RATE: usize = 0;
    pub const INTENSITY: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const DELAY: usize = 3;
    pub const PHASE: usize = 4;
    pub const MIX: usize = 5;
    pub const OUTPUT: usize = 6;
}

pub const PARAMS: [ParamInfo; 7] = [
    pl("Speed", 0.01, 10.0, 0.25, "Hz"),
    p("Intensity", 0.0, 100.0, 70.0, "%"),
    p("Feedback", -95.0, 95.0, 50.0, "%"),
    pl("Delay", 0.1, 10.0, 0.8, "ms"),
    p("Stereo Phase", 0.0, 180.0, 90.0, "°"),
    p("Mix", 0.0, 100.0, 50.0, "%"),
    p("Output", -24.0, 12.0, 0.0, "dB"),
];

/// The widest sweep, in ms.
const SWEEP_MS: f32 = 6.0;

#[derive(Debug, Clone)]
pub struct Flanger {
    sr: f32,
    lines: [Line; 2],
    lfo: Lfo,
    base: Smooth,
    depth: Smooth,
    feedback: f32,
    phase: f32,
    mix: Smooth,
    output: Smooth,
}

impl Flanger {
    pub fn new(sr: f32) -> Self {
        let line = || Line::new((0.03 * sr) as usize);
        let smooth = |ms: f32| {
            let mut s = Smooth::default();
            s.time(ms, sr);
            s
        };
        Self {
            sr,
            lines: [line(), line()],
            lfo: Lfo::default(),
            base: smooth(30.0),
            depth: smooth(30.0),
            feedback: 0.0,
            phase: 0.25,
            mix: smooth(10.0),
            output: smooth(10.0),
        }
    }
}

impl Processor for Flanger {
    fn set(&mut self, v: &[f32]) {
        self.lfo.set_rate(v[idx::RATE], self.sr);
        self.base.aim(v[idx::DELAY] * 0.001 * self.sr);
        self.depth
            .aim(v[idx::INTENSITY] / 100.0 * SWEEP_MS * 0.001 * self.sr);
        self.feedback = v[idx::FEEDBACK] / 100.0;
        self.phase = v[idx::PHASE] / 360.0;
        self.mix.aim(v[idx::MIX] / 100.0);
        self.output.aim(db_to_gain(v[idx::OUTPUT]));
    }

    fn process(&mut self, l: f32, r: f32, _key: Option<(f32, f32)>) -> (f32, f32) {
        self.lfo.advance();
        let (base, depth) = (self.base.next(), self.depth.next());
        let (mix, gain) = (self.mix.next(), self.output.next());
        let input = [l, r];
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let m = 0.5 + 0.5 * self.lfo.value(Wave::Triangle, self.phase * ch as f32);
            let wet = self.lines[ch].read((base + depth * m).max(1.0));
            self.lines[ch].push(input[ch] + wet * self.feedback);
            out[ch] = (input[ch] * (1.0 - mix * 0.5) + wet * mix * 0.5) * gain;
        }
        (out[0], out[1])
    }

    fn reset(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.lfo.reset();
        for s in [
            &mut self.base,
            &mut self.depth,
            &mut self.mix,
            &mut self.output,
        ] {
            s.reset();
        }
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{rms, run_mono, sine, with};

    /// A fixed delay (no intensity) makes the comb: the tone whose half period is the delay is
    /// cancelled, the one whose period is the delay is reinforced.
    #[test]
    fn a_still_flanger_is_a_comb_filter() {
        let level = |hz: f32| {
            let mut fx = with(
                Flanger::new(48_000.0),
                &PARAMS,
                &[
                    (idx::INTENSITY, 0.0),
                    (idx::FEEDBACK, 0.0),
                    (idx::DELAY, 1.0),
                    (idx::MIX, 100.0),
                ],
            );
            let out = run_mono(&mut fx, &sine(hz, 0.5, 0.5, 48_000.0));
            rms(&out[12_000..]) / (0.5 / 2f32.sqrt())
        };
        assert!(level(500.0) < 0.1, "{}", level(500.0));
        assert!(level(1_000.0) > 0.9, "{}", level(1_000.0));
    }
}

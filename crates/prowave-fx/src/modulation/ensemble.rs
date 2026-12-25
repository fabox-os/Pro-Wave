//! Ensemble: several chorus voices under three slow oscillators (Logic: Ensemble).
// The channel (or line) number indexes several arrays at once.
#![allow(clippy::needless_range_loop)]

use crate::dsp::{db_to_gain, Lfo, Line, Smooth, Wave};
use crate::{p, pl, ParamInfo, Processor};

pub mod idx {
    pub const RATE1: usize = 0;
    pub const INT1: usize = 1;
    pub const RATE2: usize = 2;
    pub const INT2: usize = 3;
    pub const RATE3: usize = 4;
    pub const INT3: usize = 5;
    pub const VOICES: usize = 6;
    pub const PHASE: usize = 7;
    pub const SPREAD: usize = 8;
    pub const MIX: usize = 9;
    pub const OUTPUT: usize = 10;
}

pub const PARAMS: [ParamInfo; 11] = [
    pl("Rate 1", 0.01, 10.0, 0.18, "Hz"),
    p("Intensity 1", 0.0, 100.0, 60.0, "%"),
    pl("Rate 2", 0.01, 10.0, 0.6, "Hz"),
    p("Intensity 2", 0.0, 100.0, 40.0, "%"),
    pl("Rate 3", 0.01, 20.0, 5.5, "Hz"),
    p("Intensity 3", 0.0, 100.0, 12.0, "%"),
    p("Voices", 1.0, 8.0, 4.0, ""),
    p("Phase", 0.0, 180.0, 90.0, "°"),
    p("Spread", 0.0, 100.0, 80.0, "%"),
    p("Mix", 0.0, 100.0, 60.0, "%"),
    p("Output", -24.0, 12.0, 0.0, "dB"),
];

/// Longest sweep of an oscillator at 100 % intensity, in ms.
const DEPTH_MS: [f32; 3] = [6.0, 3.0, 0.6];

#[derive(Debug, Clone)]
pub struct Ensemble {
    sr: f32,
    lines: [Line; 2],
    lfos: [Lfo; 3],
    depth: [f32; 3],
    voices: usize,
    phase: f32,
    spread: f32,
    mix: Smooth,
    output: Smooth,
}

impl Ensemble {
    pub fn new(sr: f32) -> Self {
        let line = || Line::new((0.05 * sr) as usize);
        let mut mix = Smooth::default();
        let mut output = Smooth::default();
        mix.time(10.0, sr);
        output.time(10.0, sr);
        Self {
            sr,
            lines: [line(), line()],
            lfos: Default::default(),
            depth: [0.0; 3],
            voices: 4,
            phase: 0.25,
            spread: 0.8,
            mix,
            output,
        }
    }
}

impl Processor for Ensemble {
    fn set(&mut self, v: &[f32]) {
        for (i, (rate, int)) in [
            (idx::RATE1, idx::INT1),
            (idx::RATE2, idx::INT2),
            (idx::RATE3, idx::INT3),
        ]
        .into_iter()
        .enumerate()
        {
            self.lfos[i].set_rate(v[rate], self.sr);
            self.depth[i] = v[int] / 100.0 * DEPTH_MS[i] * 0.001 * self.sr;
        }
        self.voices = (v[idx::VOICES].round() as usize).clamp(1, 8);
        self.phase = v[idx::PHASE] / 360.0;
        self.spread = v[idx::SPREAD] / 100.0;
        self.mix.aim(v[idx::MIX] / 100.0);
        self.output.aim(db_to_gain(v[idx::OUTPUT]));
    }

    fn process(&mut self, l: f32, r: f32, _key: Option<(f32, f32)>) -> (f32, f32) {
        self.lines[0].push(l);
        self.lines[1].push(r);
        for lfo in self.lfos.iter_mut() {
            lfo.advance();
        }
        let base = 0.012 * self.sr;
        let n = self.voices;
        let mut wet = [0.0f32; 2];
        for voice in 0..n {
            let at = voice as f32 / n as f32;
            // Voices alternate sides, spread apart.
            let pan = if n == 1 {
                0.0
            } else {
                (2.0 * voice as f32 / (n - 1) as f32 - 1.0) * self.spread
            };
            for ch in 0..2 {
                let offset = at + self.phase * ch as f32;
                let sweep: f32 = (0..3)
                    .map(|k| {
                        self.depth[k] * self.lfos[k].value(Wave::Sine, offset * (k + 1) as f32)
                    })
                    .sum();
                let s = self.lines[ch].read(base + sweep);
                let side = if ch == 0 { -1.0 } else { 1.0 };
                wet[ch] += s * (1.0 + side * pan).min(1.0);
            }
        }
        let norm = 1.0 / (n as f32).sqrt();
        let mix = self.mix.next();
        let out = self.output.next();
        (
            (l * (1.0 - mix * 0.5) + wet[0] * norm * mix) * out,
            (r * (1.0 - mix * 0.5) + wet[1] * norm * mix) * out,
        )
    }

    fn reset(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.lfos.iter_mut().for_each(Lfo::reset);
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
    use crate::testing::{rms, run_mono, sine, with};

    #[test]
    fn the_voices_move_the_sound_over_time_and_stay_bounded() {
        let mut fx = with(Ensemble::new(48_000.0), &PARAMS, &[(idx::MIX, 100.0)]);
        let out = run_mono(&mut fx, &sine(440.0, 2.0, 0.5, 48_000.0));
        let windows: Vec<f32> = out.chunks(4_800).skip(2).map(rms).collect();
        let (lo, hi) = windows
            .iter()
            .fold((f32::MAX, 0f32), |(a, b), &v| (a.min(v), b.max(v)));
        assert!(hi - lo > 0.05, "a chorused tone should swell: {lo} {hi}");
        assert!(out.iter().all(|x| x.abs() < 2.0));
    }

    #[test]
    fn no_mix_is_the_dry_sound() {
        let mut fx = with(Ensemble::new(48_000.0), &PARAMS, &[(idx::MIX, 0.0)]);
        let input = sine(440.0, 0.5, 0.5, 48_000.0);
        let out = run_mono(&mut fx, &input);
        assert!(out.iter().zip(&input).all(|(a, b)| (a - b).abs() < 1e-5));
    }
}

//! Tremolo: the level going up and down, and, with a stereo phase, from side to side
//! (Logic: Tremolo).
use crate::dsp::{db_to_gain, Lfo, Smooth, Wave};
use crate::{note_seconds, p, pl, ParamInfo, Processor};

pub mod idx {
    pub const RATE: usize = 0;
    pub const DEPTH: usize = 1;
    pub const SYMMETRY: usize = 2;
    pub const SMOOTHING: usize = 3;
    pub const PHASE: usize = 4;
    pub const SYNC: usize = 5;
    pub const NOTE: usize = 6;
    pub const OUTPUT: usize = 7;
}

pub const PARAMS: [ParamInfo; 8] = [
    pl("Rate", 0.05, 20.0, 5.0, "Hz"),
    p("Depth", 0.0, 100.0, 50.0, "%"),
    p("Symmetry", 5.0, 95.0, 50.0, "%"),
    p("Smoothing", 0.0, 100.0, 50.0, "%"),
    p("Stereo Phase", -180.0, 180.0, 0.0, "°"),
    p("Sync", 0.0, 1.0, 0.0, ""),
    p("Note", 0.0, 12.0, 5.0, ""),
    p("Output", -24.0, 12.0, 0.0, "dB"),
];

#[derive(Debug, Clone)]
pub struct Tremolo {
    sr: f32,
    bpm: f32,
    params: [f32; 8],
    lfo: Lfo,
    gain: [Smooth; 2],
    output: Smooth,
}

impl Tremolo {
    pub fn new(sr: f32) -> Self {
        let mut t = Self {
            sr,
            bpm: 120.0,
            params: std::array::from_fn(|i| PARAMS[i].default),
            lfo: Lfo::default(),
            gain: Default::default(),
            output: Smooth::default(),
        };
        t.output.time(10.0, sr);
        t.retune();
        t
    }

    fn retune(&mut self) {
        let p = &self.params;
        let hz = if p[idx::SYNC] >= 0.5 {
            1.0 / note_seconds(p[idx::NOTE], self.bpm)
        } else {
            p[idx::RATE]
        };
        self.lfo.set_rate(hz, self.sr);
        // Smoothing rounds the edges: from half a millisecond to a fifth of a cycle.
        let ms = 0.5 + p[idx::SMOOTHING] / 100.0 * 0.2 * 1000.0 / hz.max(0.05);
        for g in self.gain.iter_mut() {
            g.time(ms, self.sr);
        }
        self.output.aim(db_to_gain(p[idx::OUTPUT]));
    }

    /// The level of a cycle at phase `x`: up for the first `symmetry` share of it, then down.
    fn shape(x: f32, symmetry: f32) -> f32 {
        let x = x - x.floor();
        if x < symmetry {
            1.0
        } else {
            0.0
        }
    }
}

impl Processor for Tremolo {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.params.iter_mut().zip(v) {
            *slot = *x;
        }
        self.retune();
    }

    fn set_tempo(&mut self, bpm: f32) {
        if (bpm - self.bpm).abs() > 1e-3 {
            self.bpm = bpm;
            self.retune();
        }
    }

    fn process(&mut self, l: f32, r: f32, _key: Option<(f32, f32)>) -> (f32, f32) {
        self.lfo.advance();
        let depth = self.params[idx::DEPTH] / 100.0;
        let symmetry = self.params[idx::SYMMETRY] / 100.0;
        let offset = self.params[idx::PHASE] / 360.0;
        let out = self.output.next();
        let mut g = [0.0f32; 2];
        for (ch, smooth) in self.gain.iter_mut().enumerate() {
            let x = self.lfo.phase() + offset * ch as f32;
            // Smoothing 0 is a square cut, 100 nearly a sine.
            let square = Tremolo::shape(x, symmetry);
            let round = 0.5 - 0.5 * Wave::Sine.value(x + 0.25);
            let s = self.params[idx::SMOOTHING] / 100.0;
            smooth.aim(1.0 - depth * (1.0 - (square * (1.0 - s) + round * s)));
            g[ch] = smooth.next();
        }
        (l * g[0] * out, r * g[1] * out)
    }

    fn reset(&mut self) {
        self.lfo.reset();
        self.gain.iter_mut().for_each(Smooth::reset);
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

    fn envelope(out: &[f32]) -> Vec<f32> {
        out.chunks(240).map(rms).collect()
    }

    #[test]
    fn a_full_depth_square_tremolo_chops_at_its_rate() {
        let mut fx = with(
            Tremolo::new(48_000.0),
            &PARAMS,
            &[(idx::RATE, 4.0), (idx::DEPTH, 100.0), (idx::SMOOTHING, 0.0)],
        );
        let out = run_mono(&mut fx, &sine(1_000.0, 1.0, 0.5, 48_000.0));
        let env = envelope(&out[4_800..]);
        let loud = env.iter().filter(|v| **v > 0.3).count();
        let quiet = env.iter().filter(|v| **v < 0.02).count();
        assert!(
            loud > env.len() / 3 && quiet > env.len() / 3,
            "{loud} {quiet}"
        );
    }

    #[test]
    fn sync_follows_the_tempo() {
        let mut fx = with(
            Tremolo::new(48_000.0),
            &PARAMS,
            &[
                (idx::SYNC, 1.0),
                (idx::NOTE, 8.0),
                (idx::DEPTH, 100.0),
                (idx::SMOOTHING, 0.0),
            ],
        );
        fx.set_tempo(240.0);
        let out = run_mono(&mut fx, &sine(1_000.0, 2.0, 0.5, 48_000.0));
        // A quarter note at 240 BPM is 4 Hz: 8 onsets in 2 seconds.
        let env = envelope(&out);
        let onsets = env.windows(2).filter(|w| w[0] < 0.1 && w[1] >= 0.1).count();
        assert!((7..=9).contains(&onsets), "{onsets}");
    }
}

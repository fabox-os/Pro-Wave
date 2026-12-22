//! Echo: a tempo-synced delay with repeats and a colour filter (Logic: Echo).
use crate::dsp::{one_pole, Line, Smooth};
use crate::{note_seconds, p, pl, ParamInfo, Processor, NOTE_NAMES};

pub mod idx {
    pub const SYNC: usize = 0;
    pub const NOTE: usize = 1;
    pub const TIME: usize = 2;
    pub const REPEAT: usize = 3;
    pub const COLOR: usize = 4;
    pub const WET: usize = 5;
    pub const DRY: usize = 6;
}

pub const PARAMS: [ParamInfo; 7] = [
    p("Sync", 0.0, 1.0, 1.0, ""),
    p("Note", 0.0, 12.0, 8.0, ""),
    pl("Time", 1.0, 4_000.0, 500.0, "ms"),
    p("Repeat", 0.0, 100.0, 35.0, "%"),
    p("Color", -100.0, 100.0, -20.0, "%"),
    p("Wet", 0.0, 100.0, 40.0, "%"),
    p("Dry", 0.0, 100.0, 100.0, "%"),
];

/// The longest echo in seconds (a whole note at 60 BPM).
const MAX_SECONDS: f32 = 4.0;

#[derive(Debug, Clone)]
pub struct Echo {
    sr: f32,
    bpm: f32,
    v: [f32; 7],
    lines: [Line; 2],
    low: [f32; 2],
    delay: Smooth,
    repeat: Smooth,
    wet: Smooth,
    dry: Smooth,
}

impl Echo {
    pub fn new(sr: f32) -> Self {
        let line = || Line::new((MAX_SECONDS * sr) as usize + 8);
        let smooth = |ms: f32| {
            let mut s = Smooth::default();
            s.time(ms, sr);
            s
        };
        let mut e = Self {
            sr,
            bpm: 120.0,
            v: std::array::from_fn(|i| PARAMS[i].default),
            lines: [line(), line()],
            low: [0.0; 2],
            delay: smooth(60.0),
            repeat: smooth(10.0),
            wet: smooth(10.0),
            dry: smooth(10.0),
        };
        e.retune();
        e
    }

    /// The echo time now, in seconds.
    pub fn seconds(&self) -> f32 {
        let s = if self.v[idx::SYNC] >= 0.5 {
            note_seconds(self.v[idx::NOTE], self.bpm)
        } else {
            self.v[idx::TIME] / 1_000.0
        };
        s.min(MAX_SECONDS)
    }

    fn retune(&mut self) {
        self.delay.aim(self.seconds() * self.sr);
        self.repeat.aim(self.v[idx::REPEAT] / 100.0);
        self.wet.aim(self.v[idx::WET] / 100.0);
        self.dry.aim(self.v[idx::DRY] / 100.0);
    }
}

impl Processor for Echo {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.v.iter_mut().zip(v) {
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
        let d = self.delay.next().max(2.0);
        let (repeat, wet, dry) = (self.repeat.next(), self.wet.next(), self.dry.next());
        let color = self.v[idx::COLOR] / 100.0;
        // Negative colour darkens each repeat, positive thins it.
        let hz = if color <= 0.0 {
            18_000.0 * (0.05f32).powf(-color)
        } else {
            30.0 * (60.0f32).powf(color)
        };
        let k = one_pole(1_000.0 / (std::f32::consts::TAU * hz), self.sr);
        let input = [l, r];
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            // Read before this sample goes in: one less keeps the period exact.
            let heard = self.lines[ch].read(d - 1.0);
            self.low[ch] += (heard - self.low[ch]) * k;
            let filtered = if color <= 0.0 {
                self.low[ch]
            } else {
                heard - self.low[ch]
            };
            self.lines[ch].push(input[ch] + filtered * repeat.min(0.98));
            out[ch] = input[ch] * dry + heard * wet;
        }
        (out[0], out[1])
    }

    fn reset(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.low = [0.0; 2];
        for s in [
            &mut self.delay,
            &mut self.repeat,
            &mut self.wet,
            &mut self.dry,
        ] {
            s.reset();
        }
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

/// The names of the note choices (re-exported for the panel).
pub const NOTES: [&str; 13] = NOTE_NAMES;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::with;

    fn echoes(fx: &mut Echo, secs: f32) -> Vec<usize> {
        let mut hits = Vec::new();
        let mut quiet = 0;
        for i in 0..(secs * 48_000.0) as usize {
            let x = if i == 0 { 1.0 } else { 0.0 };
            let (l, _) = fx.process(x, x, None);
            if l.abs() > 0.02 && quiet > 100 {
                hits.push(i);
            }
            quiet = if l.abs() > 0.02 { 0 } else { quiet + 1 };
        }
        hits
    }

    #[test]
    fn a_synced_echo_repeats_on_the_beat() {
        let mut fx = with(
            Echo::new(48_000.0),
            &PARAMS,
            &[(idx::DRY, 0.0), (idx::REPEAT, 60.0), (idx::COLOR, 0.0)],
        );
        fx.set_tempo(100.0);
        fx.reset();
        // A quarter note at 100 BPM is 0.6 s.
        let hits = echoes(&mut fx, 2.0);
        assert_eq!(hits.len(), 3, "{hits:?}");
        assert!((hits[0] as i32 - 28_800).abs() < 5, "{hits:?}");
        assert!((hits[1] as i32 - 57_600).abs() < 5, "{hits:?}");
    }
}

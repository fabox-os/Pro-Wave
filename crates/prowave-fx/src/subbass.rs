//! SubBass: a new tone below the low notes (Logic: SubBass). Two bands, each tracked for its
//! frequency and played back divided by its ratio, at the level of the band.
use crate::dsp::{db_to_gain, one_pole, Biquad, Shape, Smooth};
use crate::{p, pl, ParamInfo, Processor};
use std::f32::consts::TAU;

pub mod idx {
    pub const HIGH_CENTER: usize = 0;
    pub const HIGH_WIDTH: usize = 1;
    pub const HIGH_RATIO: usize = 2;
    pub const HIGH_LEVEL: usize = 3;
    pub const LOW_CENTER: usize = 4;
    pub const LOW_WIDTH: usize = 5;
    pub const LOW_RATIO: usize = 6;
    pub const LOW_LEVEL: usize = 7;
    pub const DRY: usize = 8;
    pub const WET: usize = 9;
}

pub const PARAMS: [ParamInfo; 10] = [
    pl("High Center", 30.0, 250.0, 90.0, "Hz"),
    p("High Bandwidth", 0.5, 4.0, 1.5, "oct"),
    p("High Ratio", 1.0, 4.0, 2.0, ""),
    p("High Level", -48.0, 6.0, -6.0, "dB"),
    pl("Low Center", 20.0, 120.0, 50.0, "Hz"),
    p("Low Bandwidth", 0.5, 4.0, 1.5, "oct"),
    p("Low Ratio", 1.0, 4.0, 2.0, ""),
    p("Low Level", -48.0, 6.0, -48.0, "dB"),
    p("Dry", -60.0, 6.0, 0.0, "dB"),
    p("Wet", -60.0, 6.0, -6.0, "dB"),
];

#[derive(Debug, Clone, Default)]
struct Band {
    filter: [Biquad; 2],
    last: f32,
    since: f32,
    period: f32,
    phase: f32,
    env: f32,
}

impl Band {
    /// One mono sample in, one sample of the divided tone out.
    fn tick(&mut self, x: f32, ratio: f32, sr: f32, up: f32, down: f32) -> f32 {
        let mut b = x;
        for f in self.filter.iter_mut() {
            b = f.tick(b);
        }
        let level = b.abs();
        let k = if level > self.env { up } else { down };
        self.env += (level - self.env) * k;
        self.since += 1.0;
        // A rising crossing clear of the noise marks a period.
        if self.last <= 0.0 && b > 0.0 && self.since > sr / 500.0 && self.env > 1e-4 {
            if self.since < sr / 15.0 {
                self.period = if self.period <= 0.0 {
                    self.since
                } else {
                    self.period + 0.25 * (self.since - self.period)
                };
            }
            self.since = 0.0;
        }
        self.last = b;
        if self.period <= 0.0 {
            return 0.0;
        }
        self.phase += 1.0 / (self.period * ratio.max(1.0));
        self.phase -= self.phase.floor();
        // Twice the band's mean is about its peak.
        (self.phase * TAU).sin() * (self.env * 1.57).min(1.0)
    }
}

#[derive(Debug, Clone)]
pub struct SubBass {
    sr: f32,
    v: [f32; 10],
    bands: [Band; 2],
    dry: Smooth,
    wet: Smooth,
}

impl SubBass {
    pub fn new(sr: f32) -> Self {
        let mut s = Self {
            sr,
            v: std::array::from_fn(|i| PARAMS[i].default),
            bands: Default::default(),
            dry: Smooth::default(),
            wet: Smooth::default(),
        };
        s.dry.time(10.0, sr);
        s.wet.time(10.0, sr);
        let v = s.v;
        s.set(&v);
        s
    }
}

impl Processor for SubBass {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.v.iter_mut().zip(v) {
            *slot = *x;
        }
        for (band, (center, width)) in self.bands.iter_mut().zip([
            (idx::HIGH_CENTER, idx::HIGH_WIDTH),
            (idx::LOW_CENTER, idx::LOW_WIDTH),
        ]) {
            let oct = self.v[width];
            // The Q of a band `oct` octaves wide.
            let q = 2f32.powf(oct / 2.0) / (2f32.powf(oct) - 1.0);
            let n = Biquad::make(Shape::Band, self.v[center], q, 0.0, self.sr);
            for f in band.filter.iter_mut() {
                *f = f.retuned(n);
            }
        }
        self.dry.aim(db_to_gain(self.v[idx::DRY]));
        self.wet.aim(db_to_gain(self.v[idx::WET]));
    }

    fn process(&mut self, l: f32, r: f32, _key: Option<(f32, f32)>) -> (f32, f32) {
        let mono = 0.5 * (l + r);
        let (up, down) = (one_pole(2.0, self.sr), one_pole(60.0, self.sr));
        let mut sub = 0.0;
        for (i, (ratio, level)) in [
            (idx::HIGH_RATIO, idx::HIGH_LEVEL),
            (idx::LOW_RATIO, idx::LOW_LEVEL),
        ]
        .into_iter()
        .enumerate()
        {
            let tone = self.bands[i].tick(mono, self.v[ratio], self.sr, up, down);
            sub += tone * db_to_gain(self.v[level]);
        }
        let (dry, wet) = (self.dry.next(), self.wet.next());
        (l * dry + sub * wet, r * dry + sub * wet)
    }

    fn reset(&mut self) {
        for b in self.bands.iter_mut() {
            let filter = b.filter.map(Biquad::cleared);
            *b = Band {
                filter,
                ..Band::default()
            };
        }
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
    use crate::testing::{run_mono, sine, tone, with};

    #[test]
    fn a_bass_note_gets_a_tone_an_octave_below() {
        let mut fx = with(
            SubBass::new(48_000.0),
            &PARAMS,
            &[(idx::HIGH_LEVEL, 0.0), (idx::WET, 0.0), (idx::DRY, -60.0)],
        );
        let out = run_mono(&mut fx, &sine(100.0, 2.0, 0.5, 48_000.0));
        let tail = &out[48_000..];
        assert!(
            tone(tail, 50.0, 48_000.0) > 0.2,
            "{}",
            tone(tail, 50.0, 48_000.0)
        );
        assert!(tone(tail, 100.0, 48_000.0) < 0.05);
    }

    #[test]
    fn silence_and_high_notes_make_no_sub() {
        let mut fx = with(SubBass::new(48_000.0), &PARAMS, &[(idx::DRY, -60.0)]);
        let out = run_mono(&mut fx, &sine(4_000.0, 0.5, 0.5, 48_000.0));
        assert!(out[12_000..].iter().all(|x| x.abs() < 0.02));
    }
}

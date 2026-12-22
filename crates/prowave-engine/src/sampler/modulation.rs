//! The LFOs, the second envelope and the modulation matrix: what each source reads and how the
//! ten slots add up into one amount per destination.

use std::f32::consts::TAU;

use super::settings::{LfoShape, ModDest, ModSource, SamplerSettings};

/// Frames between two updates of the modulation (and of the filter).
pub(crate) const CONTROL: u32 = 16;

/// The number of sources and destinations, for the value tables.
pub(crate) const SOURCES: usize = 10;
pub(crate) const DESTS: usize = 9;

fn source_index(s: ModSource) -> usize {
    s as usize
}

fn dest_index(d: ModDest) -> usize {
    d as usize
}

/// The values the sources hold now.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sources([f32; SOURCES]);

impl Sources {
    pub(crate) fn new() -> Self {
        let mut v = [0.0; SOURCES];
        v[source_index(ModSource::None)] = 1.0;
        Self(v)
    }

    pub(crate) fn set(&mut self, source: ModSource, value: f32) {
        if source != ModSource::None {
            self.0[source_index(source)] = value;
        }
    }

    pub(crate) fn get(&self, source: ModSource) -> f32 {
        self.0[source_index(source)]
    }

    /// The source as a 0 to 1 scale for a Via: the two-sided ones are moved up.
    fn scale(&self, via: ModSource) -> f32 {
        let v = self.get(via);
        match via {
            ModSource::None => 1.0,
            ModSource::Lfo1
            | ModSource::Lfo2
            | ModSource::Key
            | ModSource::PitchBend
            | ModSource::Random => (v + 1.0) * 0.5,
            _ => v,
        }
        .clamp(0.0, 1.0)
    }
}

/// The matrix added up: for each destination, the sum of its slots in that destination's units.
pub(crate) fn mix(settings: &SamplerSettings, sources: &Sources) -> [f32; DESTS] {
    let mut out = [0.0f32; DESTS];
    for slot in &settings.matrix {
        if slot.source == ModSource::None || slot.dest == ModDest::None {
            continue;
        }
        let v = sources.get(slot.source) * sources.scale(slot.via);
        out[dest_index(slot.dest)] += v * slot.amount * slot.dest.scale().0;
    }
    out
}

pub(crate) fn dest(values: &[f32; DESTS], d: ModDest) -> f32 {
    values[dest_index(d)]
}

/// The wave of `shape` at `phase` (0 to 1), from -1 to 1. `held` is the random shape's value.
pub(crate) fn lfo_wave(shape: LfoShape, phase: f32, held: f32) -> f32 {
    match shape {
        LfoShape::Sine => (TAU * phase).sin(),
        LfoShape::Triangle => 1.0 - 4.0 * ((phase + 0.25).fract() - 0.5).abs(),
        LfoShape::SawUp => 2.0 * phase - 1.0,
        LfoShape::SawDown => 1.0 - 2.0 * phase,
        LfoShape::Square => {
            if phase < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        LfoShape::Random => held,
    }
}

/// How much of an LFO is heard `age` seconds into a note: nothing during the delay, then up to
/// full over the fade.
pub(crate) fn lfo_fade(age: f32, delay: f32, fade: f32) -> f32 {
    if age < delay {
        0.0
    } else if fade <= 0.0 {
        1.0
    } else {
        ((age - delay) / fade).min(1.0)
    }
}

/// A small random number generator (xorshift), -1 to 1.
pub(crate) fn random(state: &mut u32) -> f32 {
    let mut x = (*state).max(1);
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// The second envelope (attack, decay, sustain, release), stepped once per control block.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModEnv {
    pub(crate) level: f32,
    decaying: bool,
}

impl ModEnv {
    /// Moves the envelope on by `dt` seconds and returns its level.
    pub(crate) fn step(&mut self, settings: &SamplerSettings, released: bool, dt: f32) -> f32 {
        let e = &settings.env2;
        if released {
            // A 60 dB fall over the release time.
            self.level *= (-6.9078 * dt / e.release.max(0.001)).exp();
        } else if !self.decaying {
            self.level += dt / e.attack.max(0.0005);
            if self.level >= 1.0 {
                self.level = 1.0;
                self.decaying = true;
            }
        } else {
            let k = (-4.6 * dt / e.decay.max(0.001)).exp();
            self.level = e.sustain + (self.level - e.sustain) * k;
        }
        self.level
    }
}

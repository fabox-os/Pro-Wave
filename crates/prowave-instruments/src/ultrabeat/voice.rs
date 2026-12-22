//! One drum sound while it plays.
use super::params::*;
use crate::dsp::{drive, note_hz, pulse, saw, sine, triangle, wrap, Noise};
use crate::filter::{Svf, SvfCoefs};

/// The settings of a voice, read from the instrument's list.
#[derive(Clone, Copy)]
pub struct Sound {
    pub fields: [f32; FIELDS],
}

impl Sound {
    fn get(&self, f: usize) -> f32 {
        self.fields[f]
    }
}

#[derive(Clone, Copy, Default)]
pub struct Voice {
    phase: f32,
    mod_phase: f32,
    /// Seconds since the hit.
    age: f32,
    velocity: f32,
    /// Semitones added to the pitch (the chromatic voice).
    pub offset: f32,
    env: f32,
    /// Fast fade when choked or released.
    cut: f32,
    filter: Svf,
    coefs: SvfCoefs,
    pub active: bool,
}

impl Voice {
    pub fn hit(&mut self, sound: &Sound, velocity: f32, offset: f32, sr: f32) {
        self.phase = 0.0;
        self.mod_phase = 0.0;
        self.age = 0.0;
        self.velocity = velocity;
        self.offset = offset;
        self.env = 0.0;
        self.cut = 1.0;
        self.filter = Svf::default();
        self.coefs = SvfCoefs::new(sound.get(CUTOFF), sound.get(RESO), sr);
        self.active = true;
    }

    /// Stops the sound quickly (a choke group).
    pub fn choke(&mut self) {
        self.cut = self.cut.min(0.999);
    }

    pub fn tick(&mut self, sound: &Sound, noise: &mut Noise, sr: f32, tuning: f32) -> f32 {
        let dt_secs = 1.0 / sr;
        let attack = sound.get(ATTACK).max(1e-4);
        let decay = sound.get(DECAY);
        if self.age < attack {
            self.env = self.age / attack;
        } else {
            self.env *= (-6.9 / (decay * sr)).exp();
        }
        if self.cut < 1.0 {
            self.cut *= (-6.9 / (0.01 * sr)).exp();
        }
        self.age += dt_secs;
        if (self.age > attack && self.env < 1e-4) || self.cut < 1e-3 {
            self.active = false;
            return 0.0;
        }
        let drop = sound.get(PITCH_AMOUNT) * (-self.age / (sound.get(PITCH_DECAY) * 0.6)).exp();
        let hz = note_hz(sound.get(PITCH) + self.offset + drop, tuning);
        let dt = (hz / sr).min(0.45);
        self.mod_phase = wrap(self.mod_phase + dt * sound.get(FM_RATIO));
        let fm = sine(self.mod_phase) * sound.get(FM_AMOUNT) / std::f32::consts::TAU;
        self.phase = wrap(self.phase + dt);
        let t = wrap(self.phase + fm);
        let osc = match sound.get(WAVE) as usize {
            0 => sine(t),
            1 => triangle(t),
            2 => saw(t, dt),
            _ => pulse(t, dt, 0.5),
        };
        let x = osc * sound.get(TONE) + noise.next() * sound.get(NOISE);
        let filtered = self.filter.mode(x, &self.coefs, sound.get(FILTER) as usize);
        let y = drive(filtered * 0.7, sound.get(DRIVE));
        y * self.env * self.cut * self.velocity * sound.get(LEVEL)
    }

    /// Moves the filter with the dials.
    pub fn retune(&mut self, sound: &Sound, sr: f32) {
        self.coefs = SvfCoefs::new(sound.get(CUTOFF), sound.get(RESO), sr);
    }
}

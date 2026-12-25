//! The Sampler: plays recorded samples across the keyboard, the way Logic Pro's Sampler (the
//! EXS24 successor) does, as a track instrument.
//!
//! An instrument is a list of [`Zone`]s. Each zone is a sample with the keys and velocities it
//! answers to, its root key and tuning, level and pan, a loop, an amplitude envelope (attack,
//! hold, decay, sustain, release), and optionally a round-robin turn and a choke group:
//!
//! - **Pitch:** a note plays the sample faster or slower by resampling (4-point cubic
//!   interpolation), `2^((key - root) / 12)` times, plus the zone's tuning.
//! - **Velocity layers:** zones whose velocity ranges differ are chosen by the note's velocity;
//!   zones that overlap play together (a layered sound). The note's velocity also sets its level.
//! - **Loops:** `NoLoop` plays to the end, `OneShot` plays to the end even after the key comes
//!   up (drums), `Continuous` loops for as long as the note sounds, `Sustain` loops while the
//!   key is held and plays on past the loop when it is let go.
//! - **Round robin:** zones with `seq_length` above 1 take turns, one for each time the same key
//!   is played, so a repeated drum hit is not the same sample twice.
//! - **Choke groups:** starting a zone of `group` N cuts the sounding notes of zones that are
//!   `off_by` N (an open hi-hat closed by the closed one).
//! - **Controller switches:** a zone can sound only while a controller (the sustain pedal, the
//!   wheel) is in a range.
//! - **Dials:** Level, and an Attack and Release that are added to every zone's own.
//! - **Filter:** every voice goes through a low, high or band pass of 12 or 24 dB per octave.
//! - **Modulation:** three LFOs, two more envelopes, velocity, key, wheel, bend and a random
//!   value reach pitch, filter, level, pan, LFO rates and sample start through a ten-slot matrix.
//! - **Pedal, wheel and bend:** the sustain pedal (controller 64) holds released notes, the
//!   modulation wheel and pitch bend are matrix sources, and the bend also moves the pitch by the
//!   bend range.
//!
//! 32 voices; a new note beyond them steals the oldest (released ones first). Loading samples
//! allocates and reads files, so an instrument is built off the audio thread (see the app's
//! `sampler_load`); the audio thread calls only the methods that do not allocate.

pub(crate) mod filter;
mod modulation;
mod settings;
mod voice;
mod zone;

pub use crate::sample_file::SampleData;
pub use settings::{
    EnvSettings, FilterMode, FilterSettings, LfoSettings, LfoShape, ModDest, ModSlot, ModSource,
    SamplerSettings, LFOS, SLOTS, VOICES,
};
pub use zone::{CcRange, LoopMode, Zone};

use voice::{Context, Phase, Voice};

/// The pitch-bend controller number (see `crate::PITCH_BEND_CONTROL`).
const BEND: u8 = 128;

/// The most zones an instrument may have (more are ignored).
pub const MAX_ZONES: usize = 4096;
/// Number of dials.
pub const PARAMS: usize = 3;

/// Dial numbers.
pub mod dial {
    pub const LEVEL: usize = 0;
    pub const ATTACK: usize = 1;
    pub const RELEASE: usize = 2;
}

/// One dial: name, least, most, start value, unit.
#[derive(Clone, Copy, Debug)]
pub struct DialInfo {
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: &'static str,
}

/// The dials, in the order of [`dial`].
pub const DIALS: [DialInfo; PARAMS] = [
    DialInfo {
        name: "Level",
        min: -24.0,
        max: 12.0,
        default: 0.0,
        unit: "dB",
    },
    DialInfo {
        name: "Attack",
        min: 0.0,
        max: 2000.0,
        default: 0.0,
        unit: "ms",
    },
    DialInfo {
        name: "Release",
        min: 0.0,
        max: 5000.0,
        default: 60.0,
        unit: "ms",
    },
];

/// The start values of all dials.
pub fn defaults() -> [f32; PARAMS] {
    let mut v = [0.0; PARAMS];
    for (slot, d) in v.iter_mut().zip(DIALS) {
        *slot = d.default;
    }
    v
}

/// `values` with each dial put into its range (not finite: its start value).
pub fn clamp(values: [f32; PARAMS]) -> [f32; PARAMS] {
    let mut v = [0.0; PARAMS];
    for ((slot, d), x) in v.iter_mut().zip(DIALS).zip(values) {
        *slot = if x.is_finite() {
            x.clamp(d.min, d.max)
        } else {
            d.default
        };
    }
    v
}

/// The per-sample multiplier that takes a level down by 60 dB over `seconds`.
fn fall(seconds: f32, sr: f32) -> f32 {
    (-6.9078 / (seconds.max(0.001) * sr)).exp()
}

/// The sampler: zones, voices, settings and the dials.
pub struct Sampler {
    sr: f32,
    zones: Vec<Zone>,
    voices: [Voice; VOICES],
    params: [f32; PARAMS],
    settings: SamplerSettings,
    level: f32,
    /// How many times each key has been played, for round robin.
    plays: [u32; 128],
    /// Frames rendered so far: the phase of the free-running LFOs.
    clock: u64,
    mod_wheel: f32,
    bend: f32,
    pedal: bool,
    /// The last value of each controller, for zones switched by one.
    controllers: [u8; 128],
    rng: u32,
    /// Semitones added to the notes that start from now on.
    transpose: f64,
}

impl Sampler {
    /// A sampler at `sample_rate` Hz for `zones` (the first [`MAX_ZONES`]) with the dials at
    /// `params`. Allocation free apart from the zone list it keeps; build it off the audio thread.
    pub fn new(mut zones: Vec<Zone>, sample_rate: f32, params: [f32; PARAMS]) -> Self {
        zones.truncate(MAX_ZONES);
        let sr = if sample_rate.is_finite() {
            sample_rate.clamp(8_000.0, 384_000.0)
        } else {
            48_000.0
        };
        let mut s = Self {
            sr,
            zones,
            voices: [Voice::idle(); VOICES],
            params: defaults(),
            settings: SamplerSettings::default(),
            level: 1.0,
            plays: [0; 128],
            clock: 0,
            mod_wheel: 0.0,
            bend: 0.0,
            pedal: false,
            controllers: [0; 128],
            rng: 0x2545_f491,
            transpose: 0.0,
        };
        s.set_params(params);
        s
    }

    /// New dial values (put into range). Allocation free: dials can move while notes ring.
    pub fn set_params(&mut self, params: [f32; PARAMS]) {
        self.params = clamp(params);
        self.level = 10f32.powf(self.params[dial::LEVEL] / 20.0);
    }

    /// New filter, envelope, LFO and matrix settings (put into range). Allocation free: they
    /// move while notes ring.
    pub fn set_settings(&mut self, settings: SamplerSettings) {
        self.settings = settings.clamped();
    }

    /// Tunes the notes that start from now on by `semitones` (-48 to 48).
    pub fn set_transpose(&mut self, semitones: f32) {
        self.transpose = if semitones.is_finite() {
            f64::from(semitones.clamp(-48.0, 48.0))
        } else {
            0.0
        };
    }

    /// Cuts the sounding notes short with a fade of about `seconds` (a choke).
    pub fn choke(&mut self, seconds: f32) {
        let fast = fall(seconds, self.sr);
        for v in self.voices.iter_mut().filter(|v| v.active) {
            v.stage = Phase::Release;
            v.release_mul = fast;
            v.looping = false;
            v.held_by_pedal = false;
        }
    }

    /// The settings in use.
    pub fn settings(&self) -> &SamplerSettings {
        &self.settings
    }

    /// The zones.
    pub fn zones(&self) -> &[Zone] {
        &self.zones
    }

    /// How many notes are sounding.
    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    /// A controller: 1 is the modulation wheel, 64 the sustain pedal, 120 and 123 stop the
    /// notes, 128 the pitch bend (14 bits, 8192 in the middle). Allocation free.
    pub fn controller(&mut self, number: u8, value: u16) {
        if let Some(slot) = self.controllers.get_mut(usize::from(number)) {
            *slot = value.min(127) as u8;
        }
        match number {
            1 => self.mod_wheel = f32::from(value.min(127)) / 127.0,
            64 => {
                self.pedal = value >= 64;
                if !self.pedal {
                    for v in self
                        .voices
                        .iter_mut()
                        .filter(|v| v.active && v.held_by_pedal)
                    {
                        let mode = self.zones[v.zone].loop_mode;
                        v.release(mode);
                    }
                }
            }
            120 | 123 => self.all_notes_off(),
            BEND => self.bend = ((f32::from(value.min(16_383)) - 8_192.0) / 8_191.0).max(-1.0),
            _ => {}
        }
    }

    /// Starts `key` (0 to 127) at `velocity` (1 to 127; 0 counts as 1).
    pub fn note_on(&mut self, key: u8, velocity: u8) {
        let key = key.min(127);
        let vel = velocity.clamp(1, 127);
        let turn = self.plays[usize::from(key)];
        self.plays[usize::from(key)] = turn.wrapping_add(1);
        for z in 0..self.zones.len() {
            let zone = &self.zones[z];
            if !zone.plays(key, vel) || zone.end <= zone.start || zone.sample.frames.is_empty() {
                continue;
            }
            if let Some(cc) = zone.cc {
                let value = self.controllers[usize::from(cc.number.min(127))];
                if !(cc.low..=cc.high).contains(&value) {
                    continue;
                }
            }
            // Round robin: only the zone whose turn it is.
            let seq = u32::from(zone.seq_length.max(1));
            if seq > 1 && turn % seq != u32::from(zone.seq_position.clamp(1, 255)) - 1 {
                continue;
            }
            self.start_voice(z, key, vel);
        }
    }

    /// A free voice within the polyphony, else the oldest (released ones first).
    fn free_slot(&self) -> usize {
        let free = self.voices.iter().position(|v| !v.active);
        match free {
            Some(i) if self.active_voices() < usize::from(self.settings.voices.max(1)) => i,
            _ => self
                .voices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.active)
                .max_by_key(|(_, v)| (v.stage == Phase::Release, v.age))
                .map(|(i, _)| i)
                .or(free)
                .unwrap_or(0),
        }
    }

    fn start_voice(&mut self, z: usize, key: u8, vel: u8) {
        let zone = &self.zones[z];
        let (group, sr) = (zone.group, self.sr);
        // Choke: the zones that are `off_by` this zone's group are cut short.
        if group > 0 {
            let fast = fall(0.01, sr);
            for v in self.voices.iter_mut().filter(|v| v.active) {
                if self.zones[v.zone].off_by == group {
                    v.stage = Phase::Release;
                    v.release_mul = fast;
                    v.looping = false;
                }
            }
        }
        let slot = self.free_slot();
        let zone = &self.zones[z];
        let keys = if zone.pitch_track {
            f64::from(key) - f64::from(zone.root_key)
        } else {
            0.0
        };
        let cents = if zone.tune_cents.is_finite() {
            f64::from(zone.tune_cents)
        } else {
            0.0
        };
        let tune = keys + cents / 100.0 + self.transpose;
        let rate = f64::from(zone.sample.sample_rate.max(1)) / f64::from(sr);
        let step = (2f64.powf(tune / 12.0) * rate).clamp(1e-4, 64.0);
        let v = (f32::from(vel) / 127.0).powf(1.6);
        let db = if zone.volume_db.is_finite() {
            zone.volume_db.clamp(-144.0, 24.0)
        } else {
            0.0
        };
        let secs = |x: f32| {
            if x.is_finite() {
                x.clamp(0.0, 60.0)
            } else {
                0.0
            }
        };
        let attack = secs(zone.attack) + self.params[dial::ATTACK] / 1000.0;
        let release = (secs(zone.release) + self.params[dial::RELEASE] / 1000.0).max(0.005);
        let sustain = if zone.sustain.is_finite() {
            zone.sustain.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let loops = matches!(zone.loop_mode, LoopMode::Continuous | LoopMode::Sustain)
            && zone.loop_end > zone.loop_start + 1
            && zone.loop_end <= zone.end;
        let mut voice = Voice {
            active: true,
            zone: z,
            key,
            vel,
            pos: zone.start as f64,
            step_base: step,
            gain: v * 10f32.powf(db / 20.0),
            stage: if attack > 0.0 {
                Phase::Attack
            } else {
                Phase::Hold
            },
            env: if attack > 0.0 { 0.0 } else { 1.0 },
            attack_step: if attack > 0.0 {
                1.0 / (attack * sr)
            } else {
                1.0
            },
            hold_left: (secs(zone.hold) * sr) as u32,
            decay_mul: if zone.decay > 0.0 {
                fall(secs(zone.decay), sr)
            } else {
                0.0
            },
            sustain,
            release_mul: fall(release, sr),
            looping: loops,
            rng: self.rng,
            ..Voice::idle()
        };
        voice.random = modulation::random(&mut voice.rng);
        self.rng = voice.rng;
        for (i, lfo) in self.settings.lfos.iter().enumerate() {
            voice.lfo_held[i] = modulation::random(&mut voice.rng);
            if !lfo.key_sync {
                let t = self.clock as f64 / f64::from(sr);
                voice.lfo_phase[i] = (t * f64::from(lfo.rate_hz)).fract() as f32;
            }
        }
        // The start of the sample can be moved by the matrix.
        let ctx = Context {
            settings: &self.settings,
            sr,
            mod_wheel: self.mod_wheel,
            bend: self.bend,
        };
        let m = modulation::mix(&self.settings, &voice.start_sources(&ctx));
        let offset = modulation::dest(&m, ModDest::SampleStart).clamp(0.0, 50.0) / 100.0;
        if offset > 0.0 {
            let len = zone.end.saturating_sub(zone.start) as f64;
            voice.pos += (len * f64::from(offset)).floor();
        }
        self.voices[slot] = voice;
    }

    /// Releases `key`: its notes fade out with their release (a one-shot plays on). While the
    /// sustain pedal is down the release waits for the pedal.
    pub fn note_off(&mut self, key: u8) {
        for v in self
            .voices
            .iter_mut()
            .filter(|v| v.active && v.key == key.min(127) && v.stage != Phase::Release)
        {
            if self.pedal {
                v.held_by_pedal = true;
            } else {
                v.release(self.zones[v.zone].loop_mode);
            }
        }
    }

    /// Gives the sounding notes of `key` their own bend, pressure and timbre (MPE). Timbre
    /// moves the filter, so it is heard with the filter on.
    pub fn express(&mut self, key: u8, expression: prowave_instruments::NoteExpression) {
        for v in self.voices.iter_mut().filter(|v| v.active && v.key == key) {
            v.expr = expression;
        }
    }

    /// Releases every note.
    pub fn all_notes_off(&mut self) {
        for v in self.voices.iter_mut().filter(|v| v.active) {
            v.stage = Phase::Release;
            v.looping = false;
            v.held_by_pedal = false;
        }
    }

    /// One frame of the sampler, `(left, right)`. Does not allocate.
    pub fn render(&mut self) -> (f32, f32) {
        let mut out = (0.0f32, 0.0f32);
        let ctx = Context {
            settings: &self.settings,
            sr: self.sr,
            mod_wheel: self.mod_wheel,
            bend: self.bend,
        };
        for v in self.voices.iter_mut().filter(|v| v.active) {
            v.render(&self.zones[v.zone], &ctx, &mut out);
        }
        self.clock = self.clock.wrapping_add(1);
        let (l, r) = (out.0 * self.level, out.1 * self.level);
        (
            if l.is_finite() {
                l.clamp(-4.0, 4.0)
            } else {
                0.0
            },
            if r.is_finite() {
                r.clamp(-4.0, 4.0)
            } else {
                0.0
            },
        )
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_modulation;

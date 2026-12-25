//! Studio Strings and Studio Horns: ensembles of slightly detuned players, played with
//! articulations chosen by articulation ID (key switch, MIDI channel or velocity).
pub mod articulation;
mod params;
#[cfg(test)]
mod tests;
mod voice;

pub use params::*;
pub use voice::Play;

use crate::dsp::{db_gain, Noise};
use crate::filter::{Svf, SvfCoefs};
use crate::param::Settings;
use crate::voices::{each, Keys, Performance};
use crate::{Clock, Instrument, NoteExpression, ARTICULATION_CONTROL, CHANNEL_CONTROL};
use articulation::{Set, Trigger, MAX_ARTICULATIONS};
use voice::{Ensemble, Voice, MAX_PLAYERS};

const VOICES: usize = 16;
const BLOCK: u32 = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    Strings,
    Horns,
}

pub struct Orchestra {
    family: Family,
    s: Settings,
    sr: f32,
    keys: Keys,
    voices: [Voice; VOICES],
    /// The articulation chosen by key switch or by hand (from 0).
    switched: usize,
    /// The one the last note played with (from 0).
    last: usize,
    /// MIDI channel (from 1) of the notes that follow.
    channel: u8,
    /// The Articulation ID waiting for the next note of each pitch (0: none).
    note_ids: [u8; 128],
    countdown: u32,
    noise: Noise,
    perf: Performance,
    tuning: f32,
    body: [[Svf; 2]; 2],
    ensemble: Ensemble,
}

impl Orchestra {
    pub fn new(family: Family, values: Vec<f32>, sr: f32) -> Self {
        let s = Settings::new(specs(family), values);
        let switched = s.choice(ARTICULATION);
        Self {
            family,
            s,
            sr,
            keys: Keys::new(VOICES),
            voices: [Voice::default(); VOICES],
            switched,
            last: switched,
            channel: 1,
            note_ids: [0; 128],
            countdown: 0,
            noise: Noise::new(29),
            perf: Performance::default(),
            tuning: 440.0,
            body: Default::default(),
            ensemble: Ensemble {
                horns: family == Family::Horns,
                players: 1,
                detune: 0.0,
                vib_rate: 5.0,
                vib_depth: 0.0,
                brightness: 0.5,
                expression: 1.0,
                tuning: 440.0,
                bend: 0.0,
                sample_rate: sr,
            },
        }
    }

    fn set(&self) -> Set {
        let count = articulations(self.family).len().min(MAX_ARTICULATIONS);
        let mut triggers = [Trigger::default(); MAX_ARTICULATIONS];
        for (i, t) in triggers.iter_mut().enumerate().take(count) {
            let at = TRIGGER_FIRST + i * TRIGGER_FIELDS;
            *t = Trigger {
                key: self.s.get(at) as u8,
                channel: self.s.get(at + 1) as u8,
                from_velocity: self.s.get(at + 2) as u8,
            };
        }
        Set {
            mode: self.s.choice(SWITCH_MODE),
            count,
            triggers,
        }
    }

    /// The articulation ID (from 1) of the last note, or of the next in key switch mode.
    pub fn articulation_id(&self) -> usize {
        self.last + 1
    }

    fn play_of(&self, i: usize) -> Play {
        let names = articulations(self.family);
        Play::named(names.get(i).copied().unwrap_or("Sustain"))
    }

    fn control_block(&mut self) {
        let wheel = self.perf.wheel;
        // The modulation wheel rides the dynamics when it is moved.
        let expression = self.s.get(EXPRESSION) * if wheel > 0.0 { 0.2 + 0.8 * wheel } else { 1.0 };
        self.ensemble = Ensemble {
            horns: self.family == Family::Horns,
            players: (self.s.get(PLAYERS) as usize).clamp(1, MAX_PLAYERS),
            detune: self.s.get(DETUNE),
            vib_rate: self.s.get(VIB_RATE),
            vib_depth: (self.s.get(VIB_DEPTH) + self.perf.pressure).min(1.0),
            brightness: self.s.get(BRIGHTNESS),
            expression,
            tuning: self.tuning,
            bend: self.perf.bend * 2.0,
            sample_rate: self.sr,
        };
        for v in self.voices.iter_mut().filter(|v| v.env.active()) {
            v.control(&self.ensemble, BLOCK as f32);
        }
    }

    /// The resonances of the section's instruments.
    fn section_body(&mut self, l: f32, r: f32) -> (f32, f32) {
        let horns = self.family == Family::Horns;
        let section = self.s.choice(SECTION);
        let (low, high) = match (horns, section) {
            (false, 1) => (600.0, 3_200.0),
            (false, 2) => (420.0, 2_300.0),
            (false, 3) => (240.0, 1_500.0),
            (false, 4) => (100.0, 800.0),
            (false, _) => (300.0, 2_600.0),
            (true, 1) => (1_200.0, 3_000.0),
            (true, 2) => (450.0, 1_100.0),
            (true, 3) => (550.0, 1_700.0),
            (true, 4) => (220.0, 600.0),
            (true, _) => (600.0, 1_800.0),
        };
        let c_low = SvfCoefs::new(low, 0.6, self.sr);
        let c_high = SvfCoefs::new(high, 0.6, self.sr);
        let mut out = [l, r];
        for (ch, x) in out.iter_mut().enumerate() {
            let a = self.body[ch][0].tick(*x, &c_low).band;
            let b = self.body[ch][1].tick(*x, &c_high).band;
            *x = *x * 0.55 + a * 0.5 + b * 0.35;
        }
        (out[0], out[1])
    }

    fn release_voice(&mut self, i: usize) {
        if let Some(v) = self.voices.get_mut(i) {
            v.release();
        }
    }
}

impl Instrument for Orchestra {
    fn note_on(&mut self, pitch: u8, vel: u8) {
        let set = self.set();
        if let Some(i) = set.switched_by(pitch) {
            self.switched = i;
            self.last = i;
            return;
        }
        // A note's Articulation ID wins over the switching mode.
        let id = self
            .note_ids
            .get_mut(usize::from(pitch))
            .map_or(0, std::mem::take);
        let i = match usize::from(id) {
            id if (1..=set.count).contains(&id) => id - 1,
            _ => set.pick(self.switched, self.channel, vel),
        };
        self.last = i;
        let play = self.play_of(i);
        let velocity = f32::from(vel.clamp(1, 127)) / 127.0;
        let legato = play == Play::Legato && self.keys.any_held();
        let voice = if legato {
            // The held note slides to the new one.
            self.voices
                .iter()
                .position(|v| v.play == Play::Legato && v.env.active() && v.released <= 0.0)
        } else {
            None
        };
        if let Some(held) = voice {
            self.keys.free(held);
        }
        let slot = self.keys.press(pitch);
        let slot = match voice {
            Some(held) if held != slot => {
                self.voices.swap(held, slot);
                slot
            }
            _ => slot,
        };
        self.voices[slot].start(pitch, velocity, play, &mut self.noise, legato);
        self.countdown = 0;
    }

    fn note_off(&mut self, pitch: u8) {
        for i in each(self.keys.lift(pitch)) {
            self.release_voice(i);
        }
    }

    fn all_notes_off(&mut self) {
        for i in each(self.keys.clear()) {
            self.release_voice(i);
        }
    }

    fn control(&mut self, number: u8, value: u16) {
        if number == CHANNEL_CONTROL {
            self.channel = value.min(15) as u8 + 1;
            return;
        }
        if number == ARTICULATION_CONTROL {
            if let Some(id) = self.note_ids.get_mut(usize::from(value >> 8)) {
                *id = value as u8;
            }
            return;
        }
        if let Some(down) = self.perf.take(number, value) {
            for i in each(self.keys.pedal(down)) {
                self.release_voice(i);
            }
        }
    }

    fn express(&mut self, pitch: u8, e: NoteExpression) {
        for v in self.voices.iter_mut() {
            if v.note == pitch && v.env.active() {
                v.expr = e;
            }
        }
        self.countdown = 0;
    }

    fn set_param(&mut self, index: usize, value: f32) {
        if self.s.set(index, value) && index == ARTICULATION {
            self.switched = self.s.choice(ARTICULATION);
            self.last = self.switched;
        }
    }

    fn clock(&mut self, clock: &Clock) {
        self.tuning = clock.tuning_hz;
    }

    fn render(&mut self) -> (f32, f32) {
        if self.countdown == 0 {
            self.control_block();
            self.countdown = BLOCK;
        }
        self.countdown -= 1;
        let attack = self.s.get(ATTACK);
        let release = self.s.get(RELEASE);
        let (mut left, mut right) = (0.0, 0.0);
        for i in 0..VOICES {
            let v = &mut self.voices[i];
            if !v.env.active() {
                continue;
            }
            let times = v.play.times(attack, release, self.sr);
            let (l, r) = v.tick(&self.ensemble, &times, &mut self.noise);
            left += l;
            right += r;
            if !v.env.active() {
                self.keys.free(i);
            }
        }
        let (l, r) = self.section_body(left, right);
        let gain = db_gain(self.s.get(VOLUME)) * 0.45;
        (crate::dsp::safe(l * gain), crate::dsp::safe(r * gain))
    }
}

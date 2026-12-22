//! Ultrabeat: a 25-voice drum synthesizer with its own step sequencer. Every voice is a
//! synthesized drum (oscillator with FM and a pitch envelope, noise, filter, drive); keys
//! C1 to B2 play voices 1 to 24, and keys from C3 up play voice 25 chromatically.
mod kit;
mod params;
mod sequencer;
#[cfg(test)]
mod tests;
mod voice;

pub use kit::KIT;
pub use params::*;

use crate::dsp::{db_gain, Noise};
use crate::param::Settings;
use crate::{Clock, Instrument};
use voice::{Sound, Voice};

pub struct Ultrabeat {
    s: Settings,
    sr: f32,
    voices: [Voice; VOICE_COUNT],
    noise: Noise,
    tuning: f32,
    /// The last step of the pattern's grid played.
    last: Option<i64>,
    /// The step the pattern is on, while it plays.
    current: Option<usize>,
}

impl Ultrabeat {
    pub fn new(values: Vec<f32>, sr: f32) -> Self {
        Self {
            s: Settings::new(specs(), values),
            sr,
            voices: [Voice::default(); VOICE_COUNT],
            noise: Noise::new(41),
            tuning: 440.0,
            last: None,
            current: None,
        }
    }

    fn sound(&self, voice: usize) -> Sound {
        Sound {
            fields: std::array::from_fn(|f| self.s.get(voice_param(voice, f))),
        }
    }

    /// The step of the pattern playing now (from 0).
    pub fn playing_step(&self) -> Option<usize> {
        self.current
    }

    fn hit(&mut self, voice: usize, velocity: f32, offset: f32) {
        let sound = self.sound(voice);
        let group = sound.fields[CHOKE] as usize;
        if group > 0 {
            for other in 0..VOICE_COUNT {
                if other != voice && self.s.choice(voice_param(other, CHOKE)) == group {
                    self.voices[other].choke();
                }
            }
        }
        self.voices[voice].hit(&sound, velocity, offset, self.sr);
    }

    /// The voice and pitch offset a key plays.
    pub fn voice_of(pitch: u8) -> Option<(usize, f32)> {
        if pitch >= CHROMATIC_ROOT {
            Some((VOICE_COUNT - 1, f32::from(pitch - CHROMATIC_ROOT)))
        } else {
            pitch.checked_sub(FIRST_NOTE).map(|v| (usize::from(v), 0.0))
        }
    }

    fn sequence(&mut self, clock: &Clock) {
        if !(clock.playing && self.s.on(SEQ_ON)) {
            self.last = None;
            self.current = None;
            return;
        }
        let beats = RATE_BEATS[self.s.choice(SEQ_RATE).min(2)];
        let n = sequencer::step_at(clock.beat.max(0.0), beats, f64::from(self.s.get(SWING)));
        if self.last == Some(n) || n < 0 {
            return;
        }
        self.last = Some(n);
        let length = (self.s.get(SEQ_LENGTH) as usize).clamp(1, STEPS);
        let step = (n as u64 % length as u64) as usize;
        self.current = Some(step);
        for voice in 0..VOICE_COUNT {
            let velocity = self.s.get(step_param(voice, step));
            if velocity >= 1.0 {
                self.hit(voice, velocity / 127.0, 0.0);
            }
        }
    }
}

impl Instrument for Ultrabeat {
    fn note_on(&mut self, pitch: u8, vel: u8) {
        if let Some((voice, offset)) = Self::voice_of(pitch) {
            self.hit(voice, f32::from(vel.clamp(1, 127)) / 127.0, offset);
        }
    }

    fn note_off(&mut self, pitch: u8) {
        // Drums ring out; the chromatic voice stops with its key.
        if pitch >= CHROMATIC_ROOT {
            let v = &mut self.voices[VOICE_COUNT - 1];
            if v.offset == f32::from(pitch - CHROMATIC_ROOT) {
                v.choke();
            }
        }
    }

    fn all_notes_off(&mut self) {
        self.voices.iter_mut().for_each(Voice::choke);
    }

    fn set_param(&mut self, index: usize, value: f32) {
        if !self.s.set(index, value) {
            return;
        }
        for voice in 0..VOICE_COUNT {
            if (voice_param(voice, CUTOFF)..=voice_param(voice, RESO)).contains(&index) {
                let sound = self.sound(voice);
                self.voices[voice].retune(&sound, self.sr);
            }
        }
    }

    fn clock(&mut self, clock: &Clock) {
        self.tuning = clock.tuning_hz;
        self.sequence(clock);
    }

    fn render(&mut self) -> (f32, f32) {
        let (mut left, mut right) = (0.0, 0.0);
        for voice in 0..VOICE_COUNT {
            if !self.voices[voice].active {
                continue;
            }
            let sound = self.sound(voice);
            let x = self.voices[voice].tick(&sound, &mut self.noise, self.sr, self.tuning);
            let pan = sound.fields[PAN];
            left += x * (1.0 - pan.max(0.0));
            right += x * (1.0 + pan.min(0.0));
        }
        let gain = db_gain(self.s.get(VOLUME));
        (
            crate::dsp::safe(left * gain),
            crate::dsp::safe(right * gain),
        )
    }
}

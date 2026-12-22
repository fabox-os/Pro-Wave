//! Sculpture, a modelled string: an object excites it (pick, hammer, bow or breath), a second
//! one may damp it or stand in its way, the material sets how it rings and stretches its
//! partials, and two pickups listen to it through a body filter.
mod params;
mod string;
#[cfg(test)]
mod tests;

pub use params::*;

use crate::dsp::{db_gain, drive, note_hz, sine, wrap, Noise};
use crate::expression::Tilt;
use crate::filter::{Svf, SvfCoefs};
use crate::param::Settings;
use crate::voices::{each, Keys, Performance};
use crate::{Clock, Instrument, NoteExpression};
use string::{Modes, Tuning};

const VOICES: usize = 8;
const BLOCK: u32 = 32;

#[derive(Clone, Copy)]
struct Voice {
    modes: Modes,
    note: u8,
    velocity: f32,
    held: bool,
    active: bool,
    /// Loudness, to know when the string is still.
    level: f32,
    expr: NoteExpression,
    tilt: [Tilt; 2],
}

pub struct Sculpture {
    s: Settings,
    sr: f32,
    keys: Keys,
    voices: Vec<Voice>,
    countdown: u32,
    vibrato: f32,
    noise: Noise,
    body: [[Svf; 3]; 2],
    perf: Performance,
    tuning: f32,
    retune: bool,
}

impl Sculpture {
    pub fn new(values: Vec<f32>, sr: f32) -> Self {
        let empty = Voice {
            modes: Modes::new(),
            note: 60,
            velocity: 0.0,
            held: false,
            active: false,
            level: 0.0,
            expr: NoteExpression::default(),
            tilt: Default::default(),
        };
        Self {
            s: Settings::new(specs(), values),
            sr,
            keys: Keys::new(VOICES),
            voices: vec![empty; VOICES],
            countdown: 0,
            vibrato: 0.0,
            noise: Noise::new(19),
            body: Default::default(),
            perf: Performance::default(),
            tuning: 440.0,
            retune: false,
        }
    }

    fn string_tuning(&self, note: u8) -> Tuning {
        let (ring, upper_loss, stiffness) =
            material(self.s.get(MATERIAL_X), self.s.get(MATERIAL_Y));
        let damper = (self.s.choice(DISTURBER) == 1)
            .then(|| (self.s.get(DISTURB_POS), self.s.get(DISTURB_AMOUNT)));
        Tuning {
            hz: note_hz(f32::from(note), self.tuning),
            sample_rate: self.sr,
            ring: ring / (1.0 + self.s.get(MEDIA_LOSS) * 8.0),
            upper_loss,
            stiffness,
            damper,
        }
    }

    /// Retunes the strings for vibrato, bend and the pull of a loud string.
    fn control_block(&mut self) {
        self.vibrato = wrap(self.vibrato + self.s.get(VIB_RATE) * BLOCK as f32 / self.sr);
        let depth = (self.s.get(VIB_DEPTH) + self.perf.wheel).min(1.0);
        let semis = sine(self.vibrato) * depth * 0.5 + self.perf.bend * 2.0;
        let tension = self.s.get(TENSION);
        let wanted = self.s.get(RESOLUTION) as usize;
        for i in 0..VOICES {
            if !self.voices[i].active {
                continue;
            }
            let pull = 1.0 + tension * self.voices[i].modes.energy().min(1.0) * 0.03;
            let tuning = self.string_tuning(self.voices[i].note);
            let bend = ((semis + self.voices[i].expr.bend) / 12.0).exp2() * pull;
            if depth > 0.0 || self.perf.bend != 0.0 || tension > 0.0 || self.retune {
                self.voices[i].modes.tune(&tuning, wanted, bend);
            }
            self.voices[i].modes.guard();
        }
        self.retune = false;
    }

    fn release(&mut self, i: usize) {
        if let Some(v) = self.voices.get_mut(i) {
            v.held = false;
        }
    }
}

impl Instrument for Sculpture {
    fn note_on(&mut self, pitch: u8, vel: u8) {
        let i = self.keys.press(pitch);
        let vel = f32::from(vel.clamp(1, 127)) / 127.0;
        let sens = self.s.get(VELOCITY);
        let amount = self.s.get(STRENGTH) * (1.0 - sens + sens * vel);
        let at = self.s.get(EXCITE_POS);
        let soft = 1.0 - self.s.get(HARDNESS) * (0.5 + 0.5 * vel);
        let tuning = self.string_tuning(pitch);
        let wanted = self.s.get(RESOLUTION) as usize;
        let kind = self.s.choice(EXCITER);
        let v = &mut self.voices[i];
        v.note = pitch;
        v.velocity = amount;
        v.held = true;
        v.active = true;
        v.expr = NoteExpression::default();
        v.tilt = Default::default();
        v.level = 1.0;
        v.modes.clear();
        v.modes.tune(&tuning, wanted, 1.0);
        match kind {
            0 => v.modes.pluck(at, amount * 0.5, soft),
            1 => v.modes.strike(at, amount * 0.6, soft),
            _ => {}
        }
        self.countdown = 0;
    }

    fn note_off(&mut self, pitch: u8) {
        for i in each(self.keys.lift(pitch)) {
            self.release(i);
        }
    }

    fn all_notes_off(&mut self) {
        for i in each(self.keys.clear()) {
            self.release(i);
        }
    }

    fn control(&mut self, number: u8, value: u16) {
        if let Some(down) = self.perf.take(number, value) {
            for i in each(self.keys.pedal(down)) {
                self.release(i);
            }
        }
    }

    fn express(&mut self, pitch: u8, e: NoteExpression) {
        for v in self.voices.iter_mut() {
            if v.note == pitch && v.active {
                v.expr = e;
                // The strings are tuned again at the next control block.
                self.retune = true;
            }
        }
        self.countdown = 0;
    }

    fn set_param(&mut self, index: usize, value: f32) {
        if self.s.set(index, value) {
            self.retune = true;
        }
    }

    fn clock(&mut self, clock: &Clock) {
        if clock.tuning_hz != self.tuning {
            self.tuning = clock.tuning_hz;
            self.retune = true;
        }
    }

    fn render(&mut self) -> (f32, f32) {
        if self.countdown == 0 {
            self.control_block();
            self.countdown = BLOCK;
        }
        self.countdown -= 1;
        let kind = self.s.choice(EXCITER);
        let at = self.s.get(EXCITE_POS);
        let disturber = self.s.choice(DISTURBER);
        let disturb_at = self.s.get(DISTURB_POS);
        let disturb = self.s.get(DISTURB_AMOUNT);
        let (a, b) = (self.s.get(PICKUP_A), self.s.get(PICKUP_B));
        let release = (-6.9 / (self.s.get(RELEASE) * self.sr)).exp();
        let strength = self.s.get(STRENGTH);
        let (mut left, mut right) = (0.0, 0.0);
        for i in 0..VOICES {
            let v = &mut self.voices[i];
            if !v.active {
                continue;
            }
            // The excitation per sample is scaled to the pitch so low and high strings
            // answer alike.
            let step = std::f32::consts::TAU * note_hz(f32::from(v.note), self.tuning) / self.sr;
            if v.held && kind >= 2 {
                let force = if kind == 2 {
                    // Friction: the bow drags the string, gripping less the faster they
                    // slip past each other, which keeps the string swinging.
                    let slip = (0.06 + 0.16 * v.velocity) - v.modes.velocity_at(at);
                    (slip * 40.0).tanh() * (0.2 + 0.8 / (1.0 + 8.0 * slip.abs())) * 0.6 * strength
                } else {
                    self.noise.next() * v.velocity * 0.6
                };
                v.modes.push_wide(at, force * step);
            }
            if disturber == 2 {
                // A fret or a stop close to the string: it pushes back when touched.
                let limit = 0.25 * (1.0 - disturb) + 0.01;
                let d = v.modes.displacement_at(disturb_at);
                if d > limit {
                    v.modes.push(disturb_at, -(d - limit) * 0.8);
                }
            }
            v.modes.step();
            if !v.held {
                v.modes.damp(release);
            }
            let la = v.modes.velocity_at(a);
            let lb = v.modes.velocity_at(b);
            let gain = v.expr.gain();
            left += v.tilt[0].tick(la, v.expr, self.sr) * gain;
            right += v.tilt[1].tick(lb, v.expr, self.sr) * gain;
            v.level += (la.abs() + lb.abs() - v.level) * 0.001;
            if v.level < 2e-5 && !(v.held && kind >= 2) {
                v.active = false;
                self.keys.free(i);
            }
        }
        let spread = self.s.get(SPREAD);
        let mid = (left + right) * 0.5;
        let out = [mid + (left - mid) * spread, mid + (right - mid) * spread];
        let gains = [
            (self.s.get(BODY_LOW), 180.0, 0.0),
            (self.s.get(BODY_MID), 900.0, 0.3),
            (self.s.get(BODY_HIGH), 3_500.0, 0.0),
        ];
        let drive_amount = self.s.get(DRIVE);
        let volume = db_gain(self.s.get(VOLUME)) * 0.6;
        let mut frame = [0.0; 2];
        for (ch, x) in out.into_iter().enumerate() {
            let mut y = x;
            for (band, (db, hz, res)) in gains.into_iter().enumerate() {
                let o = self.body[ch][band].tick(y, &SvfCoefs::new(hz, res, self.sr));
                let part = [o.low, o.band, o.high][band];
                y += part * (db_gain(db) - 1.0);
            }
            frame[ch] = crate::dsp::safe(drive(y * 0.5, drive_amount) * 2.0 * volume);
        }
        (frame[0], frame[1])
    }
}

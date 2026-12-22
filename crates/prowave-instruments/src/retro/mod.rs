//! Retro Synth: one panel with four engines (two analog oscillators, hard sync, wavetable
//! and FM), a multimode filter, two envelopes, an LFO, unison, glide and chorus.
mod params;
#[cfg(test)]
mod tests;
pub mod wavetable;

pub use params::*;

use crate::delay::Chorus;
use crate::dsp::{db_gain, note_hz, pulse, saw, sine, triangle, wrap, Noise};
use crate::env::{Adsr, AdsrTimes};
use crate::filter::{Svf, SvfCoefs};
use crate::param::Settings;
use crate::voices::{each, Keys, Performance};
use crate::{Clock, Instrument, NoteExpression};

const VOICES: usize = 12;
const STACK: usize = 5;
const BLOCK: u32 = 16;

#[derive(Clone, Copy, Default)]
struct Voice {
    note: u8,
    pitch: f32,
    velocity: f32,
    master: [f32; STACK],
    slave: [f32; STACK],
    last: f32,
    amp: Adsr,
    fenv: Adsr,
    filters: [Svf; 2],
    coefs: SvfCoefs,
    /// Cycles per sample of each unison copy.
    dt: [f32; STACK],
    shape: f32,
    expr: NoteExpression,
}

pub struct Retro {
    s: Settings,
    sr: f32,
    keys: Keys,
    voices: [Voice; VOICES],
    lfo: f32,
    lfo_value: f32,
    countdown: u32,
    noise: Noise,
    chorus: Chorus,
    perf: Performance,
    tuning: f32,
    last_note: f32,
}

impl Retro {
    pub fn new(values: Vec<f32>, sr: f32) -> Self {
        wavetable::prepare();
        let mut n = Noise::new(5);
        let voices = std::array::from_fn(|_| {
            let mut v = Voice::default();
            for p in v.master.iter_mut() {
                *p = n.unit();
            }
            v
        });
        Self {
            s: Settings::new(specs(), values),
            sr,
            keys: Keys::new(VOICES),
            voices,
            lfo: 0.0,
            lfo_value: 0.0,
            countdown: 0,
            noise: n,
            chorus: Chorus::new(sr),
            perf: Performance::default(),
            tuning: 440.0,
            last_note: 60.0,
        }
    }

    fn times(&self, first: usize) -> AdsrTimes {
        AdsrTimes::new(
            self.s.get(first),
            self.s.get(first + 1),
            self.s.get(first + 2),
            self.s.get(first + 3),
            self.sr,
        )
    }

    fn unison(&self) -> usize {
        (self.s.get(UNISON) as usize).clamp(1, STACK)
    }

    fn control_block(&mut self) {
        self.lfo = wrap(self.lfo + self.s.get(LFO_RATE) * BLOCK as f32 / self.sr);
        self.lfo_value = sine(self.lfo);
        let glide = self.s.get(GLIDE);
        let coeff = if glide <= 0.0 {
            1.0
        } else {
            1.0 - (-(BLOCK as f32) * 4.0 / (glide * self.sr)).exp()
        };
        let engine = self.s.choice(ENGINE);
        let vibrato = self.lfo_value * (self.s.get(VIBRATO) + self.perf.wheel).min(1.0) * 0.5;
        let bend = self.perf.bend * 2.0;
        let unison = self.unison();
        let spread = self.s.get(SPREAD) / 100.0;
        for v in self.voices.iter_mut().filter(|v| v.amp.active()) {
            v.pitch += (f32::from(v.note) - v.pitch) * coeff;
            let note = v.pitch + bend + vibrato + v.expr.bend;
            for (i, dt) in v.dt.iter_mut().enumerate().take(unison) {
                let off = if unison == 1 {
                    0.0
                } else {
                    (i as f32 / (unison - 1) as f32 * 2.0 - 1.0) * spread
                };
                *dt = (note_hz(note + off, self.tuning) / self.sr).min(0.45);
            }
            let env = v.fenv.level;
            let shape = self.lfo_value * self.s.get(LFO_SHAPE);
            v.shape = match engine {
                0 => shape * 0.4,
                1 => (self.s.get(SYNC_AMOUNT) + env * self.s.get(SYNC_ENV) + shape * 0.5)
                    .clamp(0.0, 1.5),
                2 => {
                    (self.s.get(POSITION) + env * self.s.get(POS_ENV) + shape * 0.5).clamp(0.0, 1.0)
                }
                _ => {
                    let amount = self.s.get(FM_AMOUNT);
                    (amount + env * self.s.get(FM_ENV) * 6.0 + shape * 4.0).clamp(0.0, 14.0)
                }
            };
            let track = (f32::from(v.note) - 60.0) / 12.0 * self.s.get(KEY_TRACK);
            let lfo = self.lfo_value * self.s.get(LFO_FILTER) * 3.0;
            let cutoff = self.s.get(CUTOFF)
                * (env * self.s.get(FILTER_ENV) * 6.0 + track + lfo + self.perf.pressure * 2.0)
                    .exp2()
                * v.expr.cutoff();
            v.coefs = SvfCoefs::new(cutoff, self.s.get(RESO), self.sr);
        }
    }
}

/// The wave of `shape` (0 saw, 1 square, 2 triangle).
fn wave(shape: usize, t: f32, dt: f32, pw: f32) -> f32 {
    match shape {
        0 => saw(t, dt),
        1 => pulse(t, dt, pw),
        _ => triangle(t),
    }
}

/// One sample of the oscillators of a voice.
fn oscillators(s: &Settings, v: &mut Voice, unison: usize, noise: &mut Noise) -> f32 {
    let engine = s.choice(ENGINE);
    let mut sum = 0.0;
    for i in 0..unison {
        let dt = v.dt[i];
        let m = v.master[i];
        let next = m + dt;
        v.master[i] = wrap(next);
        sum += match engine {
            0 => {
                let second = (s.get(INTERVAL) + s.get(DETUNE) / 100.0) / 12.0;
                let dt2 = (dt * second.exp2()).min(0.45);
                v.slave[i] = wrap(v.slave[i] + dt2);
                let pw = (s.get(PW) + v.shape).clamp(0.02, 0.98);
                let mix = s.get(BALANCE);
                wave(s.choice(SHAPE1), v.master[i], dt, pw) * (1.0 - mix)
                    + wave(s.choice(SHAPE2), v.slave[i], dt2, pw) * mix
            }
            1 => {
                let ratio = (v.shape * 3.0).exp2();
                let dt2 = (dt * ratio).min(0.45);
                v.slave[i] += dt2;
                // Hard sync: the slave starts again each time the master wraps.
                if next >= 1.0 {
                    v.slave[i] = (next - 1.0) / dt.max(1e-9) * dt2;
                }
                v.slave[i] = wrap(v.slave[i]);
                wave(s.choice(SYNC_SHAPE), v.slave[i], dt2, 0.5)
            }
            2 => {
                let second = dt * (s.get(WT_DETUNE) / 1200.0).exp2();
                v.slave[i] = wrap(v.slave[i] + second);
                let table = s.choice(TABLE);
                (wavetable::read(table, v.shape, v.master[i], dt)
                    + wavetable::read(table, v.shape, v.slave[i], second))
                    * 0.6
            }
            _ => {
                let ratio = s.get(RATIO) * (s.get(FINE) / 1200.0).exp2();
                v.slave[i] = wrap(v.slave[i] + dt * ratio);
                let fb = v.last * s.get(FEEDBACK) * 0.25;
                let modulator = sine(v.slave[i] + fb);
                v.last = modulator;
                sine(v.master[i] + modulator * v.shape / std::f32::consts::TAU)
            }
        };
    }
    let mut out = sum / (unison as f32).sqrt();
    if engine == 0 {
        out += noise.next() * s.get(NOISE);
    }
    out
}

impl Instrument for Retro {
    fn note_on(&mut self, pitch: u8, vel: u8) {
        let i = self.keys.press(pitch);
        let glide = self.s.get(GLIDE) > 0.0;
        let from = if glide {
            self.last_note
        } else {
            f32::from(pitch)
        };
        self.last_note = f32::from(pitch);
        let v = &mut self.voices[i];
        v.note = pitch;
        v.pitch = from;
        v.expr = NoteExpression::default();
        v.velocity = f32::from(vel.clamp(1, 127)) / 127.0;
        v.amp.start();
        v.fenv.start();
        self.countdown = 0;
    }

    fn note_off(&mut self, pitch: u8) {
        for i in each(self.keys.lift(pitch)) {
            self.voices[i].amp.release();
            self.voices[i].fenv.release();
        }
    }

    fn all_notes_off(&mut self) {
        for i in each(self.keys.clear()) {
            self.voices[i].amp.release();
            self.voices[i].fenv.release();
        }
    }

    fn control(&mut self, number: u8, value: u16) {
        if let Some(down) = self.perf.take(number, value) {
            for i in each(self.keys.pedal(down)) {
                self.voices[i].amp.release();
                self.voices[i].fenv.release();
            }
        }
    }

    fn express(&mut self, pitch: u8, e: NoteExpression) {
        for v in self.voices.iter_mut() {
            if v.note == pitch && v.amp.active() {
                v.expr = e;
            }
        }
        self.countdown = 0;
    }

    fn set_param(&mut self, index: usize, value: f32) {
        self.s.set(index, value);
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
        let amp = self.times(A_ATTACK);
        let filter = self.times(F_ATTACK);
        let unison = self.unison();
        let kind = self.s.choice(FILTER);
        let mut mix = 0.0;
        for (i, v) in self.voices.iter_mut().enumerate() {
            if !v.amp.active() {
                continue;
            }
            let a = v.amp.next(&amp);
            let _ = v.fenv.next(&filter);
            let x = oscillators(&self.s, v, unison, &mut self.noise);
            let first = v.filters[0].tick(x, &v.coefs);
            let y = match kind {
                0 => v.filters[1].tick(first.low, &v.coefs).low,
                1 => first.low,
                2 => first.high,
                _ => first.band,
            };
            mix += y * a * (0.3 + 0.7 * v.velocity) * v.expr.gain();
            if !v.amp.active() {
                self.keys.free(i);
            }
        }
        let gain = db_gain(self.s.get(VOLUME)) * 0.5;
        let (l, r) = self.chorus.tick(mix * gain, self.s.get(CHORUS));
        (crate::dsp::safe(l), crate::dsp::safe(r))
    }
}

//! Alchemy (lite): two sources, a virtual analog stack and a sample (played or cut into
//! grains), a filter, a morph pad between four snapshots, a multi-stage envelope, an LFO
//! and an arpeggiator.
mod arp;
pub mod mseg;
mod params;
mod source;
#[cfg(test)]
mod tests;

pub use params::*;
pub use source::built_in;

use crate::dsp::{db_gain, note_hz, pulse, saw, sine, triangle, wrap, Noise};
use crate::env::{Adsr, AdsrTimes};
use crate::filter::{Svf, SvfCoefs};
use crate::param::Settings;
use crate::sample::Sample;
use crate::voices::{each, Keys, Performance};
use crate::{Clock, Instrument, NoteExpression};
use arp::{Act, Arp, Style};
use source::{Cloud, Player};

const VOICES: usize = 10;
const STACK: usize = 7;
const BLOCK: u32 = 16;

/// What the modulation gives a voice until the next control block.
#[derive(Clone, Copy, Default)]
struct Target {
    coefs: SvfCoefs,
    pitch: f32,
    volume: f32,
    mix: f32,
    position: f32,
    detune: f32,
}

#[derive(Clone, Copy, Default)]
struct Voice {
    note: u8,
    velocity: f32,
    phase: [f32; STACK],
    amp: Adsr,
    player: Player,
    filter: Svf,
    age: f32,
    released: f32,
    target: Target,
    expr: NoteExpression,
}

pub struct Alchemy {
    s: Settings,
    sr: f32,
    sample: Sample,
    keys: Keys,
    voices: Vec<Voice>,
    arp: Arp,
    clock: Clock,
    lfo: f32,
    countdown: u32,
    noise: Noise,
    perf: Performance,
    arp_was_on: bool,
}

impl Alchemy {
    pub fn new(values: Vec<f32>, sample: Option<Sample>, sr: f32) -> Self {
        let s = Settings::new(specs(), values);
        let arp_was_on = s.on(ARP_ON);
        Self {
            s,
            sr,
            sample: sample.unwrap_or_else(built_in),
            keys: Keys::new(VOICES),
            voices: vec![Voice::default(); VOICES],
            arp: Arp::new(),
            clock: Clock::default(),
            lfo: 0.0,
            countdown: 0,
            noise: Noise::new(23),
            perf: Performance::default(),
            arp_was_on,
        }
    }

    fn mseg_points(&self) -> [mseg::Point; MSEG_POINTS] {
        std::array::from_fn(|i| {
            (
                self.s.get(MSEG_FIRST + i * 2),
                self.s.get(MSEG_FIRST + i * 2 + 1),
            )
        })
    }

    /// The pad's position after modulation and the morphed values there.
    fn morph(&self, x: f32, y: f32) -> [f32; CORNER_FIELDS] {
        let w = [(1.0 - x) * (1.0 - y), x * (1.0 - y), (1.0 - x) * y, x * y];
        std::array::from_fn(|field| {
            let at = |c: usize| self.s.get(CORNER_FIRST + c * CORNER_FIELDS + field);
            // Cutoff moves on a logarithmic scale.
            if field == 1 {
                (0..CORNERS).map(|c| at(c).ln() * w[c]).sum::<f32>().exp()
            } else {
                (0..CORNERS).map(|c| at(c) * w[c]).sum()
            }
        })
    }

    fn control_block(&mut self) {
        self.lfo = wrap(self.lfo + self.s.get(LFO_RATE) * BLOCK as f32 / self.sr);
        let lfo = sine(self.lfo) * self.s.get(LFO_DEPTH);
        let points = self.mseg_points();
        let sustain = self.s.choice(MSEG_SUSTAIN).saturating_sub(1);
        let looped = self.s.on(MSEG_LOOP);
        let mseg_target = self.s.choice(MSEG_TARGET);
        let mseg_depth = self.s.get(MSEG_DEPTH);
        let lfo_target = self.s.choice(LFO_TARGET);
        for i in 0..self.voices.len() {
            let v = self.voices[i];
            if !v.amp.active() {
                continue;
            }
            let env = mseg::level(&points, sustain, looped, v.age, v.released) * mseg_depth;
            // What each destination gets (indexed as `TARGETS`).
            let mut m = [0.0f32; 7];
            m[mseg_target.min(6)] += env;
            m[lfo_target.min(6)] += lfo;
            let x = (self.s.get(MORPH_X) + m[4]).clamp(0.0, 1.0);
            let y = (self.s.get(MORPH_Y) + m[5]).clamp(0.0, 1.0);
            let (mix, cutoff, reso, position, detune) = if self.s.on(MORPH_ON) {
                let c = self.morph(x, y);
                (c[0], c[1], c[2], c[3], c[4])
            } else {
                (
                    self.s.get(MIX),
                    self.s.get(CUTOFF),
                    self.s.get(RESO),
                    self.s.get(B_START),
                    self.s.get(A_DETUNE),
                )
            };
            let level = v.amp.level;
            let cutoff = cutoff
                * (m[1] * 5.0 + self.s.get(FILTER_ENV) * level * 4.0 + self.perf.pressure * 2.0)
                    .exp2()
                * v.expr.cutoff();
            self.voices[i].target = Target {
                coefs: SvfCoefs::new(cutoff, reso, self.sr),
                pitch: m[2] * 12.0 + self.perf.bend * 2.0 + v.expr.bend,
                volume: (1.0 + m[3]).clamp(0.0, 2.0) * v.expr.gain(),
                mix: mix.clamp(0.0, 1.0),
                position: (position + m[6]).clamp(0.0, 1.0),
                detune,
            };
        }
    }

    fn start(&mut self, pitch: u8, velocity: f32) {
        let i = self.keys.press(pitch);
        let position = self.s.get(B_START);
        let v = &mut self.voices[i];
        v.note = pitch;
        v.velocity = velocity;
        v.expr = NoteExpression::default();
        v.age = 0.0;
        v.released = 0.0;
        v.amp.start();
        v.player.start(&self.sample, position);
        self.countdown = 0;
    }

    fn release_voice(&mut self, i: usize) {
        let v = &mut self.voices[i];
        v.released = v.age.max(1e-3);
        v.amp.release();
    }

    fn stop(&mut self, pitch: u8) {
        for i in each(self.keys.lift(pitch)) {
            self.release_voice(i);
        }
    }

    fn arpeggiate(&mut self) {
        let style = Style {
            mode: self.s.choice(ARP_MODE),
            octaves: self.s.choice(ARP_OCTAVES).max(1),
            beats: ARP_BEATS[self.s.choice(ARP_RATE).min(5)],
            gate: f64::from(self.s.get(ARP_GATE)),
        };
        let step = f64::from(self.clock.bpm) / 60.0 / f64::from(self.sr);
        let random = (self.noise.unit() * 1e6) as u32;
        let acts = self
            .arp
            .tick(self.clock.playing, self.clock.beat, step, &style, random);
        for act in acts.into_iter().flatten() {
            match act {
                Act::Start(p) => self.start(p, 0.8),
                Act::Stop(p) => self.stop(p),
            }
        }
    }
}

fn wave(kind: usize, t: f32, dt: f32) -> f32 {
    match kind {
        0 => saw(t, dt),
        1 => pulse(t, dt, 0.5),
        2 => triangle(t),
        _ => sine(t),
    }
}

impl Instrument for Alchemy {
    fn note_on(&mut self, pitch: u8, vel: u8) {
        if self.s.on(ARP_ON) {
            self.arp.add(pitch);
        } else {
            self.start(pitch, f32::from(vel.clamp(1, 127)) / 127.0);
        }
    }

    fn note_off(&mut self, pitch: u8) {
        if self.s.on(ARP_ON) {
            self.arp.remove(pitch);
        } else {
            self.stop(pitch);
        }
    }

    fn all_notes_off(&mut self) {
        self.arp.clear();
        for i in each(self.keys.clear()) {
            self.release_voice(i);
        }
    }

    fn control(&mut self, number: u8, value: u16) {
        if let Some(down) = self.perf.take(number, value) {
            for i in each(self.keys.pedal(down)) {
                self.release_voice(i);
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
        let on = self.s.on(ARP_ON);
        if on != self.arp_was_on {
            self.arp_was_on = on;
            self.all_notes_off();
        }
    }

    fn clock(&mut self, clock: &Clock) {
        self.clock = *clock;
    }

    fn render(&mut self) -> (f32, f32) {
        if self.arp_was_on {
            self.arpeggiate();
        }
        if self.countdown == 0 {
            self.control_block();
            self.countdown = BLOCK;
        }
        self.countdown -= 1;
        let times = AdsrTimes::new(
            self.s.get(ATTACK),
            self.s.get(DECAY),
            self.s.get(SUSTAIN),
            self.s.get(RELEASE),
            self.sr,
        );
        let unison = self.s.choice(UNISON).clamp(1, STACK);
        let kind = self.s.choice(WAVE);
        let a_semi = self.s.get(A_SEMI);
        let b_semi = self.s.get(B_SEMI);
        let granular = self.s.choice(B_MODE) == 1;
        let looped = self.s.on(B_LOOP);
        let filter = self.s.choice(FILTER);
        let (a_level, b_level) = (self.s.get(A_LEVEL), self.s.get(B_LEVEL));
        let cloud_base = (
            self.s.get(GRAIN_MS) * 0.001 * self.sr,
            self.sr / self.s.get(DENSITY),
            self.s.get(SPRAY),
            self.s.get(GRAIN_PITCH),
        );
        let dt_sample = 1.0 / self.sr;
        let (mut left, mut right) = (0.0, 0.0);
        for i in 0..self.voices.len() {
            let v = &mut self.voices[i];
            if !v.amp.active() {
                continue;
            }
            let amp = v.amp.next(&times);
            v.age += dt_sample;
            let t = v.target;
            let note = f32::from(v.note) + t.pitch;
            let hz = note_hz(note + a_semi, self.clock.tuning_hz);
            let (mut al, mut ar) = (0.0, 0.0);
            for (u, phase) in v.phase.iter_mut().take(unison).enumerate() {
                let spread = if unison == 1 {
                    0.0
                } else {
                    u as f32 / (unison - 1) as f32 * 2.0 - 1.0
                };
                let dt = (hz * (spread * t.detune / 1200.0).exp2() / self.sr).min(0.45);
                *phase = wrap(*phase + dt);
                let x = wave(kind, *phase, dt);
                // Unison copies spread across the stereo field.
                al += x * (1.0 - spread.max(0.0) * 0.7);
                ar += x * (1.0 + spread.min(0.0) * 0.7);
            }
            let norm = a_level / (unison as f32).sqrt();
            let offset = note + b_semi - f32::from(self.sample.root);
            let step = f64::from((offset / 12.0).exp2() * self.sample.rate / self.sr);
            let b = if granular {
                let cloud = Cloud {
                    position: t.position,
                    length: cloud_base.0,
                    interval: cloud_base.1,
                    spray: cloud_base.2,
                    spread_cents: cloud_base.3,
                };
                v.player.grains(&self.sample, step, &cloud, &mut self.noise)
            } else {
                v.player.play(&self.sample, step, looped)
            } * b_level;
            let a_gain = (1.0 - t.mix).sqrt() * norm;
            let b_gain = t.mix.sqrt();
            let gain = amp * t.volume * (0.3 + 0.7 * v.velocity);
            let mono = (al + ar) * 0.5 * a_gain + b * b_gain;
            let side = (al - ar) * 0.5 * a_gain;
            let filtered = v.filter.mode(mono, &t.coefs, filter.min(2));
            left += (filtered + side) * gain;
            right += (filtered - side) * gain;
            if !v.amp.active() {
                self.keys.free(i);
            }
        }
        let gain = db_gain(self.s.get(VOLUME)) * 0.6;
        (
            crate::dsp::safe(left * gain),
            crate::dsp::safe(right * gain),
        )
    }
}

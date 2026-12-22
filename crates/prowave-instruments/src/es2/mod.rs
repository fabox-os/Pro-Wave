//! ES2, a vector synthesizer: three oscillators (the first with FM from the second), two
//! filters, distortion, three envelopes, two LFOs, a vector envelope and a ten slot router.
mod params;
mod router;
#[cfg(test)]
mod tests;
mod voice;

pub use params::*;
pub use voice::triangle_weights;

use crate::dsp::{sine, soft_clip, triangle, wrap, Noise};
use crate::env::AdsrTimes;
use crate::filter::OnePole;
use crate::param::Settings;
use crate::voices::{each, Keys, Performance};
use crate::{Clock, Instrument, NoteExpression};
use router::{Frame, Mod};
use voice::Voice;

const VOICES: usize = 16;
/// Modulation is worked out again every this many samples.
const BLOCK: u32 = 16;

pub struct Es2 {
    s: Settings,
    sr: f32,
    keys: Keys,
    voices: [Voice; VOICES],
    mods: [Mod; VOICES],
    /// Keys held in mono and legato modes, oldest first.
    stack: [u8; 16],
    stacked: usize,
    lfo_phase: [f32; 2],
    lfo_hold: [f32; 2],
    noise: Noise,
    perf: Performance,
    tuning: f32,
    countdown: u32,
    frame: Frame,
    tone: OnePole,
    /// The routed pan and distortion modulation of the newest sounding voice.
    post: (f32, f32),
}

impl Es2 {
    pub fn new(values: Vec<f32>, sr: f32) -> Self {
        Self {
            s: Settings::new(specs(), values),
            sr,
            keys: Keys::new(VOICES),
            voices: std::array::from_fn(|i| Voice::new(i as u32 + 1)),
            mods: [Mod::default(); VOICES],
            stack: [0; 16],
            stacked: 0,
            lfo_phase: [0.0; 2],
            lfo_hold: [0.0; 2],
            noise: Noise::new(7),
            perf: Performance::default(),
            tuning: 440.0,
            countdown: 0,
            frame: Frame::default(),
            tone: OnePole::default(),
            post: (0.0, 0.0),
        }
    }

    fn times(&self) -> [AdsrTimes; 3] {
        let t = |a, d, sus, r| {
            AdsrTimes::new(
                self.s.get(a),
                self.s.get(d),
                self.s.get(sus),
                self.s.get(r),
                self.sr,
            )
        };
        [
            t(ATTACK1, DECAY1, SUSTAIN1, RELEASE1),
            t(ATTACK2, DECAY2, SUSTAIN2, RELEASE2),
            t(ATTACK3, DECAY3, SUSTAIN3, RELEASE3),
        ]
    }

    fn mono(&self) -> bool {
        self.s.choice(VOICE_MODE) != 0
    }

    fn lfo(&mut self, i: usize, rate: f32) -> f32 {
        let wave = self.s.choice(if i == 0 { LFO1_WAVE } else { LFO2_WAVE });
        let next = self.lfo_phase[i] + rate * BLOCK as f32 / self.sr;
        if next >= 1.0 {
            self.lfo_hold[i] = self.noise.next();
        }
        let p = wrap(next);
        self.lfo_phase[i] = p;
        match wave {
            0 => sine(p),
            1 => triangle(p),
            2 => 2.0 * p - 1.0,
            3 => {
                if p < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            _ => self.lfo_hold[i],
        }
    }

    /// Works out the modulation of every sounding voice.
    fn control_block(&mut self) {
        let range = self.s.get(BEND_RANGE);
        let rate1 = self.s.get(LFO1_RATE);
        let lfo = [self.lfo(0, rate1), {
            let r = self.s.get(LFO2_RATE);
            self.lfo(1, r)
        }];
        self.frame = Frame {
            sample_rate: self.sr,
            sample_time: 1.0 / self.sr,
            tuning: self.tuning,
            bend: self.perf.bend,
            bend_semis: self.perf.bend * range,
            wheel: self.perf.wheel,
            pressure: self.perf.pressure,
            lfo,
            vector: (0.0, 0.0),
        };
        let glide = self.s.get(GLIDE);
        let coeff = if glide <= 0.0 {
            1.0
        } else {
            1.0 - (-(BLOCK as f32) * 4.0 / (glide * self.sr)).exp()
        };
        for i in 0..VOICES {
            if !self.voices[i].active() {
                continue;
            }
            let v = &mut self.voices[i];
            v.pitch += (f32::from(v.note) - v.pitch) * coeff;
            self.frame.vector = router::vector_at(&self.s, v.age, v.vector_released);
            // The router hears this note's pressure, and its bend moves its pitch.
            let mut frame = self.frame;
            frame.bend_semis += v.expr.bend;
            frame.pressure = (frame.pressure + v.expr.pressure).min(1.0);
            let amounts = router::route(&self.s, v, &frame);
            self.post = (amounts[17], amounts[15]);
            self.mods[i] = voice::prepare(&self.s, v, &frame, &amounts);
        }
    }

    fn start(&mut self, i: usize, pitch: u8, vel: f32, retrigger: bool) {
        let was = self.voices[i].active();
        if !was {
            self.voices[i] = Voice::new(u32::from(pitch) + i as u32 * 131);
            self.voices[i].pitch = f32::from(pitch);
        }
        self.voices[i].start(pitch, vel, retrigger || !was);
        self.countdown = 0;
    }

    fn release_voice(&mut self, i: usize) {
        if let Some(v) = self.voices.get_mut(i) {
            v.vector_released = v.age.max(1e-3);
            v.release();
        }
    }
}

impl Instrument for Es2 {
    fn note_on(&mut self, pitch: u8, vel: u8) {
        let vel = f32::from(vel.clamp(1, 127)) / 127.0;
        if self.mono() {
            let legato = self.s.choice(VOICE_MODE) == 2 && self.stacked > 0;
            if self.stacked == self.stack.len() {
                self.stack.copy_within(1.., 0);
                self.stacked -= 1;
            }
            self.stack[self.stacked] = pitch;
            self.stacked += 1;
            self.start(0, pitch, vel, !legato);
            return;
        }
        let i = self.keys.press(pitch);
        self.start(i, pitch, vel, true);
    }

    fn note_off(&mut self, pitch: u8) {
        if self.mono() {
            if let Some(at) = self.stack[..self.stacked].iter().position(|&p| p == pitch) {
                self.stack.copy_within(at + 1..self.stacked, at);
                self.stacked -= 1;
                if self.stacked == 0 {
                    self.release_voice(0);
                } else {
                    let back = self.stack[self.stacked - 1];
                    let vel = self.voices[0].velocity;
                    let retrigger = self.s.choice(VOICE_MODE) == 1;
                    self.start(0, back, vel, retrigger);
                }
            }
            return;
        }
        for i in each(self.keys.lift(pitch)) {
            self.release_voice(i);
        }
    }

    fn all_notes_off(&mut self) {
        self.stacked = 0;
        let _ = self.keys.clear();
        for i in 0..VOICES {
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
        for v in self
            .voices
            .iter_mut()
            .filter(|v| v.note == pitch && v.active())
        {
            v.expr = e;
        }
        self.countdown = 0;
    }

    fn set_param(&mut self, index: usize, value: f32) {
        if self.s.set(index, value) && index == VOICE_MODE {
            self.all_notes_off();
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
        let times = self.times();
        let mut mix = 0.0;
        for i in 0..VOICES {
            if !self.voices[i].active() {
                continue;
            }
            mix += self.voices[i].tick(&self.s, &self.mods[i], &self.frame, &times);
            if !self.voices[i].active() {
                self.keys.free(i);
            }
        }
        let pan = self.post.0.clamp(-1.0, 1.0);
        let amount = (self.s.get(DIST_AMOUNT) + self.post.1).clamp(0.0, 1.0);
        let mut dist = mix;
        match self.s.choice(DIST) {
            1 => dist = soft_clip(mix * (1.0 + amount * 15.0)) / (1.0 + amount * 2.0),
            2 => {
                let limit = 1.0 - amount * 0.8;
                dist = (mix * (1.0 + amount * 6.0)).clamp(-limit, limit) / (1.0 + amount);
            }
            _ => {}
        }
        if self.s.choice(DIST) != 0 {
            let a = OnePole::coeff(self.s.get(DIST_TONE), self.sr);
            dist = self.tone.low(dist, a);
        }
        let x = crate::dsp::safe(dist);
        (x * (1.0 - pan.max(0.0)), x * (1.0 + pan.min(0.0)))
    }
}

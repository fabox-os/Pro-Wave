//! The Drum Machine: 48 pads, each a synthesized drum or a sample, played from the keys 36 to
//! 83 (the General MIDI percussion layout), as a track instrument. Logic Pro equivalent: Drum
//! Machine Designer, whose pads are each a Quick Sampler with its own channel strip.
//!
//! The synthesized drums are made from oscillators and noise, with no samples, in the manner of
//! the classic analogue machines (see [`synth`]). A *Sample* pad plays a loaded sample: its
//! part between Start and End, forwards or backwards, once (One Shot) or while the key is held
//! (Gate, which can loop a part of it), with an attack and a release. Each pad has Tune, Decay, Tone and a Choke group:
//! starting a pad cuts the sounding drums of the same group (a closed hi-hat cutting an open
//! one). Then comes its channel strip: filter, insert effects, fader, pan, mute, solo and sends
//! to the buses (see [`strip`]). 32 voices; the oldest is stolen.
//!
//! Loading samples reads files and effects allocate, so a kit is built off the audio thread
//! (the app does it in the background); changing a pad's settings is allocation free and works
//! while it plays.

use std::sync::Arc;

mod align;
mod meters;
mod pad;
mod strip;
mod synth;

pub use crate::sample_file::SampleData;
pub use meters::PadMeters;
pub use pad::{
    default_kit, key_of, pad_of, PadKind, PadSend, PadSettings, BANK, FIRST_KEY, MAX_CHOKE, PADS,
    PAD_SENDS,
};

use crate::fx::{Chain, MAX_FX_PARAMS};
use strip::{Sends, Strip, TAIL_SECONDS};
use synth::{corner, OnePole};

/// Drums that can sound at once.
pub const VOICES: usize = 32;

#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    pad: u8,
    kind: PadKind,
    choke: u8,
    /// Frames since the hit.
    n: u32,
    vel: f32,
    /// The level from the velocity.
    gain: f32,
    tune_ratio: f32,
    decay: f32,
    tone: f32,
    ph: [f32; 6],
    f1: OnePole,
    f2: OnePole,
    /// A sample pad's position, in frames from where it started.
    pos: f64,
    /// Rising from 0 over the attack.
    attack: f32,
    attack_step: f32,
    /// 1 normally; falling when the voice is being cut by a choke or let go.
    fade: f32,
    fade_mul: f32,
}

impl Voice {
    const IDLE: Voice = Voice {
        active: false,
        pad: 0,
        kind: PadKind::Kick,
        choke: 0,
        n: 0,
        vel: 0.0,
        gain: 0.0,
        tune_ratio: 1.0,
        decay: 1.0,
        tone: 0.5,
        ph: [0.0; 6],
        f1: OnePole(0.0),
        f2: OnePole(0.0),
        pos: 0.0,
        attack: 1.0,
        attack_step: 1.0,
        fade: 1.0,
        fade_mul: 1.0,
    };
}

/// The drum machine: the pads, their strips and the voices.
pub struct DrumMachine {
    sr: f32,
    pads: [PadSettings; PADS],
    samples: [Option<Arc<SampleData>>; PADS],
    strips: [Strip; PADS],
    align: align::Align,
    voices: [Voice; VOICES],
    /// Each pad's voices of this frame, summed.
    frame: [[f32; 2]; PADS],
    sends: Sends,
    levels: meters::Levels,
    noise: u32,
}

impl DrumMachine {
    /// A machine at `sample_rate` Hz with `pads` and the samples of its sample pads. Allocation
    /// free; build it off the audio thread when it has samples (the app does).
    pub fn new(
        pads: [PadSettings; PADS],
        samples: [Option<Arc<SampleData>>; PADS],
        sample_rate: f32,
    ) -> Self {
        let sr = if sample_rate.is_finite() {
            sample_rate.clamp(8_000.0, 384_000.0)
        } else {
            48_000.0
        };
        let pads = pads.map(PadSettings::clamped);
        let mut machine = Self {
            sr,
            pads,
            samples,
            strips: std::array::from_fn(|_| Strip::default()),
            align: align::Align::default(),
            voices: [Voice::IDLE; VOICES],
            frame: [[0.0; 2]; PADS],
            sends: Sends::new(),
            levels: meters::Levels::default(),
            noise: 0x1234_5678,
        };
        for (strip, s) in machine.strips.iter_mut().zip(&machine.pads) {
            strip.set(s, sr);
        }
        machine.sends.set(&machine.pads);
        machine
    }

    /// Puts an insert chain on pad `index`. Call it while building the machine, before it goes
    /// to the audio thread (it drops the chain it replaces).
    pub fn set_chain(&mut self, index: usize, chain: Option<Box<Chain>>) {
        if let Some(s) = self.strips.get_mut(index) {
            s.chain = chain;
        }
        self.align.make_room(&self.strips, self.sr);
    }

    /// Where the peak level of each pad's strip goes, for a mixer to read. Call it while
    /// building the machine (it drops what it replaces).
    pub fn set_meters(&mut self, meters: Arc<PadMeters>) {
        self.levels.send_to(meters);
    }

    /// The delay the pads' look-ahead puts on the machine, in samples: every pad comes out this
    /// late.
    pub fn latency_samples(&self) -> usize {
        self.align.latency()
    }

    /// New settings for effect `slot` of pad `index`'s inserts while it plays (no allocation).
    pub fn set_pad_fx(
        &mut self,
        index: usize,
        slot: usize,
        params: [f32; MAX_FX_PARAMS],
        bypass: bool,
    ) {
        if let Some(fx) = self
            .strips
            .get_mut(index)
            .and_then(|s| s.chain.as_mut())
            .and_then(|c| c.fx.get_mut(slot))
        {
            fx.set(params, bypass);
        }
        self.align.measure(&self.strips);
    }

    /// New settings for pad `index` (put into range); allocation free, so a pad can be tuned
    /// while the kit plays. A pad that is a different kind keeps its sample, if it has one.
    pub fn set_pad(&mut self, index: usize, settings: PadSettings) {
        if let Some(p) = self.pads.get_mut(index) {
            *p = settings.clamped();
            self.strips[index].set(p, self.sr);
            self.sends.set(&self.pads);
        }
    }

    /// The pads' settings.
    pub fn pads(&self) -> &[PadSettings; PADS] {
        &self.pads
    }

    /// How many drums are sounding.
    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    /// What the pads sent to the buses in the last frame: `(bus, left, right)`.
    pub fn sends(&self) -> impl Iterator<Item = (u16, f32, f32)> + '_ {
        self.sends.frames()
    }

    /// Hits the pad `key` plays (36 to 83; any other key does nothing) at `velocity`.
    pub fn note_on(&mut self, key: u8, velocity: u8) {
        let Some(pad) = pad_of(key) else {
            return;
        };
        let s = self.pads[pad];
        if s.kind == PadKind::Empty
            || (s.kind == PadKind::Sample
                && self.samples[pad]
                    .as_ref()
                    .is_none_or(|d| d.frames.is_empty()))
        {
            return;
        }
        // Choke: the sounding drums of this pad's group are cut short.
        if s.choke > 0 {
            let cut = (-6.9078 / (0.012 * self.sr)).exp();
            for v in self
                .voices
                .iter_mut()
                .filter(|v| v.active && v.choke == s.choke)
            {
                v.fade_mul = cut;
            }
        }
        let slot = self
            .voices
            .iter()
            .position(|v| !v.active)
            .or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, v)| v.n)
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        let vel = f32::from(velocity.clamp(1, 127)) / 127.0;
        let attack_frames = s.attack_ms / 1000.0 * self.sr;
        self.voices[slot] = Voice {
            active: true,
            pad: pad as u8,
            kind: s.kind,
            choke: s.choke,
            vel,
            gain: vel.powf(1.3),
            tune_ratio: 2f32.powf(s.tune / 12.0),
            decay: s.decay,
            tone: s.tone,
            attack: if attack_frames >= 1.0 { 0.0 } else { 1.0 },
            attack_step: 1.0 / attack_frames.max(1.0),
            ..Voice::IDLE
        };
    }

    /// The key coming up lets go of a Gate pad; the others play on.
    pub fn note_off(&mut self, key: u8) {
        let Some(pad) = pad_of(key) else {
            return;
        };
        let s = &self.pads[pad];
        if !s.gate {
            return;
        }
        let fall = (-6.9078 / (s.release_ms / 1000.0 * self.sr).max(1.0)).exp();
        for v in self
            .voices
            .iter_mut()
            .filter(|v| v.active && usize::from(v.pad) == pad)
        {
            v.fade_mul = v.fade_mul.min(fall);
        }
    }

    /// Cuts every sounding drum (a quick fade).
    pub fn all_notes_off(&mut self) {
        let cut = (-6.9078 / (0.02 * self.sr)).exp();
        for v in self.voices.iter_mut().filter(|v| v.active) {
            v.fade_mul = cut;
        }
    }

    #[inline]
    fn white(&mut self) -> f32 {
        // xorshift32, scaled to -1..1.
        let mut x = self.noise;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.noise = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// One frame of the voices, summed into their pads.
    fn render_voices(&mut self) {
        self.frame = [[0.0; 2]; PADS];
        let tail = (TAIL_SECONDS * self.sr) as u32;
        for i in 0..VOICES {
            if !self.voices[i].active {
                continue;
            }
            let noise = self.white();
            let mut v = self.voices[i];
            let pad = usize::from(v.pad);
            let (l, r) = if v.kind == PadKind::Sample {
                self.sample_voice(&mut v)
            } else {
                let s = synth::next(&mut v, noise, self.sr);
                (s, s)
            };
            v.fade *= v.fade_mul;
            v.attack = (v.attack + v.attack_step).min(1.0);
            let g = v.fade * v.attack * v.gain;
            self.frame[pad][0] += l * g;
            self.frame[pad][1] += r * g;
            self.strips[pad].tail = tail;
            v.n = v.n.saturating_add(1);
            if v.fade < 1e-3 || !(l * g).is_finite() {
                v.active = false;
            }
            self.voices[i] = v;
        }
    }

    /// One frame of the machine, `(left, right)`. Does not allocate.
    pub fn render(&mut self) -> (f32, f32) {
        self.render_voices();
        self.sends.clear();
        let solo = self.pads.iter().any(|p| p.solo);
        let (mut l, mut r) = (0.0f32, 0.0f32);
        for (i, strip) in self.strips.iter_mut().enumerate() {
            if strip.tail == 0 {
                continue;
            }
            strip.tail -= 1;
            let s = &self.pads[i];
            let (a, b) = strip.process(s, self.frame[i][0], self.frame[i][1]);
            let (a, b) = self.align.delay(i, a, b);
            if s.mute || (solo && !s.solo) || !(a.is_finite() && b.is_finite()) {
                continue;
            }
            l += a;
            r += b;
            self.sends.add(s, a, b);
            self.levels.hear(i, a, b);
        }
        self.align.advance();
        self.levels.advance();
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

    /// The next frame of a sample voice; sets `v.active` false when the part is over.
    fn sample_voice(&self, v: &mut Voice) -> (f32, f32) {
        let pad = usize::from(v.pad);
        let Some(sample) = self.samples[pad].as_ref() else {
            v.active = false;
            return (0.0, 0.0);
        };
        let s = &self.pads[pad];
        let frames = &sample.frames;
        let len = frames.len() as f64;
        let from = (len * f64::from(s.start)).floor();
        let to = (len * f64::from(s.end)).ceil().min(len);
        let part = (to - from).max(0.0);
        let rate = f64::from(sample.sample_rate.max(1)) / f64::from(self.sr);
        let step = (f64::from(v.tune_ratio) * rate).clamp(1e-4, 64.0);
        // The loop, counted like `v.pos` (from the end of the part when it plays backwards).
        let lap = (s.looped && s.gate)
            .then(|| {
                let a = (len * f64::from(s.loop_start)).floor() - from;
                let b = (len * f64::from(s.loop_end)).ceil().min(len) - from;
                let (a, b) = if s.reverse {
                    (part - b, part - a)
                } else {
                    (a, b)
                };
                (a.clamp(0.0, part), b.clamp(0.0, part))
            })
            .filter(|(a, b)| b - a >= 2.0);
        // The part of it that plays, and a short fade at its end.
        let limit = (part * f64::from(v.decay.min(1.0))).max(2.0).min(part);
        let fade_len = (0.005 * f64::from(sample.sample_rate)).max(1.0);
        if lap.is_none() && v.pos >= limit {
            v.active = false;
            return (0.0, 0.0);
        }
        let i = v.pos.floor() as i64;
        let f = (v.pos - i as f64) as f32;
        let at = |j: i64| -> [f32; 2] {
            // Past the loop's end comes its start again.
            let j = match lap {
                Some((a, b)) if j as f64 >= b => a as i64 + (j - b as i64) % (b - a) as i64,
                _ => j,
            };
            if j < 0 || j as f64 >= part {
                return [0.0, 0.0];
            }
            let k = if s.reverse {
                to as i64 - 1 - j
            } else {
                from as i64 + j
            };
            usize::try_from(k)
                .ok()
                .and_then(|k| frames.get(k))
                .copied()
                .unwrap_or([0.0, 0.0])
        };
        let p = [at(i - 1), at(i), at(i + 1), at(i + 2)];
        let cubic = |c: usize| {
            let (a, b, cc, d) = (p[0][c], p[1][c], p[2][c], p[3][c]);
            b + 0.5
                * f
                * (cc - a + f * (2.0 * a - 5.0 * b + 4.0 * cc - d + f * (3.0 * (b - cc) + d - a)))
        };
        let (mut l, mut r) = (cubic(0), cubic(1));
        let tail = match lap {
            Some(_) => 1.0,
            None => (((limit - v.pos) / fade_len) as f32).clamp(0.0, 1.0),
        };
        v.pos += step;
        if let Some((a, b)) = lap {
            if v.pos >= b {
                v.pos = a + (v.pos - b) % (b - a);
            }
        }
        // Tone is a low pass for a sample: fully open at 1.
        if v.tone < 0.999 {
            let k = corner(200.0 * 100f32.powf(v.tone), self.sr);
            l = v.f1.low(l, k);
            r = v.f2.low(r, k);
        }
        (l * tail, r * tail)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_strip;

#[cfg(test)]
mod tests_loop;

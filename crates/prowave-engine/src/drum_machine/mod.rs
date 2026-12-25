//! The Drum Machine: 48 pads, each a synthesized drum or a Quick Sampler, played from the keys
//! 36 to 83 (the General MIDI percussion layout), as a track instrument. Logic Pro equivalent:
//! Drum Machine Designer.
//!
//! The synthesized drums are made from oscillators and noise, with no samples, in the manner of
//! the classic analogue machines (see [`synth`]); each has Tune, Decay, Tone, Attack and a filter.
//! A *Sample* pad is a [`Sampler`] of its own (modes, trim, loop, slices, filter, LFOs and
//! modulation matrix). Starting a pad cuts the sounding pads of its Choke group (a closed hi-hat
//! cutting an open one). 32 synthesized voices; the oldest is stolen.
//!
//! A pad has no strip here. As in Logic, each pad plays into a channel strip of the mixer (a
//! subtrack of the drum machine's track stack): [`DrumMachine::set_channels`] says which, and
//! [`DrumMachine::channel_frames`] gives what goes there. A pad with no strip is heard through
//! the drum machine's own track.
//!
//! Loading samples reads files and allocates, so a kit is built off the audio thread (the app
//! does it in the background); changing settings is allocation free and works while it plays.

mod pad;
mod synth;

pub use crate::sample_file::SampleData;
pub use pad::{
    default_kit, key_of, pad_of, PadKind, PadSettings, BANK, FIRST_KEY, MAX_CHOKE, PADS,
};

use crate::sampler::filter::{Coeffs, Stage};
use crate::sampler::{Sampler, SamplerSettings, PARAMS};
use synth::OnePole;

/// Synthesized drums that can sound at once.
pub const VOICES: usize = 32;
/// The channel of a pad that has no strip of its own.
pub const NO_CHANNEL: u16 = u16::MAX;
/// How long a synth pad's filter keeps running after its drum stopped, in seconds.
const FILTER_TAIL: f32 = 0.5;
/// How fast a choked pad fades.
const CHOKE_SECONDS: f32 = 0.012;
/// What a pad's sound leaves at: -3 dB, the head room of a centred drum.
const OUTPUT_GAIN: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// A sample pad's Quick Sampler and the key the pad plays it at (the key its sound is at its
/// own pitch, or the key of its first slice).
pub struct PadSampler {
    pub sampler: Box<Sampler>,
    pub key: u8,
}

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
    /// Rising from 0 over the attack.
    attack: f32,
    attack_step: f32,
    /// 1 normally; falling when the voice is being cut by a choke.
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
        attack: 1.0,
        attack_step: 1.0,
        fade: 1.0,
        fade_mul: 1.0,
    };
}

/// The drum machine: the pads and their voices.
pub struct DrumMachine {
    sr: f32,
    pads: [PadSettings; PADS],
    samplers: [Option<PadSampler>; PADS],
    /// The mixer strip each pad plays into.
    channels: [u16; PADS],
    voices: [Voice; VOICES],
    filters: [[Stage; 2]; PADS],
    coeffs: [Coeffs; PADS],
    /// Frames left before a synth pad's filter is no longer run.
    tails: [u32; PADS],
    /// The pads whose sampler may be sounding, one bit each.
    live: u64,
    /// The pads that made sound in the last frame.
    sounding: u64,
    /// Each pad's sound of the last frame.
    frame: [[f32; 2]; PADS],
    noise: u32,
}

impl DrumMachine {
    /// A machine at `sample_rate` Hz with `pads` and the Quick Samplers of its sample pads
    /// (made for the same rate). Allocation free; build the samplers off the audio thread.
    pub fn new(
        pads: [PadSettings; PADS],
        samplers: [Option<PadSampler>; PADS],
        sample_rate: f32,
    ) -> Self {
        let sr = if sample_rate.is_finite() {
            sample_rate.clamp(8_000.0, 384_000.0)
        } else {
            48_000.0
        };
        let mut machine = Self {
            sr,
            pads: pads.map(PadSettings::clamped),
            samplers,
            channels: [NO_CHANNEL; PADS],
            voices: [Voice::IDLE; VOICES],
            filters: [[Stage::default(); 2]; PADS],
            coeffs: [Coeffs::default(); PADS],
            tails: [0; PADS],
            live: 0,
            sounding: 0,
            frame: [[0.0; 2]; PADS],
            noise: 0x1234_5678,
        };
        for i in 0..PADS {
            machine.apply(i);
        }
        machine
    }

    /// Takes over what pad `i`'s settings mean for its filter and sampler.
    fn apply(&mut self, i: usize) {
        let s = self.pads[i];
        if s.filter.is_some() {
            self.coeffs[i] = Coeffs::new(s.cutoff_hz, s.resonance, self.sr);
        }
        if let Some(p) = self.samplers[i].as_mut() {
            p.sampler.set_transpose(s.tune);
        }
    }

    /// The mixer strip each pad plays into ([`NO_CHANNEL`]: none, the pad is heard on the drum
    /// machine's own track). Allocation free.
    pub fn set_channels(&mut self, channels: [u16; PADS]) {
        self.channels = channels;
    }

    /// The mixer strip of each pad.
    pub fn channels(&self) -> &[u16; PADS] {
        &self.channels
    }

    /// New settings for pad `index` (put into range); allocation free, so a pad can be tuned
    /// while the kit plays.
    pub fn set_pad(&mut self, index: usize, settings: PadSettings) {
        if let Some(p) = self.pads.get_mut(index) {
            *p = settings.clamped();
            self.apply(index);
        }
    }

    /// New dials and settings for the Quick Sampler of pad `index`. Allocation free.
    pub fn set_pad_sampler(
        &mut self,
        index: usize,
        params: [f32; PARAMS],
        settings: SamplerSettings,
    ) {
        if let Some(Some(p)) = self.samplers.get_mut(index) {
            p.sampler.set_params(params);
            p.sampler.set_settings(settings);
        }
    }

    /// The pads' settings.
    pub fn pads(&self) -> &[PadSettings; PADS] {
        &self.pads
    }

    /// How many drums are sounding (synthesized voices and Quick Sampler voices).
    pub fn active_voices(&self) -> usize {
        let samplers = self.samplers.iter().flatten();
        self.voices.iter().filter(|v| v.active).count()
            + samplers.map(|p| p.sampler.active_voices()).sum::<usize>()
    }

    /// Hits the pad `key` plays (36 to 83; any other key does nothing) at `velocity`.
    pub fn note_on(&mut self, key: u8, velocity: u8) {
        if let Some(pad) = pad_of(key) {
            let own = self.own_key(pad);
            self.pad_note_on(pad, own, velocity);
        }
    }

    /// The key coming up: a Quick Sampler that plays while the key is held lets go.
    pub fn note_off(&mut self, key: u8) {
        if let Some(pad) = pad_of(key) {
            let own = self.own_key(pad);
            self.pad_note_off(pad, own);
        }
    }

    /// The key that plays pad `pad` at its own pitch.
    fn own_key(&self, pad: usize) -> u8 {
        self.samplers[pad]
            .as_ref()
            .map_or_else(|| key_of(pad), |p| p.key)
    }

    /// Plays pad `pad`'s own instrument at `key`, as a note on the pad's subtrack does: a Quick
    /// Sampler takes the key (pitched, or a slice); a synthesized drum is tuned by the distance
    /// from the pad's key.
    pub fn pad_note_on(&mut self, pad: usize, key: u8, velocity: u8) {
        let Some(&s) = self.pads.get(pad) else {
            return;
        };
        let playable = match s.kind {
            PadKind::Empty => false,
            PadKind::Sample => self.samplers[pad].is_some(),
            _ => true,
        };
        if !playable {
            return;
        }
        self.choke(s.choke, pad);
        if let Some(p) = self.samplers[pad]
            .as_mut()
            .filter(|_| s.kind == PadKind::Sample)
        {
            p.sampler.note_on(key, velocity);
            self.live |= 1 << pad;
            return;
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
        let semitones = s.tune + (f32::from(key) - f32::from(key_of(pad)));
        self.voices[slot] = Voice {
            active: true,
            pad: pad as u8,
            kind: s.kind,
            choke: s.choke,
            vel,
            gain: vel.powf(1.3),
            tune_ratio: 2f32.powf(semitones.clamp(-48.0, 48.0) / 12.0),
            decay: s.decay,
            tone: s.tone,
            attack: if attack_frames >= 1.0 { 0.0 } else { 1.0 },
            attack_step: 1.0 / attack_frames.max(1.0),
            ..Voice::IDLE
        };
    }

    /// The key of a note on a pad's subtrack coming up.
    pub fn pad_note_off(&mut self, pad: usize, key: u8) {
        if let Some(Some(p)) = self.samplers.get_mut(pad) {
            p.sampler.note_off(key);
        }
    }

    /// The pads of choke group `group` are cut short (pad `by` started).
    fn choke(&mut self, group: u8, by: usize) {
        if group == 0 {
            return;
        }
        let cut = (-6.9078 / (CHOKE_SECONDS * self.sr)).exp();
        for v in self
            .voices
            .iter_mut()
            .filter(|v| v.active && v.choke == group)
        {
            v.fade_mul = cut;
        }
        for (i, p) in self.samplers.iter_mut().enumerate() {
            if let Some(p) = p.as_mut().filter(|_| self.pads[i].choke == group) {
                // A pad that chokes its own group cuts its ringing hit too.
                if self.live & (1 << i) != 0 || i == by {
                    p.sampler.choke(CHOKE_SECONDS);
                }
            }
        }
    }

    /// A MIDI controller (the pitch bend is 128) for every Quick Sampler of the kit.
    pub fn controller(&mut self, number: u8, value: u16) {
        for p in self.samplers.iter_mut().flatten() {
            p.sampler.controller(number, value);
        }
    }

    /// A MIDI controller for pad `pad`'s Quick Sampler alone.
    pub fn pad_controller(&mut self, pad: usize, number: u8, value: u16) {
        if let Some(Some(p)) = self.samplers.get_mut(pad) {
            p.sampler.controller(number, value);
        }
    }

    /// Cuts every sounding drum (a quick fade).
    pub fn all_notes_off(&mut self) {
        let cut = (-6.9078 / (0.02 * self.sr)).exp();
        for v in self.voices.iter_mut().filter(|v| v.active) {
            v.fade_mul = cut;
        }
        for p in self.samplers.iter_mut().flatten() {
            p.sampler.choke(0.02);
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

    /// One frame of the synthesized voices, summed into their pads.
    fn render_voices(&mut self) {
        let tail = (FILTER_TAIL * self.sr) as u32 + 1;
        for i in 0..VOICES {
            if !self.voices[i].active {
                continue;
            }
            let noise = self.white();
            let mut v = self.voices[i];
            let pad = usize::from(v.pad);
            let s = synth::next(&mut v, noise, self.sr);
            v.fade *= v.fade_mul;
            v.attack = (v.attack + v.attack_step).min(1.0);
            let x = s * v.fade * v.attack * v.gain;
            v.n = v.n.saturating_add(1);
            if v.fade < 1e-3 || !x.is_finite() {
                v.active = false;
            } else {
                self.frame[pad][0] += x;
                self.frame[pad][1] += x;
                self.tails[pad] = tail;
            }
            self.voices[i] = v;
        }
    }

    /// The synth pads' filters.
    fn filter_pads(&mut self) {
        for i in 0..PADS {
            if self.tails[i] == 0 {
                continue;
            }
            self.tails[i] -= 1;
            self.sounding |= 1 << i;
            if let Some(mode) = self.pads[i].filter {
                let [l, r] = self.frame[i];
                self.frame[i] = [
                    self.filters[i][0].process(l, &self.coeffs[i], mode),
                    self.filters[i][1].process(r, &self.coeffs[i], mode),
                ];
            }
        }
    }

    /// The Quick Samplers that sound.
    fn render_samplers(&mut self) {
        let mut left = self.live;
        while left != 0 {
            let i = left.trailing_zeros() as usize;
            left &= left - 1;
            let Some(p) = self.samplers[i].as_mut() else {
                self.live &= !(1 << i);
                continue;
            };
            let (l, r) = p.sampler.render();
            if l.is_finite() && r.is_finite() {
                self.frame[i][0] += l;
                self.frame[i][1] += r;
            }
            self.sounding |= 1 << i;
            if p.sampler.active_voices() == 0 {
                self.live &= !(1 << i);
            }
        }
    }

    /// One frame of the machine. Returns `(left, right)` of the pads that have no strip of
    /// their own; [`DrumMachine::channel_frames`] gives the others. Does not allocate.
    pub fn render(&mut self) -> (f32, f32) {
        self.frame = [[0.0; 2]; PADS];
        self.sounding = 0;
        self.render_voices();
        self.filter_pads();
        self.render_samplers();
        let (mut l, mut r) = (0.0f32, 0.0f32);
        for (i, frame) in self.frame.iter().enumerate() {
            if self.channels[i] == NO_CHANNEL {
                l += frame[0];
                r += frame[1];
            }
        }
        (
            (l * OUTPUT_GAIN).clamp(-4.0, 4.0),
            (r * OUTPUT_GAIN).clamp(-4.0, 4.0),
        )
    }

    /// What the pads with a strip made in the last frame: `(strip, left, right)`.
    pub fn channel_frames(&self) -> impl Iterator<Item = (u16, f32, f32)> + '_ {
        let mut left = self.sounding;
        std::iter::from_fn(move || {
            while left != 0 {
                let i = left.trailing_zeros() as usize;
                left &= left - 1;
                let channel = self.channels[i];
                if channel != NO_CHANNEL {
                    let [l, r] = self.frame[i];
                    let out = |x: f32| (x * OUTPUT_GAIN).clamp(-4.0, 4.0);
                    return Some((channel, out(l), out(r)));
                }
            }
            None
        })
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_quick;

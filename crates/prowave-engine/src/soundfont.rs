//! SoundFont (`.sf2`) instruments: General MIDI and other sample-based sounds played inside the
//! engine, the way Logic Pro's software instruments play their sounds. The synthesis is done by
//! `rustysynth`, a pure Rust SoundFont synthesizer, so the engine links no native library.
//!
//! Loading ([`SoundFontBank::load`], [`SfPlayer::new`]) reads and allocates, so it runs off the
//! audio thread and the finished player is handed over with a command. The audio thread only
//! calls [`SfPlayer::note_on`], [`SfPlayer::note_off`] and [`SfPlayer::render`], which do not
//! allocate.

use std::sync::Arc;

use crate::deepwater::Deepwater;
use crate::drum_machine::DrumMachine;
use crate::drumkit::{AcousticKit, MicSettings, PieceSettings};
use crate::epiano::EPiano;
use crate::plugin::HostPosition;
use crate::plugin_instrument::{BlockInstrument, InstrumentSlot};
use crate::sampler::Sampler;
use prowave_instruments::{Clock, Instrument};
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};

mod member;

/// The `number` of a live pitch bend in [`SfPlayer::control`] and `Command::LiveControl`.
pub const PITCH_BEND_CONTROL: u8 = 128;

/// The largest SoundFont accepted, in bytes. The General MIDI banks are about 150 MB.
pub const MAX_SOUNDFONT_BYTES: usize = 512 * 1024 * 1024;

/// The most notes one track's SoundFont sounds at once.
const MAX_POLYPHONY: usize = 64;

/// Rendering block size in frames: a note that starts mid-block sounds at the next block, so
/// this is the timing error of soundfont notes (16 frames is 0.33 ms at 48 kHz).
const BLOCK_FRAMES: usize = 16;

/// The bank number of the drum kits (General MIDI channel 10).
const DRUM_BANK: u16 = 128;
/// The synthesizer channel that plays drum kits.
const DRUM_CHANNEL: i32 = 9;

/// One preset (sound) of a SoundFont: its name and how to select it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresetInfo {
    pub name: String,
    /// Bank number; [`DRUM_BANK`] (128) for drum kits.
    pub bank: u16,
    /// Program number, 0-127.
    pub program: u8,
}

impl PresetInfo {
    /// Whether this preset is a drum kit (it plays on the drum channel).
    pub fn is_drums(&self) -> bool {
        self.bank == DRUM_BANK
    }
}

/// A parsed SoundFont and its presets. Clone-free and shared by every player that uses it.
pub struct SoundFontBank {
    font: Arc<SoundFont>,
    presets: Vec<PresetInfo>,
}

impl SoundFontBank {
    /// Parses a SoundFont from its bytes. Malformed files are an error, never a panic.
    pub fn load(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_SOUNDFONT_BYTES {
            return Err(format!(
                "the SoundFont is larger than {} MB",
                MAX_SOUNDFONT_BYTES >> 20
            ));
        }
        let mut reader = bytes;
        let font = SoundFont::new(&mut reader).map_err(|e| format!("not a SoundFont: {e:?}"))?;
        let presets = font
            .get_presets()
            .iter()
            .map(|p| PresetInfo {
                name: p.get_name().to_string(),
                bank: p.get_bank_number().clamp(0, i32::from(u16::MAX)) as u16,
                program: p.get_patch_number().clamp(0, 127) as u8,
            })
            .collect();
        Ok(Self {
            font: Arc::new(font),
            presets,
        })
    }

    /// Every preset of the SoundFont, in file order.
    pub fn presets(&self) -> &[PresetInfo] {
        &self.presets
    }
}

/// One track's SoundFont instrument: a synthesizer set to one preset. Make it with
/// [`SfPlayer::new`] off the audio thread.
pub struct SfPlayer {
    synth: Option<Synthesizer>,
    /// The Sampler, when this player is one (`SfPlayer::sampler`).
    sampler: Option<Box<Sampler>>,
    /// The Electric Piano, when this player is one (`SfPlayer::electric_piano`).
    piano: Option<Box<EPiano>>,
    /// The Drum Machine, when this player is one (`SfPlayer::drum_machine`).
    drums: Option<Box<DrumMachine>>,
    /// The acoustic drum kit, when this player is one (`SfPlayer::acoustic_kit`).
    kit: Option<Box<AcousticKit>>,
    /// Deepwater, when this player is one (`SfPlayer::deepwater`).
    deep: Option<Box<Deepwater>>,
    /// One of `prowave_instruments`, when this player is one (`SfPlayer::instrument`).
    other: Option<Box<dyn Instrument>>,
    /// An instrument plug-in, when this player is one (`SfPlayer::hosted`).
    hosted: Option<Box<InstrumentSlot>>,
    /// The sustain pedal is down because a region's controller put it down.
    song_pedal: bool,
    bends: member::Bends,
    channel: i32,
    sample_rate: i32,
}

impl SfPlayer {
    /// A player for `preset` at `sample_rate` (Hz). Allocates; call off the audio thread.
    pub fn new(
        bank: &SoundFontBank,
        preset: &PresetInfo,
        sample_rate: f32,
    ) -> Result<Self, String> {
        let rate = sample_rate.round().clamp(16_000.0, 192_000.0) as i32;
        let mut settings = SynthesizerSettings::new(rate);
        settings.block_size = BLOCK_FRAMES;
        settings.maximum_polyphony = MAX_POLYPHONY;
        let mut synth = Synthesizer::new(&bank.font, &settings).map_err(|e| format!("{e:?}"))?;
        let channel = if preset.is_drums() { DRUM_CHANNEL } else { 0 };
        if !preset.is_drums() && preset.bank != 0 {
            // Bank select (controller 0), then the program change.
            synth.process_midi_message(channel, 0xB0, 0, i32::from(preset.bank.min(127)));
        }
        synth.process_midi_message(channel, 0xC0, i32::from(preset.program), 0);
        if !preset.is_drums() {
            member::prepare(&mut synth, preset.bank, preset.program);
        }
        Ok(Self {
            synth: Some(synth),
            sampler: None,
            piano: None,
            drums: None,
            kit: None,
            deep: None,
            other: None,
            hosted: None,
            song_pedal: false,
            bends: Default::default(),
            channel,
            sample_rate: rate,
        })
    }

    /// A player that plays a [`DrumMachine`] (pads built off the audio thread, with their
    /// samples) in place of a SoundFont.
    pub fn drum_machine(drums: DrumMachine) -> Self {
        Self {
            synth: None,
            sampler: None,
            piano: None,
            drums: Some(Box::new(drums)),
            kit: None,
            deep: None,
            other: None,
            hosted: None,
            song_pedal: false,
            bends: Default::default(),
            channel: 0,
            sample_rate: 0,
        }
    }

    /// New settings for one pad of the Drum Machine while it plays (nothing for any other
    /// player). Allocation free.
    pub fn set_drum_pad(&mut self, pad: usize, settings: crate::drum_machine::PadSettings) {
        if let Some(d) = self.drums.as_mut() {
            d.set_pad(pad, settings);
        }
    }

    /// A player that plays an [`AcousticKit`] (synthesized off the audio thread) in place of a
    /// SoundFont.
    pub fn acoustic_kit(kit: AcousticKit) -> Self {
        Self {
            synth: None,
            sampler: None,
            piano: None,
            drums: None,
            kit: Some(Box::new(kit)),
            deep: None,
            other: None,
            hosted: None,
            song_pedal: false,
            bends: Default::default(),
            channel: 0,
            sample_rate: 0,
        }
    }

    /// New settings for one piece of the acoustic kit (nothing for any other player).
    /// Allocation free.
    pub fn set_kit_piece(&mut self, piece: usize, settings: PieceSettings) {
        if let Some(k) = self.kit.as_mut() {
            k.set_piece(piece, settings);
        }
    }

    /// New microphone settings for the acoustic kit. Allocation free.
    pub fn set_kit_mics(&mut self, mics: MicSettings) {
        if let Some(k) = self.kit.as_mut() {
            k.set_mics(mics);
        }
    }

    /// New settings for one insert effect of a pad of the Drum Machine (nothing for any other
    /// player). Allocation free.
    pub fn set_pad_fx(
        &mut self,
        pad: usize,
        slot: usize,
        params: [f32; crate::fx::MAX_FX_PARAMS],
        bypass: bool,
    ) {
        if let Some(d) = self.drums.as_mut() {
            d.set_pad_fx(pad, slot, params, bypass);
        }
    }

    /// The delay the instrument puts on its notes, in samples: a Drum Machine whose pads have
    /// look-ahead inserts. 0 for every other player.
    pub fn latency_samples(&self) -> usize {
        self.drums.as_ref().map_or(0, |d| d.latency_samples())
    }

    /// What a Drum Machine's pads, or a hosted instrument's further outputs, sent to the
    /// buses in the last frame: `(bus, left, right)`.
    pub fn pad_sends(&self) -> impl Iterator<Item = (u16, f32, f32)> + '_ {
        let further = self.hosted.iter().flat_map(|h| h.extra_frames());
        self.drums.iter().flat_map(|d| d.sends()).chain(further)
    }

    /// A player that plays a [`Sampler`] (zones built off the audio thread from SFZ, EXS or an
    /// audio file) in place of a SoundFont.
    pub fn sampler(sampler: Sampler) -> Self {
        Self {
            synth: None,
            sampler: Some(Box::new(sampler)),
            piano: None,
            drums: None,
            kit: None,
            deep: None,
            other: None,
            hosted: None,
            song_pedal: false,
            bends: Default::default(),
            channel: 0,
            sample_rate: 0,
        }
    }

    /// Moves the Sampler's dials while it plays (nothing for a SoundFont player). Allocation
    /// free.
    pub fn set_sampler_params(&mut self, params: [f32; crate::sampler::PARAMS]) {
        if let Some(s) = self.sampler.as_mut() {
            s.set_params(params);
        }
    }

    /// Changes the Sampler's filter, envelope, LFOs and matrix while it plays (nothing for any
    /// other player). Allocation free.
    pub fn set_sampler_settings(&mut self, settings: crate::sampler::SamplerSettings) {
        if let Some(s) = self.sampler.as_mut() {
            s.set_settings(settings);
        }
    }

    /// A player that plays the physically modelled Electric Piano (`crate::epiano`) with the
    /// dials at `params`. Allocates; call off the audio thread.
    pub fn electric_piano(params: [f32; crate::epiano::PARAMS], sample_rate: f32) -> Self {
        let rate = sample_rate.round().clamp(16_000.0, 192_000.0) as i32;
        Self {
            synth: None,
            sampler: None,
            piano: Some(Box::new(EPiano::new(rate as f32, params))),
            drums: None,
            kit: None,
            deep: None,
            other: None,
            hosted: None,
            song_pedal: false,
            bends: Default::default(),
            channel: 0,
            sample_rate: rate,
        }
    }

    /// Moves the Electric Piano's dials while it plays (nothing for a SoundFont player).
    /// Allocation free.
    pub fn set_piano_params(&mut self, params: [f32; crate::epiano::PARAMS]) {
        if let Some(p) = self.piano.as_mut() {
            p.set_params(params);
        }
    }

    /// A player that plays one of `prowave_instruments` (built off the audio thread).
    pub fn instrument(instrument: Box<dyn Instrument>) -> Self {
        Self {
            synth: None,
            sampler: None,
            piano: None,
            drums: None,
            kit: None,
            deep: None,
            other: Some(instrument),
            hosted: None,
            song_pedal: false,
            bends: Default::default(),
            channel: 0,
            sample_rate: 0,
        }
    }

    /// A player that plays a hosted instrument plug-in; `None` for one that could not be
    /// loaded, which keeps the track silent.
    pub fn hosted(plugin: Option<Box<dyn BlockInstrument>>) -> Self {
        let mut player = Self::silent();
        player.hosted = Some(Box::new(InstrumentSlot::new(plugin)));
        player
    }

    /// A player with nothing to play yet.
    fn silent() -> Self {
        Self {
            synth: None,
            sampler: None,
            piano: None,
            drums: None,
            kit: None,
            deep: None,
            other: None,
            hosted: None,
            song_pedal: false,
            bends: Default::default(),
            channel: 0,
            sample_rate: 0,
        }
    }

    /// Automation of the hosted instrument's parameter `index` (other instruments have their
    /// own automation, if any).
    pub(crate) fn set_hosted_param(&mut self, index: usize, norm: f32) {
        if let Some(hosted) = self.hosted.as_mut() {
            hosted.set_param(index, norm);
        }
    }

    /// Tells a hosted plug-in where the song is (see `InstrumentSlot::set_clock`).
    pub(crate) fn set_host_clock(&mut self, clock: &HostPosition, rate: f32) {
        if let Some(h) = self.hosted.as_mut() {
            h.set_clock(clock, rate);
        }
    }

    /// Offline rendering on or off for a hosted plug-in.
    pub(crate) fn set_offline(&mut self, offline: bool) {
        if let Some(h) = self.hosted.as_mut() {
            h.set_offline(offline);
        }
    }

    /// Sets setting `index` of the instrument while it plays (nothing for any other player).
    /// Allocation free.
    pub fn set_instrument_param(&mut self, index: usize, value: f32) {
        if let Some(i) = self.other.as_mut() {
            i.set_param(index, value);
        }
    }

    /// Tells the instrument where the song is, before each frame.
    pub(crate) fn clock(&mut self, clock: &Clock) {
        if let Some(i) = self.other.as_mut() {
            i.clock(clock);
        }
    }

    /// A controller from a region: the same as a live one.
    pub(crate) fn song_control(&mut self, number: u8, value: u16) {
        if number == 64 {
            self.song_pedal = value >= 64;
        }
        self.control(number, value);
    }

    /// Lets up a sustain pedal a region put down (the playhead jumped or stopped).
    pub(crate) fn release_song_pedal(&mut self) {
        if std::mem::take(&mut self.song_pedal) {
            self.control(64, 0);
        }
    }

    /// A player that plays [`Deepwater`], the sub bass (built off the audio thread).
    pub fn deepwater(deep: Deepwater) -> Self {
        Self {
            synth: None,
            sampler: None,
            piano: None,
            drums: None,
            kit: None,
            deep: Some(Box::new(deep)),
            other: None,
            hosted: None,
            song_pedal: false,
            bends: Default::default(),
            channel: 0,
            sample_rate: 0,
        }
    }

    /// Sets parameter `index` of Deepwater while it plays (nothing for any other player).
    /// Allocation free.
    pub fn set_deepwater_param(&mut self, index: usize, value: f32) {
        if let Some(d) = self.deep.as_mut() {
            d.set_parameter(index, value);
        }
    }

    /// The sample rate the player renders at (Hz).
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate as f32
    }

    /// Starts `pitch` (MIDI note number) at velocity `vel` (1-127; 0 is treated as 1).
    pub fn note_on(&mut self, pitch: u8, vel: u8) {
        let velocity = i32::from(vel.clamp(1, 127));
        if let Some(s) = self.sampler.as_mut() {
            s.note_on(pitch, vel);
        }
        if let Some(p) = self.piano.as_mut() {
            p.note_on(pitch, vel);
        }
        if let Some(k) = self.kit.as_mut() {
            k.note_on(pitch, vel);
        }
        if let Some(d) = self.drums.as_mut() {
            d.note_on(pitch, vel);
        }
        if let Some(d) = self.deep.as_mut() {
            d.note_on(pitch, vel);
        }
        if let Some(s) = self.synth.as_mut() {
            s.note_on(self.channel, i32::from(pitch.min(127)), velocity);
        }
        if let Some(i) = self.other.as_mut() {
            i.note_on(pitch.min(127), vel.clamp(1, 127));
        }
        if let Some(h) = self.hosted.as_mut() {
            h.note_on(pitch, vel);
        }
    }

    /// Releases the sounding `pitch`; it fades out with its release time.
    pub fn note_off(&mut self, pitch: u8) {
        if let Some(s) = self.sampler.as_mut() {
            s.note_off(pitch);
        }
        if let Some(p) = self.piano.as_mut() {
            p.note_off(pitch);
        }
        if let Some(d) = self.drums.as_mut() {
            d.note_off(pitch);
        }
        if let Some(d) = self.deep.as_mut() {
            d.note_off(pitch);
        }
        if let Some(s) = self.synth.as_mut() {
            s.note_off(self.channel, i32::from(pitch.min(127)));
        }
        if let Some(i) = self.other.as_mut() {
            i.note_off(pitch.min(127));
        }
        if let Some(h) = self.hosted.as_mut() {
            h.note_off(pitch);
        }
    }

    /// A live controller change: `number` 0-127 is a MIDI controller with a 7-bit `value`
    /// (1 is the modulation wheel, 64 the sustain pedal), [`PITCH_BEND_CONTROL`] is the pitch
    /// bend with a 14-bit `value` (8192 is the centre). Allocation free.
    pub fn control(&mut self, number: u8, value: u16) {
        if let Some(s) = self.sampler.as_mut() {
            s.controller(number, value);
        }
        if let Some(i) = self.other.as_mut() {
            i.control(number, value);
        }
        if let Some(h) = self.hosted.as_mut() {
            h.control(number, value);
        }
        // The Sampler takes the wheel, the pedal and the bend; Deepwater the bend; the Electric
        // Piano and Drum Machine ignore controllers, and only a SoundFont player takes the rest.
        if number == PITCH_BEND_CONTROL {
            if let Some(d) = self.deep.as_mut() {
                d.bend(value);
            }
        }
        self.control_members(number, value);
        let Some(synth) = self.synth.as_mut() else {
            return;
        };
        if number == PITCH_BEND_CONTROL {
            let v = i32::from(value.min(16383));
            synth.process_midi_message(self.channel, 0xE0, v & 0x7f, v >> 7);
        } else if number < 128 {
            synth.process_midi_message(
                self.channel,
                0xB0,
                i32::from(number),
                i32::from(value.min(127)),
            );
        }
    }

    /// Releases every sounding note at once.
    pub fn all_notes_off(&mut self) {
        if let Some(h) = self.hosted.as_mut() {
            h.all_notes_off();
        }
        if let Some(s) = self.sampler.as_mut() {
            s.all_notes_off();
        }
        if let Some(p) = self.piano.as_mut() {
            p.all_notes_off();
        }
        if let Some(d) = self.drums.as_mut() {
            d.all_notes_off();
        }
        if let Some(k) = self.kit.as_mut() {
            k.all_notes_off();
        }
        if let Some(d) = self.deep.as_mut() {
            d.all_notes_off();
        }
        if let Some(s) = self.synth.as_mut() {
            s.note_off_all(false);
        }
        if let Some(i) = self.other.as_mut() {
            i.all_notes_off();
        }
    }

    /// One frame of the instrument's output, `(left, right)`. Does not allocate.
    pub fn render(&mut self) -> (f32, f32) {
        if let Some(h) = self.hosted.as_mut() {
            return h.render();
        }
        if let Some(i) = self.other.as_mut() {
            return i.render();
        }
        if let Some(s) = self.sampler.as_mut() {
            return s.render();
        }
        if let Some(p) = self.piano.as_mut() {
            return p.render();
        }
        if let Some(d) = self.drums.as_mut() {
            return d.render();
        }
        if let Some(k) = self.kit.as_mut() {
            return k.render();
        }
        if let Some(d) = self.deep.as_mut() {
            return d.render();
        }
        let mut left = [0f32; 1];
        let mut right = [0f32; 1];
        if let Some(s) = self.synth.as_mut() {
            s.render(&mut left, &mut right);
        }
        (left[0], right[0])
    }
}

#[cfg(test)]
pub(crate) mod test_font {
    //! A tiny valid SoundFont built in code, so the tests need no sample file: one sine sample
    //! (440 Hz, one second at 22050 Hz) as one instrument, used by two presets: bank 0 program
    //! 0 ("Test Sine") and bank 128 program 0 ("Test Drums").

    fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut v = id.to_vec();
        v.extend_from_slice(&(data.len() as u32).to_le_bytes());
        v.extend_from_slice(data);
        if data.len() % 2 == 1 {
            v.push(0);
        }
        v
    }

    fn list(kind: &[u8; 4], parts: &[Vec<u8>]) -> Vec<u8> {
        let mut body = kind.to_vec();
        for p in parts {
            body.extend_from_slice(p);
        }
        chunk(b"LIST", &body)
    }

    fn name20(s: &str) -> [u8; 20] {
        let mut out = [0u8; 20];
        out[..s.len()].copy_from_slice(s.as_bytes());
        out
    }

    /// A generator record: operator and amount.
    fn gen(op: u16, amount: u16) -> Vec<u8> {
        let mut v = op.to_le_bytes().to_vec();
        v.extend_from_slice(&amount.to_le_bytes());
        v
    }

    /// A bag record: index of its first generator and of its first modulator.
    fn bag(gen_index: u16) -> Vec<u8> {
        let mut v = gen_index.to_le_bytes().to_vec();
        v.extend_from_slice(&0u16.to_le_bytes());
        v
    }

    /// The bytes of a valid SoundFont with one sine sample.
    pub fn sine_font() -> Vec<u8> {
        const RATE: u32 = 22_050;
        const LEN: usize = 22_050;
        let smpl: Vec<u8> = (0..LEN)
            .flat_map(|i| {
                let t = i as f32 / RATE as f32;
                ((f32::sin(std::f32::consts::TAU * 440.0 * t) * 12_000.0) as i16).to_le_bytes()
            })
            .collect();

        let info = list(
            b"INFO",
            &[
                chunk(b"ifil", &[2, 0, 1, 0]),
                chunk(b"INAM", b"Test Sine\0"),
            ],
        );
        let sdta = list(b"sdta", &[chunk(b"smpl", &smpl)]);

        // Sample header: name, start, end (inclusive), loop start, loop end, rate, root key,
        // pitch correction, link, type (1 = mono). The sample is not looped.
        let sample = |name: &str, end_sample: u32| {
            let mut v = name20(name).to_vec();
            v.extend_from_slice(&0u32.to_le_bytes());
            v.extend_from_slice(&end_sample.to_le_bytes());
            v.extend_from_slice(&0u32.to_le_bytes());
            v.extend_from_slice(&end_sample.to_le_bytes());
            v.extend_from_slice(&RATE.to_le_bytes());
            v.push(69); // root key A4
            v.push(0); // pitch correction
            v.extend_from_slice(&0u16.to_le_bytes()); // link
            v.extend_from_slice(&1u16.to_le_bytes()); // type: mono
            v
        };
        let mut shdr = sample("sine", LEN as u32 - 1);
        shdr.extend(sample("EOS", 0));

        // Instrument zone: sample 0. Generator 53 is the sample id.
        let igen = [gen(53, 0), gen(0, 0)].concat();
        // Bags: one zone, then the terminal bag (both reference generators 0 and 1).
        let ibag = [bag(0), bag(1)].concat();
        // Instruments: the one instrument, then the terminal record (its bag index is the
        // number of zone bags).
        let mut inst = name20("Test Sine").to_vec();
        inst.extend_from_slice(&0u16.to_le_bytes());
        inst.extend(name20("EOI"));
        inst.extend_from_slice(&1u16.to_le_bytes());

        // Preset zones: each preset uses instrument 0 (generator 41), then the terminal zone.
        let pgen = [gen(41, 0), gen(41, 0), gen(0, 0)].concat();
        let pbag = [bag(0), bag(1), bag(2)].concat();
        let mut phdr = Vec::new();
        for (name, bank, zone) in [("Test Sine", 0u16, 0u16), ("Test Drums", 128u16, 1u16)] {
            phdr.extend_from_slice(&name20(name));
            phdr.extend_from_slice(&0u16.to_le_bytes()); // program number
            phdr.extend_from_slice(&bank.to_le_bytes());
            phdr.extend_from_slice(&zone.to_le_bytes()); // first zone
            phdr.extend_from_slice(&[0u8; 12]); // library, genre, morphology
        }
        // Terminal record: its zone index is the zone count.
        phdr.extend(name20("EOP"));
        phdr.extend_from_slice(&[0u8; 4]); // preset, bank
        phdr.extend_from_slice(&2u16.to_le_bytes()); // zone count
        phdr.extend_from_slice(&[0u8; 12]);

        let pdta = list(
            b"pdta",
            &[
                chunk(b"phdr", &phdr),
                chunk(b"pbag", &pbag),
                chunk(b"pmod", &[0u8; 10]),
                chunk(b"pgen", &pgen),
                chunk(b"inst", &inst),
                chunk(b"ibag", &ibag),
                chunk(b"imod", &[0u8; 10]),
                chunk(b"igen", &igen),
                chunk(b"shdr", &shdr),
            ],
        );

        let mut body = b"sfbk".to_vec();
        body.extend(info);
        body.extend(sdta);
        body.extend(pdta);
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::test_font::sine_font;
    use super::*;

    fn sine_bank() -> SoundFontBank {
        SoundFontBank::load(&sine_font()).unwrap_or_else(|e| panic!("{e}"))
    }

    fn preset(bank: &SoundFontBank, name: &str) -> PresetInfo {
        let Some(p) = bank.presets().iter().find(|p| p.name == name).cloned() else {
            panic!("preset {name}");
        };
        p
    }

    fn energy(player: &mut SfPlayer, frames: usize) -> f64 {
        (0..frames)
            .map(|_| {
                let (l, r) = player.render();
                f64::from(l * l + r * r)
            })
            .sum()
    }

    #[test]
    fn the_presets_of_a_soundfont_are_listed_with_their_banks() {
        let bank = sine_bank();
        let names: Vec<(&str, u16, u8)> = bank
            .presets()
            .iter()
            .map(|p| (p.name.as_str(), p.bank, p.program))
            .collect();
        assert_eq!(names, [("Test Sine", 0, 0), ("Test Drums", 128, 0)]);
        assert!(preset(&bank, "Test Drums").is_drums());
        assert!(!preset(&bank, "Test Sine").is_drums());
    }

    #[test]
    fn a_note_sounds_then_fades_after_note_off() {
        let bank = sine_bank();
        let mut player = SfPlayer::new(&bank, &preset(&bank, "Test Sine"), 48_000.0)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(energy(&mut player, 512), 0.0, "silent before a note");
        player.note_on(69, 100);
        let loud = energy(&mut player, 4_800);
        assert!(loud > 1.0, "the note sounds: {loud}");
        player.note_off(69);
        // The release fades the note out well within a few seconds.
        let _ = energy(&mut player, 48_000 * 3);
        let tail = energy(&mut player, 4_800);
        assert!(tail < loud * 1e-4, "the note releases: {tail} vs {loud}");
    }

    #[test]
    fn velocity_and_pitch_change_the_sound() {
        let bank = sine_bank();
        let mut soft = SfPlayer::new(&bank, &preset(&bank, "Test Sine"), 48_000.0)
            .unwrap_or_else(|e| panic!("{e}"));
        let mut hard = SfPlayer::new(&bank, &preset(&bank, "Test Sine"), 48_000.0)
            .unwrap_or_else(|e| panic!("{e}"));
        soft.note_on(69, 20);
        hard.note_on(69, 127);
        assert!(energy(&mut hard, 4_800) > energy(&mut soft, 4_800) * 4.0);
    }

    #[test]
    fn drum_kits_play_on_the_drum_channel() {
        let bank = sine_bank();
        let mut drums = SfPlayer::new(&bank, &preset(&bank, "Test Drums"), 48_000.0)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(drums.channel, DRUM_CHANNEL);
        drums.note_on(36, 100);
        assert!(energy(&mut drums, 4_800) > 1.0);
    }

    #[test]
    fn broken_files_are_errors_not_panics() {
        assert!(SoundFontBank::load(b"").is_err());
        assert!(SoundFontBank::load(b"RIFF\0\0\0\0WAVE").is_err());
        assert!(SoundFontBank::load(&[0u8; 64]).is_err());
        let mut cut = sine_font();
        cut.truncate(cut.len() / 2);
        assert!(SoundFontBank::load(&cut).is_err());
        let too_big = vec![0u8; MAX_SOUNDFONT_BYTES + 1];
        assert!(SoundFontBank::load(&too_big).is_err());
    }

    #[test]
    fn playing_and_rendering_do_not_allocate() {
        let bank = sine_bank();
        let mut player = SfPlayer::new(&bank, &preset(&bank, "Test Sine"), 48_000.0)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_no_alloc::assert_no_alloc(|| {
            player.note_on(60, 90);
            for _ in 0..2_048 {
                let _ = player.render();
            }
            player.note_off(60);
            for _ in 0..2_048 {
                let _ = player.render();
            }
        });
    }

    /// The General MIDI SoundFont named by `PROWAVE_TEST_SF2`, if set (it is not in the repo).
    #[test]
    fn a_general_midi_soundfont_loads_and_plays_if_one_is_provided() {
        let Ok(path) = std::env::var("PROWAVE_TEST_SF2") else {
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            panic!("cannot read {path}");
        };
        let bank = SoundFontBank::load(&bytes).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            bank.presets().len() >= 128,
            "{} presets",
            bank.presets().len()
        );
        let piano = preset(&bank, &bank.presets()[0].name.clone());
        let mut player = SfPlayer::new(&bank, &piano, 48_000.0).unwrap_or_else(|e| panic!("{e}"));
        player.note_on(60, 100);
        assert!(energy(&mut player, 9_600) > 1.0, "the piano sounds");
    }
}

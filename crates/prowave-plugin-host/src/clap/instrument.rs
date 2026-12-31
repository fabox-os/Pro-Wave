//! CLAP software instruments: first note input, no audio inputs, bounded mono/stereo output buses folded to stereo.
//! Original ABI implementation from the public CLAP events.h and note-ports.h specification.
use super::*;
use crate::{
    InstrumentBlockError, InstrumentControlEvent, InstrumentControlKind, InstrumentNoteEvent,
    InstrumentNoteKind, SongPosition, MAX_INSTRUMENT_CONTROLS, MAX_INSTRUMENT_EVENTS,
};
#[repr(C)]
#[derive(Clone, Copy)]
struct NoteEvent {
    header: EventHeader,
    note_id: i32,
    port: i16,
    channel: i16,
    key: i16,
    velocity: f64,
}
// Native CLAP note expressions target the same (port, channel, key, note ID) tuple
// as note events; a negative key and note ID match all currently sounding channel voices.
#[repr(C)]
#[derive(Clone, Copy)]
struct NoteExpressionEvent {
    header: EventHeader,
    expression: i32,
    note_id: i32,
    port: i16,
    channel: i16,
    key: i16,
    value: f64,
}
const PRESSURE: NoteExpressionEvent = NoteExpressionEvent {
    header: EventHeader {
        size: std::mem::size_of::<NoteExpressionEvent>() as u32,
        time: 0,
        space: 0,
        kind: 4, // CLAP_EVENT_NOTE_EXPRESSION
        flags: 0,
    },
    expression: 6, // CLAP_NOTE_EXPRESSION_PRESSURE
    note_id: -1,
    port: 0,
    channel: 0,
    key: -1,
    value: 0.,
};
#[repr(C)]
#[derive(Clone, Copy)]
struct MidiEvent {
    header: EventHeader,
    port: u16,
    data: [u8; 3],
}
const NOTE: NoteEvent = NoteEvent {
    header: EventHeader {
        size: std::mem::size_of::<NoteEvent>() as u32,
        time: 0,
        space: 0,
        kind: 0,
        flags: 0,
    },
    note_id: -1,
    port: 0,
    channel: 0,
    key: 0,
    velocity: 0.,
};
const MIDI: MidiEvent = MidiEvent {
    header: EventHeader {
        size: std::mem::size_of::<MidiEvent>() as u32,
        time: 0,
        space: 0,
        kind: 10,
        flags: 0,
    },
    port: 0,
    data: [0; 3],
};
/// Local instrument processor used inside the isolated instrument host, or by tests. A native
/// CLAP note dialect keeps note IDs; MIDI-only ports receive note-on/off and controller bytes.
pub struct ExperimentalClapInstrument {
    backend: ClapBackend,
    block: usize,
    dialects: u32,
}
// SAFETY: exclusive ownership is transferred to one processing thread; creation, configuration,
// state and destruction happen outside concurrent processing, as with the existing local effect.
unsafe impl Send for ExperimentalClapInstrument {}
impl ExperimentalClapInstrument {
    pub fn scan(path: &Path) -> Result<Vec<PluginInfo>, Error> {
        scan_kind(path, true)
    }
    pub fn load(info: &PluginInfo, rate: f64, block: usize) -> Result<Self, Error> {
        if info.format != Format::Clap
            || !rate.is_finite()
            || !(8000.0..=384000.).contains(&rate)
            || !(1..=8192).contains(&block)
        {
            return Err(Error::Refused("invalid CLAP instrument configuration"));
        }
        let (backend, dialects) = load_kind(&info.path, &info.id, rate, block, true)?;
        Ok(Self {
            backend,
            block,
            dialects,
        })
    }
    pub fn parameters(&self) -> Vec<ParamInfo> {
        self.backend.params()
    }
    pub fn parameter(&self, index: usize) -> f32 {
        self.backend.main_param(index)
    }
    pub fn latency_samples(&self) -> usize {
        self.backend.main_latency()
    }
    pub fn save_state(&self) -> Option<Vec<u8>> {
        self.backend.main_save()
    }
    pub fn load_state(&mut self, state: &[u8]) -> bool {
        state.len() <= MAX_STATE && self.backend.main_load(state)
    }
    pub fn configure(&mut self, changes: &[(u32, f32)]) -> bool {
        let (mut l, mut r) = ([0.], [0.]);
        self.process_with_controls(&mut l, &mut r, &[], &[], changes, &SongPosition::default())
            .is_ok()
    }
    pub fn process(
        &mut self,
        l: &mut [f32],
        r: &mut [f32],
        notes: &[InstrumentNoteEvent],
        pos: &SongPosition,
    ) -> Result<(), InstrumentBlockError> {
        self.process_with_controls(l, r, notes, &[], &[], pos)
    }
    pub fn process_with_parameters(
        &mut self,
        l: &mut [f32],
        r: &mut [f32],
        notes: &[InstrumentNoteEvent],
        changes: &[(u32, f32)],
        pos: &SongPosition,
    ) -> Result<(), InstrumentBlockError> {
        self.process_with_controls(l, r, notes, &[], changes, pos)
    }
    pub fn process_with_controls(
        &mut self,
        l: &mut [f32],
        r: &mut [f32],
        notes: &[InstrumentNoteEvent],
        controls: &[InstrumentControlEvent],
        changes: &[(u32, f32)],
        pos: &SongPosition,
    ) -> Result<(), InstrumentBlockError> {
        l.fill(0.);
        r.fill(0.);
        if l.is_empty()
            || l.len() != r.len()
            || l.len() > self.block
            || changes.len() > MAX_CHANGES
            || changes.iter().any(|(i, v)| {
                *i as usize >= self.backend.params.len()
                    || !v.is_finite()
                    || !(0.0..=1.0).contains(v)
            })
        {
            return Err(InstrumentBlockError::InvalidBlock);
        }
        if notes.len() > MAX_INSTRUMENT_EVENTS {
            return Err(InstrumentBlockError::TooManyEvents);
        }
        if notes.iter().any(|n| {
            n.sample_offset >= l.len() as u32
                || n.channel >= 16
                || n.pitch > 127
                || n.note_id < -1
                || !n.velocity.is_finite()
                || !(0.0..=1.0).contains(&n.velocity)
        }) {
            return Err(InstrumentBlockError::InvalidNote);
        }
        if notes
            .windows(2)
            .any(|w| w[0].sample_offset > w[1].sample_offset)
        {
            return Err(InstrumentBlockError::UnsortedEvents);
        }
        if controls.len() > MAX_INSTRUMENT_CONTROLS
            || controls.iter().any(|c| {
                c.channel >= 16
                    || c.sample_offset >= l.len() as u32
                    || !c.value.is_finite()
                    || !(0.0..=1.0).contains(&c.value)
                    || matches!(c.kind,InstrumentControlKind::Cc(n) if n>127)
            })
            || controls
                .windows(2)
                .any(|w| w[0].sample_offset > w[1].sample_offset)
        {
            return Err(InstrumentBlockError::InvalidControl);
        }
        let mut ntab = [NOTE; MAX_INSTRUMENT_EVENTS];
        let mut mnotes = [MIDI; MAX_INSTRUMENT_EVENTS];
        let mut mcontrols = [MIDI; MAX_INSTRUMENT_CONTROLS];
        let mut pressures = [PRESSURE; MAX_INSTRUMENT_CONTROLS];
        let native = self.dialects & 1 != 0;
        let midi = self.dialects & 2 != 0;
        for (i, n) in notes.iter().enumerate() {
            if native {
                let mut e = NOTE;
                e.header.time = n.sample_offset;
                e.header.kind = if n.kind == InstrumentNoteKind::On {
                    0
                } else {
                    1
                };
                e.header.flags = u32::from(n.live);
                e.note_id = n.note_id;
                e.channel = i16::from(n.channel);
                e.key = i16::from(n.pitch);
                e.velocity = f64::from(n.velocity);
                ntab[i] = e;
            } else {
                let mut e = MIDI;
                e.header.time = n.sample_offset;
                e.header.flags = u32::from(n.live);
                e.data = [
                    (if n.kind == InstrumentNoteKind::On {
                        0x90
                    } else {
                        0x80
                    }) | n.channel,
                    n.pitch,
                    if n.kind == InstrumentNoteKind::On {
                        (n.velocity * 127.).round().clamp(1., 127.) as u8
                    } else {
                        (n.velocity * 127.).round() as u8
                    },
                ];
                mnotes[i] = e;
            }
        }
        // A CLAP-only port can express channel pressure natively as a wildcard note
        // expression. There is no equivalent general CC or unscaled pitch bend; the
        // tuning expression is measured in semitones, not normalized MIDI bend.
        for (i, c) in controls.iter().enumerate() {
            if !midi {
                let mut e = PRESSURE;
                e.header.time = c.sample_offset;
                e.channel = i16::from(c.channel);
                e.value = f64::from(c.value);
                pressures[i] = e;
                continue;
            }
            let mut e = MIDI;
            e.header.time = c.sample_offset;
            e.data = match c.kind {
                InstrumentControlKind::Cc(n) => {
                    [0xb0 | c.channel, n, (c.value * 127.).round() as u8]
                }
                InstrumentControlKind::ChannelPressure => {
                    [0xd0 | c.channel, (c.value * 127.).round() as u8, 0]
                }
                InstrumentControlKind::PitchBend => {
                    let v = (c.value * 16383.).round() as u16;
                    [0xe0 | c.channel, (v & 127) as u8, (v >> 7) as u8]
                }
            };
            mcontrols[i] = e;
        }
        let mut pointers = [std::ptr::null(); MAX_INSTRUMENT_EVENTS + MAX_INSTRUMENT_CONTROLS];
        let (mut n, mut c, mut at) = (0, 0, 0);
        while n < notes.len() || c < controls.len() {
            // Native expressions at a note-on offset must reach the newly started
            // voice. Raw MIDI controls retain the prior control-before-note ordering.
            if c < controls.len()
                && (n == notes.len()
                    || controls[c].sample_offset < notes[n].sample_offset
                    || midi && controls[c].sample_offset == notes[n].sample_offset)
            {
                if midi {
                    pointers[at] = &mcontrols[c].header;
                } else if controls[c].kind == InstrumentControlKind::ChannelPressure {
                    pointers[at] = &pressures[c].header;
                } else {
                    c += 1;
                    continue;
                }
                c += 1;
            } else {
                pointers[at] = if native {
                    &ntab[n].header
                } else {
                    &mnotes[n].header
                };
                n += 1;
            }
            at += 1;
        }
        if !self
            .backend
            .render_block(l, r, changes, &pos.sanitized(), &pointers[..at], true)
        {
            return Err(InstrumentBlockError::PluginRefused);
        }
        for x in l.iter_mut().chain(r) {
            if !x.is_finite() {
                *x = 0.;
            }
        }
        Ok(())
    }
}

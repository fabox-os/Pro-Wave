//! Independent VST3 IEventList input ABI for the experimental instrument backend.
//! Interface layout and IID based on Steinberg's public specification:
//! https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/vst/ivstevents.h
//! Only the 64-bit ABI is supported by this experimental API; no SDK code is linked.
use super::{host_count, host_query, iid, Object, TResult, Tuid, Unknown, FALSE, OK};

const IID_EVENTS: Tuid = iid(0x3A2C_4214, 0x3463_49FE, 0xB2C4_F397, 0xB969_5A44);
/// Maximum note events in one processing block; callers must split oversized blocks/events.
pub const MAX_INSTRUMENT_EVENTS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstrumentNoteKind {
    On,
    Off,
}

/// One sample-accurate MIDI-style note in a single block. `note_id` must be nonnegative or -1
/// if absent. For overlapping identical pitches, provide unique IDs and matching note-offs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InstrumentNoteEvent {
    pub kind: InstrumentNoteKind,
    pub sample_offset: u32,
    pub channel: u8,
    pub pitch: u8,
    pub velocity: f32,
    pub note_id: i32,
    pub live: bool,
}

/// MIDI messages that VST3 maps to plugin-declared parameter IDs, rather than raw note events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstrumentControlKind {
    Cc(u8),
    PitchBend,
    ChannelPressure,
}
impl InstrumentControlKind {
    pub(super) fn number(self) -> Option<usize> {
        match self {
            Self::Cc(n) if n < 128 => Some(n as usize),
            Self::Cc(_) => None,
            Self::ChannelPressure => Some(128),
            Self::PitchBend => Some(129),
        }
    }
}
/// Maximum MIDI control messages per processing block (independent of note events).
pub const MAX_INSTRUMENT_CONTROLS: usize = super::MAX_CONTROL_POINTS;
/// One normalized hardware controller action in a block. Pitch-bend center is 0.5; the source
/// supplies 7-bit CC/pressure or 14-bit pitch-wheel values normalized to [0,1].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InstrumentControlEvent {
    pub kind: InstrumentControlKind,
    pub sample_offset: u32,
    pub channel: u8,
    pub value: f32,
}

/// Validation and processing errors contain no heap data: safe on a real-time thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstrumentBlockError {
    InvalidBlock,
    TooManyEvents,
    InvalidNote,
    InvalidControl,
    UnsortedEvents,
    PluginRefused,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NoteOn {
    channel: i16,
    pitch: i16,
    tuning: f32,
    velocity: f32,
    length: i32,
    note_id: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct NoteOff {
    channel: i16,
    pitch: i16,
    velocity: f32,
    note_id: i32,
    tuning: f32,
}
// The largest VST3 event union member on 64-bit is a note expression text payload:
// three 32-bit fields, four bytes padding and an eight-byte pointer. These words provide its
// size/alignment without constructing or dereferencing any non-note payload pointers.
#[repr(C)]
#[derive(Clone, Copy)]
union Payload {
    words: [u64; 3],
    on: NoteOn,
    off: NoteOff,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Event {
    bus: i32,
    offset: i32,
    ppq: f64,
    flags: u16,
    kind: u16,
    payload: Payload,
}
const EMPTY: Event = Event {
    bus: 0,
    offset: 0,
    ppq: 0.,
    flags: 0,
    kind: 0,
    payload: Payload { words: [0; 3] },
};

#[repr(C)]
struct EventsTable {
    unknown: Unknown,
    count: unsafe extern "system" fn(Object) -> i32,
    get: unsafe extern "system" fn(Object, i32, *mut Event) -> TResult,
    add: unsafe extern "system" fn(Object, *mut Event) -> TResult,
}
#[repr(C)]
pub(super) struct EventList {
    table: *const EventsTable,
    count: usize,
    events: [Event; MAX_INSTRUMENT_EVENTS],
}
static TABLE: EventsTable = EventsTable {
    unknown: Unknown {
        query: event_query,
        add_ref: host_count,
        release: host_count,
    },
    count: event_count,
    get: event_get,
    add: event_add,
};

unsafe extern "system" fn event_query(this: Object, id: *const Tuid, out: *mut Object) -> TResult {
    // SAFETY: the plugin's queryInterface ABI supplies writable `out` and readable IID.
    unsafe { host_query(this, id, out, &IID_EVENTS) }
}
unsafe extern "system" fn event_count(this: Object) -> i32 {
    if this.is_null() {
        return 0;
    }
    // SAFETY: `this` is the live EventList passed during one processing call.
    unsafe { (*this.cast::<EventList>()).count as i32 }
}
unsafe extern "system" fn event_get(this: Object, index: i32, out: *mut Event) -> TResult {
    if this.is_null() || out.is_null() || index < 0 {
        return FALSE;
    }
    // SAFETY: `this` is the live EventList; plugin provides writable space for one Event.
    unsafe {
        let list = &*this.cast::<EventList>();
        if index as usize >= list.count {
            return FALSE;
        }
        out.write(list.events[index as usize]);
    }
    OK
}
unsafe extern "system" fn event_add(_: Object, _: *mut Event) -> TResult {
    // Input events are read-only to the processor; output events are not routed yet.
    FALSE
}
impl EventList {
    pub(super) fn new() -> Self {
        Self {
            table: &TABLE,
            count: 0,
            events: [EMPTY; MAX_INSTRUMENT_EVENTS],
        }
    }
    pub(super) fn prepare(
        &mut self,
        notes: &[InstrumentNoteEvent],
        frames: usize,
        pos: &crate::SongPosition,
        rate: f64,
        channels: i32,
    ) -> Result<(), InstrumentBlockError> {
        self.count = 0;
        if notes.len() > MAX_INSTRUMENT_EVENTS {
            return Err(InstrumentBlockError::TooManyEvents);
        }
        let mut last = 0;
        for (i, n) in notes.iter().enumerate() {
            if n.sample_offset as usize >= frames
                || i32::from(n.channel) >= channels
                || n.pitch > 127
                || !n.velocity.is_finite()
                || !(0.0..=1.0).contains(&n.velocity)
                || n.note_id < -1
            {
                return Err(InstrumentBlockError::InvalidNote);
            }
            if i > 0 && n.sample_offset < last {
                return Err(InstrumentBlockError::UnsortedEvents);
            }
            last = n.sample_offset;
        }
        for (i, n) in notes.iter().enumerate() {
            let mut e = EMPTY;
            e.offset = n.sample_offset as i32;
            e.ppq = pos.beat
                + if pos.playing {
                    f64::from(n.sample_offset) * pos.tempo / (60. * rate)
                } else {
                    0.
                };
            e.flags = u16::from(n.live);
            let channel = i16::from(n.channel);
            let pitch = i16::from(n.pitch);
            match n.kind {
                InstrumentNoteKind::On => {
                    e.kind = 0;
                    e.payload.on = NoteOn {
                        channel,
                        pitch,
                        tuning: 0.,
                        velocity: n.velocity,
                        length: 0,
                        note_id: n.note_id,
                    };
                }
                InstrumentNoteKind::Off => {
                    e.kind = 1;
                    e.payload.off = NoteOff {
                        channel,
                        pitch,
                        velocity: n.velocity,
                        note_id: n.note_id,
                        tuning: 0.,
                    };
                }
            }
            self.events[i] = e;
        }
        self.count = notes.len();
        Ok(())
    }
    pub(super) fn object(&mut self) -> Object {
        std::ptr::from_mut(self).cast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn note(offset: u32) -> InstrumentNoteEvent {
        InstrumentNoteEvent {
            kind: InstrumentNoteKind::On,
            sample_offset: offset,
            channel: 3,
            pitch: 61,
            velocity: 0.75,
            note_id: 12,
            live: true,
        }
    }
    #[test]
    fn abi_has_expected_size_offsets_and_vtable_behavior() {
        assert_eq!(std::mem::size_of::<Event>(), 48);
        assert_eq!(std::mem::offset_of!(Event, payload), 24);
        assert_eq!(std::mem::size_of::<Payload>(), 24);
        assert_eq!(std::mem::size_of::<NoteOn>(), 20);
        assert_eq!(std::mem::size_of::<NoteOff>(), 16);
        let mut list = EventList::new();
        let pos = crate::SongPosition {
            playing: true,
            beat: 4.,
            tempo: 120.,
            ..Default::default()
        };
        assert_eq!(list.prepare(&[note(12)], 32, &pos, 48_000., 16), Ok(()));
        let obj = list.object();
        let mut e = EMPTY;
        // SAFETY: obj and out refer to live test objects with the ABI's expected layout.
        unsafe {
            assert_eq!(event_count(obj), 1);
            assert_eq!(event_get(obj, 0, &mut e), OK);
            assert_eq!(event_get(obj, -1, &mut e), FALSE);
            assert_eq!(event_get(obj, 1, &mut e), FALSE);
            assert_eq!(event_add(obj, &mut e), FALSE);
            let mut queried = std::ptr::null_mut();
            assert_eq!(event_query(obj, &IID_EVENTS, &mut queried), OK);
            assert_eq!(queried, obj);
            assert_eq!(e.payload.on.pitch, 61);
            assert_eq!(e.payload.on.note_id, 12);
            assert_eq!(e.payload.on.velocity, 0.75);
        }
        assert_eq!(e.offset, 12);
        assert_eq!(e.flags, 1);
        assert!((e.ppq - 4.0005).abs() < 1e-8);
    }
    #[test]
    fn invalid_events_are_never_partially_sent() {
        let mut list = EventList::new();
        let p = crate::SongPosition::default();
        assert_eq!(
            list.prepare(&[note(5), note(4)], 32, &p, 48_000., 16),
            Err(InstrumentBlockError::UnsortedEvents)
        );
        assert_eq!(list.count, 0);
        assert_eq!(
            list.prepare(&[note(32)], 32, &p, 48_000., 16),
            Err(InstrumentBlockError::InvalidNote)
        );
        assert_eq!(list.count, 0);
        assert_eq!(
            list.prepare(&[note(1); MAX_INSTRUMENT_EVENTS + 1], 32, &p, 48_000., 16),
            Err(InstrumentBlockError::TooManyEvents)
        );
        assert_eq!(list.count, 0);
        assert_eq!(
            list.prepare(&[note(1)], 32, &p, 48_000., 2),
            Err(InstrumentBlockError::InvalidNote)
        );
    }
}

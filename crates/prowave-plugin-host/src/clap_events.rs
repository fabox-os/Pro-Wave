//! CLAP's events, written out from `clap/events.h`: the list a plug-in reads for one block
//! (parameter moves and notes, each at its frame) and the transport.

use crate::{MidiEvent, MAX_CHANGES, MAX_EVENTS};
use std::ffi::c_void;

const CORE_EVENT_SPACE: u16 = 0;
const EVENT_NOTE_ON: u16 = 0;
const EVENT_NOTE_OFF: u16 = 1;
const EVENT_NOTE_CHOKE: u16 = 2;
const EVENT_NOTE_EXPRESSION: u16 = 4;
const EVENT_PARAM_VALUE: u16 = 5;
const EVENT_MIDI: u16 = 10;
/// `CLAP_NOTE_DIALECT_CLAP` and `CLAP_NOTE_DIALECT_MIDI`.
pub(crate) const DIALECT_CLAP: u32 = 1;
pub(crate) const DIALECT_MIDI: u32 = 2;
/// `CLAP_NOTE_DIALECT_MIDI_MPE`.
pub(crate) const DIALECT_MPE: u32 = 4;

/// The `clap_note_expression` ids that are used.
#[derive(Clone, Copy)]
pub(crate) enum Expression {
    /// In semitones.
    Tuning = 2,
    Brightness = 5,
    Pressure = 6,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct EventHeader {
    size: u32,
    time: u32,
    space: u16,
    kind: u16,
    flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ParamValueEvent {
    header: EventHeader,
    param_id: u32,
    cookie: *mut c_void,
    note_id: i32,
    port: i16,
    channel: i16,
    key: i16,
    value: f64,
}

/// `clap_event_note`.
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

/// `clap_event_note_expression`.
#[repr(C)]
#[derive(Clone, Copy)]
struct ExpressionEvent {
    header: EventHeader,
    expression_id: i32,
    note_id: i32,
    port: i16,
    channel: i16,
    key: i16,
    value: f64,
}

/// `clap_event_midi`.
#[repr(C)]
#[derive(Clone, Copy)]
struct MidiData {
    header: EventHeader,
    port: u16,
    data: [u8; 3],
}

/// One input event of a block; every kind begins with its header.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union Event {
    header: EventHeader,
    param: ParamValueEvent,
    note: NoteEvent,
    midi: MidiData,
    expression: ExpressionEvent,
}

impl Event {
    fn time(&self) -> u32 {
        // SAFETY: every kind of event begins with its header.
        unsafe { self.header.time }
    }
}

fn header<T>(time: u32, kind: u16) -> EventHeader {
    EventHeader {
        size: std::mem::size_of::<T>() as u32,
        time,
        space: CORE_EVENT_SPACE,
        kind,
        flags: 0,
    }
}

/// Parameter `id` (with the plug-in's `cookie` for it) goes to `value` at frame `time`.
pub(crate) fn param_value(time: u32, id: u32, cookie: *mut c_void, value: f64) -> Event {
    Event {
        param: ParamValueEvent {
            header: header::<ParamValueEvent>(time, EVENT_PARAM_VALUE),
            param_id: id,
            cookie,
            note_id: -1,
            port: -1,
            channel: -1,
            key: -1,
            value,
        },
    }
}

/// The note held as `key` on `channel` gets `value` of `what` at frame `time`.
pub(crate) fn note_expression(
    time: u32,
    what: Expression,
    channel: u8,
    key: u8,
    value: f64,
) -> Event {
    Event {
        expression: ExpressionEvent {
            header: header::<ExpressionEvent>(time, EVENT_NOTE_EXPRESSION),
            expression_id: what as i32,
            note_id: -1,
            port: 0,
            channel: i16::from(channel),
            key: i16::from(key),
            value,
        },
    }
}

/// An event's kind, key (a MIDI event: its status) and value (a note: its velocity).
#[cfg(test)]
pub(crate) fn describe(event: &Event) -> (u16, i16, f64) {
    // SAFETY: the header says which kind of the union it is.
    unsafe {
        match event.header.kind {
            EVENT_NOTE_ON | EVENT_NOTE_OFF => {
                let note = event.note;
                let velocity = if note.header.kind == EVENT_NOTE_ON {
                    note.velocity
                } else {
                    0.0
                };
                (note.header.kind, note.key, velocity)
            }
            EVENT_NOTE_EXPRESSION => {
                let e = event.expression;
                (EVENT_NOTE_EXPRESSION, e.key, e.value)
            }
            EVENT_MIDI => (EVENT_MIDI, i16::from(event.midi.data[0]), 0.0),
            kind => (kind, -1, 0.0),
        }
    }
}

/// A MIDI message as the plug-in's note port takes it (`dialects`), if it takes it at all.
pub(crate) fn midi_event(message: &MidiEvent, dialects: u32) -> Option<Event> {
    let channel = i16::from(message.channel());
    let note = |kind, key: i16, velocity: f64| Event {
        note: NoteEvent {
            header: header::<NoteEvent>(message.offset, kind),
            note_id: -1,
            port: 0,
            channel,
            key,
            velocity,
        },
    };
    let clap = dialects & DIALECT_CLAP != 0;
    if clap && (message.is_note_on() || message.is_note_off()) {
        let kind = if message.is_note_on() {
            EVENT_NOTE_ON
        } else {
            EVENT_NOTE_OFF
        };
        let velocity = f64::from(message.data[2]) / 127.0;
        return Some(note(kind, i16::from(message.data[1]), velocity));
    }
    if dialects & (DIALECT_MIDI | DIALECT_MPE) != 0 {
        return Some(Event {
            midi: MidiData {
                header: header::<MidiData>(message.offset, EVENT_MIDI),
                port: 0,
                data: message.data,
            },
        });
    }
    // "All sound off" and "all notes off" for a plug-in that takes only CLAP notes: every key
    // of the channel is choked.
    (clap && message.kind() == 0xB0 && matches!(message.data[1], 120 | 123))
        .then(|| note(EVENT_NOTE_CHOKE, -1, 0.0))
}

/// Room for a block's moves and notes, a note with its expressions being several events.
const INPUTS: usize = MAX_CHANGES + 2 * MAX_EVENTS;

/// The input events of one block, in a list of fixed size.
pub(crate) struct InputList {
    events: [Event; INPUTS],
    count: u32,
}

impl InputList {
    pub(crate) fn new() -> Self {
        Self {
            events: [Event {
                header: header::<EventHeader>(0, 0),
            }; INPUTS],
            count: 0,
        }
    }

    /// Merges the parameter moves and the notes, each already in time order, into the list in
    /// time order (CLAP asks for that). At one frame a move comes first, so that a note
    /// starts with the value it was moved to.
    pub(crate) fn fill(
        &mut self,
        moves: impl Iterator<Item = Event>,
        notes: impl Iterator<Item = Event>,
    ) {
        let (mut moves, mut notes) = (moves.peekable(), notes.peekable());
        self.count = 0;
        for slot in &mut self.events {
            let move_first = match (moves.peek(), notes.peek()) {
                (Some(m), Some(n)) => m.time() <= n.time(),
                (m, _) => m.is_some(),
            };
            let next = if move_first {
                moves.next()
            } else {
                notes.next()
            };
            let Some(event) = next else {
                break;
            };
            *slot = event;
            self.count += 1;
        }
    }

    /// The list as CLAP hands it to the plug-in, good while the list stays where it is.
    pub(crate) fn clap(&mut self) -> InputEvents {
        InputEvents {
            ctx: std::ptr::from_mut(self).cast(),
            size: events_size,
            get: events_get,
        }
    }
}

/// `clap_input_events`.
#[repr(C)]
pub(crate) struct InputEvents {
    ctx: *mut c_void,
    size: unsafe extern "C" fn(*const InputEvents) -> u32,
    get: unsafe extern "C" fn(*const InputEvents, u32) -> *const EventHeader,
}

/// `clap_output_events`.
#[repr(C)]
pub(crate) struct OutputEvents {
    ctx: *mut c_void,
    try_push: unsafe extern "C" fn(*const OutputEvents, *const EventHeader) -> bool,
}

impl OutputEvents {
    /// The list a plug-in writes into. What it reports back (its own parameter moves) is not
    /// followed: its parameters are read from it on the main thread.
    pub(crate) fn ignored() -> Self {
        Self {
            ctx: std::ptr::null_mut(),
            try_push: events_push,
        }
    }
}

unsafe extern "C" fn events_size(list: *const InputEvents) -> u32 {
    // SAFETY: `ctx` is the `InputList` of the block being processed (set in `InputList::clap`).
    unsafe { (*(*list).ctx.cast::<InputList>()).count }
}

unsafe extern "C" fn events_get(list: *const InputEvents, index: u32) -> *const EventHeader {
    // SAFETY: as in `events_size`.
    let list = unsafe { &*(*list).ctx.cast::<InputList>() };
    if index < list.count {
        // SAFETY: every kind of event begins with its header.
        unsafe { &list.events[index as usize].header }
    } else {
        std::ptr::null()
    }
}

unsafe extern "C" fn events_push(_: *const OutputEvents, _: *const EventHeader) -> bool {
    true
}

/// `clap_event_transport`: where the song is.
#[repr(C)]
pub(crate) struct TransportEvent {
    header: EventHeader,
    flags: u32,
    song_pos_beats: i64,
    song_pos_seconds: i64,
    tempo: f64,
    tempo_inc: f64,
    loop_start_beats: i64,
    loop_end_beats: i64,
    loop_start_seconds: i64,
    loop_end_seconds: i64,
    bar_start: i64,
    bar_number: i32,
    tsig_num: u16,
    tsig_denom: u16,
}

/// `CLAP_EVENT_TRANSPORT`.
const EVENT_TRANSPORT: u16 = 9;
const TRANSPORT_HAS_TEMPO: u32 = 1;
const TRANSPORT_HAS_BEATS_TIMELINE: u32 = 1 << 1;
const TRANSPORT_HAS_SECONDS_TIMELINE: u32 = 1 << 2;
const TRANSPORT_HAS_TIME_SIGNATURE: u32 = 1 << 3;
const TRANSPORT_IS_PLAYING: u32 = 1 << 4;
const TRANSPORT_IS_RECORDING: u32 = 1 << 5;
const TRANSPORT_IS_LOOP_ACTIVE: u32 = 1 << 6;
/// `CLAP_BEATTIME_FACTOR` and `CLAP_SECTIME_FACTOR`: beats and seconds are 31-bit fixed point.
const FIXED_POINT: f64 = 2_147_483_648.0;

impl TransportEvent {
    /// The song position as a CLAP transport event for the first frame of a block.
    pub(crate) fn from_position(pos: &crate::SongPosition) -> Self {
        let fixed = |x: f64| (x * FIXED_POINT) as i64;
        let (loop_a, loop_b) = pos.cycle.unwrap_or((0.0, 0.0));
        let mut flags = TRANSPORT_HAS_TEMPO
            | TRANSPORT_HAS_BEATS_TIMELINE
            | TRANSPORT_HAS_SECONDS_TIMELINE
            | TRANSPORT_HAS_TIME_SIGNATURE;
        if pos.playing {
            flags |= TRANSPORT_IS_PLAYING;
        }
        if pos.recording {
            flags |= TRANSPORT_IS_RECORDING;
        }
        if pos.cycle.is_some() {
            flags |= TRANSPORT_IS_LOOP_ACTIVE;
        }
        TransportEvent {
            header: header::<TransportEvent>(0, EVENT_TRANSPORT),
            flags,
            song_pos_beats: fixed(pos.beat),
            song_pos_seconds: fixed(pos.seconds),
            tempo: pos.tempo,
            tempo_inc: 0.0,
            loop_start_beats: fixed(loop_a),
            loop_end_beats: fixed(loop_b),
            loop_start_seconds: fixed(pos.seconds_of(loop_a)),
            loop_end_seconds: fixed(pos.seconds_of(loop_b)),
            bar_start: fixed(pos.bar_start),
            bar_number: pos.bar_number,
            tsig_num: pos.sig_num as u16,
            tsig_denom: pos.sig_den as u16,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times(list: &InputList) -> Vec<(u32, u16)> {
        list.events[..list.count as usize]
            .iter()
            // SAFETY: every kind of event begins with its header.
            .map(|e| unsafe { (e.header.time, e.header.kind) })
            .collect()
    }

    #[test]
    fn moves_and_notes_are_merged_in_time_order() {
        let moves = [0, 16, 90].map(|t| param_value(t, 1, std::ptr::null_mut(), 0.5));
        let notes = [
            MidiEvent::note_on(0, 0, 60, 100),
            MidiEvent::note_on(40, 0, 61, 100),
            MidiEvent::note_off(100, 0, 60),
        ];
        let mut list = InputList::new();
        list.fill(
            moves.into_iter(),
            notes.iter().filter_map(|m| midi_event(m, DIALECT_CLAP)),
        );
        assert_eq!(
            times(&list),
            [
                (0, EVENT_PARAM_VALUE),
                (0, EVENT_NOTE_ON),
                (16, EVENT_PARAM_VALUE),
                (40, EVENT_NOTE_ON),
                (90, EVENT_PARAM_VALUE),
                (100, EVENT_NOTE_OFF),
            ]
        );
    }
}

//! VST3's notes (`IEventList`) and the controller's MIDI map (`IMidiMapping`): how a VST3
//! instrument is played. Notes are events; controllers, pitch bend and pressure are parameter
//! moves, the parameter for each given by the plug-in's map (`ivstevents.h`,
//! `ivsteditcontroller.h`, `ivstmidicontrollers.h`).

use crate::vst3::{host_count, host_query, iid, Object, TResult, Tuid, Unknown, FALSE, OK};
use crate::{MidiEvent, MAX_EVENTS};

const IID_EVENT_LIST: Tuid = iid(0x3A2C_4214, 0x3463_49FE, 0xB2C4_F397, 0xB969_5A44);
pub(crate) const IID_MIDI_MAPPING: Tuid = iid(0xDF0F_F9F7, 0x49B7_4669, 0xB63A_B732, 0x7ADB_F5E5);

const NOTE_ON: u16 = 0;
const NOTE_OFF: u16 = 1;
const POLY_PRESSURE: u16 = 3;

/// `ControllerNumbers`: channel pressure and pitch bend follow the 128 MIDI controllers.
const AFTERTOUCH: usize = 128;
const PITCH_BEND: usize = 129;
const CONTROLLERS: usize = 130;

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

#[repr(C)]
#[derive(Clone, Copy)]
struct PolyPressure {
    channel: i16,
    pitch: i16,
    pressure: f32,
    note_id: i32,
}

/// The union of `Event`; the largest member of the SDK's (`NoteExpressionTextEvent`) is three
/// pointer-aligned words.
#[repr(C)]
#[derive(Clone, Copy)]
union EventData {
    note_on: NoteOn,
    note_off: NoteOff,
    poly_pressure: PolyPressure,
    words: [u64; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Event {
    bus: i32,
    offset: i32,
    ppq: f64,
    flags: u16,
    kind: u16,
    data: EventData,
}

#[repr(C)]
struct EventListTable {
    unknown: Unknown,
    count: unsafe extern "system" fn(Object) -> i32,
    get: unsafe extern "system" fn(Object, i32, *mut Event) -> TResult,
    add: unsafe extern "system" fn(Object, *mut Event) -> TResult,
}

/// The `IEventList` of one block's notes.
#[repr(C)]
pub(crate) struct EventList {
    table: *const EventListTable,
    count: i32,
    events: [Event; MAX_EVENTS],
}

static TABLE: EventListTable = EventListTable {
    unknown: Unknown {
        query,
        add_ref: host_count,
        release: host_count,
    },
    count,
    get,
    add,
};

unsafe extern "system" fn query(this: Object, id: *const Tuid, out: *mut Object) -> TResult {
    // SAFETY: the plug-in's `queryInterface` arguments.
    unsafe { host_query(this, id, out, &IID_EVENT_LIST) }
}

unsafe extern "system" fn count(this: Object) -> i32 {
    // SAFETY: `this` is the `EventList` of the block being processed.
    unsafe { (*this.cast::<EventList>()).count }
}

unsafe extern "system" fn get(this: Object, index: i32, out: *mut Event) -> TResult {
    // SAFETY: as in `count`.
    let list = unsafe { &*this.cast::<EventList>() };
    if out.is_null() || index < 0 || index >= list.count {
        return FALSE;
    }
    // SAFETY: `out` is writable for one `Event`; the index is in range.
    unsafe { *out = list.events[index as usize] };
    OK
}

/// What a plug-in writes into its output list is not followed.
unsafe extern "system" fn add(_: Object, _: *mut Event) -> TResult {
    FALSE
}

impl EventList {
    pub(crate) fn new() -> Box<Self> {
        Box::new(Self {
            table: &TABLE,
            count: 0,
            events: [Event {
                bus: 0,
                offset: 0,
                ppq: 0.0,
                flags: 0,
                kind: 0,
                data: EventData { words: [0; 3] },
            }; MAX_EVENTS],
        })
    }

    pub(crate) fn object(&mut self) -> Object {
        std::ptr::from_mut(self).cast()
    }

    /// Fills the list with the notes of `messages`; the controllers are not events in VST3
    /// (see [`MidiMap`]).
    pub(crate) fn fill(&mut self, messages: &[MidiEvent]) {
        let mut n = 0;
        for message in messages {
            let channel = i16::from(message.channel());
            let pitch = i16::from(message.data[1]);
            let velocity = f32::from(message.data[2]) / 127.0;
            let (kind, data) = if message.is_note_on() {
                let note = NoteOn {
                    channel,
                    pitch,
                    tuning: 0.0,
                    velocity,
                    length: 0,
                    note_id: -1,
                };
                (NOTE_ON, EventData { note_on: note })
            } else if message.is_note_off() {
                let note = NoteOff {
                    channel,
                    pitch,
                    velocity,
                    note_id: -1,
                    tuning: 0.0,
                };
                (NOTE_OFF, EventData { note_off: note })
            } else if message.kind() == 0xA0 {
                let pressure = PolyPressure {
                    channel,
                    pitch,
                    pressure: velocity,
                    note_id: -1,
                };
                (
                    POLY_PRESSURE,
                    EventData {
                        poly_pressure: pressure,
                    },
                )
            } else {
                continue;
            };
            let Some(slot) = self.events.get_mut(n) else {
                break;
            };
            *slot = Event {
                bus: 0,
                offset: message.offset as i32,
                ppq: 0.0,
                flags: 0,
                kind,
                data,
            };
            n += 1;
        }
        self.count = n as i32;
    }
}

#[repr(C)]
pub(crate) struct MidiMappingTable {
    unknown: Unknown,
    assignment: unsafe extern "system" fn(Object, i32, i16, i16, *mut u32) -> TResult,
}

/// Which parameter each controller of channel 1 moves, as the plug-in says (read at load).
pub(crate) struct MidiMap([Option<u32>; CONTROLLERS]);

impl MidiMap {
    pub(crate) fn empty() -> Self {
        Self([None; CONTROLLERS])
    }

    /// Asks `mapping` (a live `IMidiMapping`) for the whole map.
    ///
    /// # Safety
    /// `mapping` is a live `IMidiMapping` and this is the main thread.
    pub(crate) unsafe fn read(mapping: Object) -> Self {
        let mut map = [None; CONTROLLERS];
        // SAFETY: the caller's contract: the object's table is `IMidiMapping`'s.
        let table = unsafe { &*(*mapping).cast::<MidiMappingTable>() };
        for (number, slot) in map.iter_mut().enumerate() {
            let mut id = 0u32;
            // SAFETY: the plug-in's function with a writable id.
            if unsafe { (table.assignment)(mapping, 0, 0, number as i16, &mut id) } == OK {
                *slot = Some(id);
            }
        }
        Self(map)
    }

    /// The parameter move a controller, pitch bend or pressure message is, if the plug-in
    /// takes it: the parameter's id and its position (0..=1).
    pub(crate) fn translate(&self, message: &MidiEvent) -> Option<(u32, f64)> {
        let [_, a, b] = message.data;
        let (number, value) = match message.kind() {
            0xB0 => (usize::from(a & 127), f64::from(b) / 127.0),
            0xD0 => (AFTERTOUCH, f64::from(a) / 127.0),
            0xE0 => {
                let bend = u16::from(a & 127) | (u16::from(b & 127) << 7);
                (PITCH_BEND, f64::from(bend) / 16383.0)
            }
            _ => return None,
        };
        Some((self.0.get(number).copied().flatten()?, value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    /// The layout of `Event` in the VST3 SDK (`ivstevents.h`) on a 64-bit system.
    #[test]
    fn the_event_has_the_sdks_layout() {
        assert_eq!(offset_of!(Event, offset), 4);
        assert_eq!(offset_of!(Event, ppq), 8);
        assert_eq!(offset_of!(Event, kind), 18);
        assert_eq!(offset_of!(Event, data), 24);
        assert_eq!(size_of::<Event>(), 48);
        assert_eq!(size_of::<NoteOn>(), 20);
        assert_eq!(size_of::<NoteOff>(), 16);
    }

    #[test]
    fn controllers_become_parameter_moves_and_notes_become_events() {
        let mut map = MidiMap::empty();
        map.0[1] = Some(7);
        map.0[PITCH_BEND] = Some(9);
        assert_eq!(
            map.translate(&MidiEvent::control(0, 0, 1, 127)),
            Some((7, 1.0))
        );
        assert_eq!(map.translate(&MidiEvent::control(0, 0, 2, 127)), None);
        let bend = MidiEvent::new(0, [0xE0, 0x7F, 0x7F]);
        assert_eq!(map.translate(&bend), Some((9, 1.0)));
        let mut list = EventList::new();
        list.fill(&[
            MidiEvent::note_on(5, 2, 60, 127),
            MidiEvent::control(5, 2, 1, 1),
            MidiEvent::note_off(9, 2, 60),
        ]);
        assert_eq!(list.count, 2);
        assert_eq!((list.events[0].offset, list.events[0].kind), (5, NOTE_ON));
        assert_eq!((list.events[1].offset, list.events[1].kind), (9, NOTE_OFF));
    }
}

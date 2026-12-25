//! What a region holds: notes, takes, take folders and MIDI events.
use super::{AudioRegion, NoteScore};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Note {
    pub start: f32, // beats from region start
    pub len: f32,
    pub pitch: u8,
    pub vel: u8,
    /// Articulation ID (Logic): 1-254 chooses how the note is played, 0 leaves it to the
    /// instrument.
    pub art: u8,
    /// MPE member channel (1-15, 0-based): the pitch bend, pressure and controllers on it
    /// belong to this note alone. 0 is the track's own channel.
    pub chan: u8,
    /// How the Score Editor writes the note, where it differs from the automatic way.
    pub score: NoteScore,
}

/// One pass of a cycle recording.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Take {
    pub notes: Vec<Note>,
    pub controls: Vec<Control>,
    /// The take of an audio recording (see `audio_takes.rs`).
    pub audio: Option<AudioRegion>,
}

/// A stretch of a take folder (beats from the region start) that plays this take.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompSegment {
    pub start: f32,
    pub end: f32,
    pub take: usize,
}

/// Logic's take folder: several takes of the same passage and the comp that plays one of
/// them in each stretch. See `takes.rs`.
#[derive(Clone, Debug, PartialEq)]
pub struct TakeFolder {
    pub takes: Vec<Take>,
    /// Sorted, without gaps or overlaps, covering `0..len`.
    pub comp: Vec<CompSegment>,
    /// Length of the folder in beats.
    pub len: f32,
    /// Shown opened, with a row for each take (not saved).
    pub open: bool,
}

/// A MIDI event in a region: a controller (the sustain pedal is controller 64), pitch bend,
/// channel pressure, or one byte of a System Exclusive message (see the constants below).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Control {
    pub start: f32, // beats from region start
    /// What the event is: a controller number 0-127, or one of the reserved kinds below.
    pub num: u8,
    /// The value: 0-127 for a controller and for channel pressure, 0-16383 (centre 8192) for
    /// pitch bend, one byte (0-255) of a System Exclusive message for [`SYSEX_BYTE`].
    pub val: u16,
    /// MPE member channel, as [`Note::chan`]; 0 for the track's own channel.
    pub chan: u8,
}

/// Reserved event kinds (`Control::num` above 127): pitch bend, channel pressure, and one byte of
/// a System Exclusive message. The bytes of one message are consecutive events at the same start,
/// in order: the first is 0xF0 and the last 0xF7. Key pressure has the value `pitch << 8 |
/// pressure`; a program change is one that does not start the track.
pub use prowave_midi::kind::{
    CHANNEL_PRESSURE, PITCH_BEND, POLY_PRESSURE, PROGRAM_CHANGE, SYSEX_BYTE,
};
/// The MIDI channel (0-15) of the notes that follow, recorded for instruments that choose an
/// articulation by channel. It is not a MIDI message of its own.
pub const NOTE_CHANNEL: u8 = prowave_instruments::CHANNEL_CONTROL;

impl Control {
    /// The event with its value brought into the range of its kind, for data read from a file.
    /// `None` for a kind this app does not know.
    pub fn repaired(self) -> Option<Self> {
        let most = match self.num {
            0..=127 | CHANNEL_PRESSURE | PROGRAM_CHANGE => 127,
            PITCH_BEND => 16383,
            POLY_PRESSURE => 0x7f7f,
            SYSEX_BYTE => 255,
            NOTE_CHANNEL => 15,
            _ => return None,
        };
        Some(Self {
            val: self.val.min(most),
            chan: self.chan.min(15),
            ..self
        })
    }
}

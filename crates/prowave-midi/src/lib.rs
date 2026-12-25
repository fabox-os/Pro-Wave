//! MIDI for Pro Wave, with no knowledge of the project or the engine:
//!
//! - [`message`]: MIDI 1.0 messages and a byte-stream parser (running status, System
//!   Exclusive, real-time bytes inside other messages).
//! - [`ump`]: MIDI 2.0 Universal MIDI Packets, with the MIDI 2.0 value scaling.
//! - [`mpe`]: MIDI Polyphonic Expression: zone configuration and per-note expression.
//! - [`smf`]: Standard MIDI Files (`.mid`).
//! - [`clip`]: MIDI 2.0 Clip Files (`.midi2`).
//!
//! All input is untrusted: every read is bounds-checked and sizes are capped.
#![forbid(unsafe_code)]

pub mod clip;
mod collect;
pub mod file;
pub mod message;
pub mod mpe;
pub mod smf;
pub mod ump;

pub use file::{FileControl, FileNote, FileTrack, KeySig, MidiFile};

/// Event kinds above the 128 MIDI controllers, used by [`FileControl::num`] (and by Pro
/// Wave's regions).
pub mod kind {
    /// Pitch bend, 0-16383 (centre 8192).
    pub const PITCH_BEND: u8 = 128;
    /// Channel pressure (aftertouch), 0-127.
    pub const CHANNEL_PRESSURE: u8 = 129;
    /// One byte of a System Exclusive message (F0 first, F7 last).
    pub const SYSEX_BYTE: u8 = 130;
    /// Polyphonic key pressure: the value is `pitch << 8 | pressure`.
    pub const POLY_PRESSURE: u8 = 133;
    /// Program change, 0-127.
    pub const PROGRAM_CHANGE: u8 = 134;
}

/// The highest Articulation ID (IDs are 1-254; 0 means none).
pub const MAX_ARTICULATION: u8 = 254;

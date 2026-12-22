//! Standard MIDI Files (`.mid`), formats 0, 1 and 2: [`parse`] and [`write`] work on bytes.
//!
//! Read and written: notes (with their channel), every controller, pitch bend, channel and
//! key pressure, program changes, System Exclusive, lyrics, tempo, time and key signatures,
//! markers, track names, and MPE (an MPE Configuration Message keeps the zone's channels in
//! one track). Articulation IDs are kept in a Sequencer-Specific meta event with the
//! non-commercial manufacturer ID 0x7D, which other programs ignore.

mod read;
mod write;

#[cfg(test)]
mod tests;

pub use read::parse;
pub use write::write;

/// The start of the Sequencer-Specific meta event that gives a note its Articulation ID:
/// manufacturer 0x7D, then "ART". Channel, pitch and ID follow.
const ARTICULATION_EVENT: [u8; 4] = [0x7d, b'A', b'R', b'T'];

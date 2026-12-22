//! The Global Tracks of a project file: signature changes, markers, chords, arrangement
//! sections and tempo changes.

use serde::{Deserialize, Serialize};

/// A time-signature change: `num/den` from the start of the 1-based `bar` on.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub struct SigChangeDoc {
    pub bar: u32,
    pub num: u8,
    pub den: u8,
}

/// A marker from `beat` (quarter notes from the start) on.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct MarkerDoc {
    pub beat: f64,
    pub name: String,
    pub color: [u8; 3],
}

/// A chord of the Chord track, from `beat` for `len` quarter notes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ChordDoc {
    pub beat: f64,
    pub len: f64,
    /// Pitch class of the root, 0 = C.
    pub root: u8,
    /// What follows the root in the chord's name: "", "m", "maj7"…
    pub quality: String,
    /// Pitch class of another note in the bass.
    pub bass: Option<u8>,
}

/// A section of the Arrangement track: whole bars, counted from 0.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct SectionDoc {
    pub start_bar: u32,
    pub len_bars: u32,
    pub name: String,
    pub color: [u8; 3],
}

/// A tempo change: `bpm` from `beat` (quarter notes from the start) on.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub struct TempoChangeDoc {
    pub beat: f64,
    pub bpm: f32,
    /// Moves in a straight line to the next change's tempo instead of holding (a tempo curve).
    pub ramp: bool,
}

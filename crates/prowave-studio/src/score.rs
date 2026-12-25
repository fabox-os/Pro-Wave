//! The Score editor (Logic Pro: Score): the notes of a MIDI region as notation on a grand
//! staff, treble from middle C up and bass below it, with the clefs, the key signature (the
//! project's key, picked at the top of the editor) and the time signature, accidentals that
//! hold to the end of the bar, rests, and notes that cross a bar line or have a length that is
//! not one note value tied together.
//!
//! The notation is a reading of the notes, not a second copy of them: starts and lengths are
//! rounded to sixteenths for the drawing only. The chords of the Chord track are named above
//! the staves. Chords, voices and beams are in `score_engrave`. Click on a staff to add a note
//! (a quarter note at the nearest eighth, spelled in the key), click a note to select it and
//! change its length, right-click it to delete it.
//!
//! Both interfaces show it from here: [`sheet`] says what a frame draws, as [`marks`], and
//! [`pointer`] what the pointer does with it.
pub use lanes::{lane_notes, lanes};
pub use prowave_document::score::*;
pub use systems::{BASS_CLEF, TREBLE_CLEF};
pub use view::ScoreView;
pub use view::{PAGE_GAP, PAGE_H};

mod glyphs;
pub mod lanes;
pub mod layout;
pub mod marks;
pub mod pointer;
pub mod sheet;
mod signs;
pub mod systems;
pub mod view;
pub use layout::*;

/// Distance between two staff lines on screen, in points.
pub const SPACE: f32 = 9.0;
pub const HALF: f32 = SPACE / 2.0;
/// How far before its first beat a bar line is drawn.
pub const BAR_GAP: f32 = 13.0;
/// Width reserved at the left for the clefs.
pub const CLEF_W: f32 = 50.0;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

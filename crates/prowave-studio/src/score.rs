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
//! change its length (`score_edit`), right-click it to delete it.
pub use draw::{BASS_CLEF, TREBLE_CLEF};
pub use lanes::{lane_notes, lanes};
pub use prowave_document::score::*;
pub use view::ScoreView;
pub use view::{PAGE_GAP, PAGE_H};

pub mod lanes;

pub mod layout;

pub mod systems;

pub mod view;
pub use layout::*;

pub mod draw;

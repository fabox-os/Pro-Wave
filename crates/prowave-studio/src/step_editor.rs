//! Editors of Pattern and Drummer regions (Logic Pro: the Step Sequencer and the Drummer
//! Editor). They take the place of the Piano Roll in the bottom panel when the selected region
//! is one of these; the notes are made again from the settings after every change (see
//! `pattern.rs`), and "Convert to MIDI Region" turns the region into an ordinary one.
//!
//! - **Pattern:** a grid with a row for each pitch and a column for each step. Click an empty
//!   step to switch it on (the height of the click is its velocity) and drag to paint more;
//!   click a step that is on to switch it off, or drag up and down in it for its velocity;
//!   right-click or right-drag to clear. Drag a row's name to change its pitch (it sounds
//!   while it is held); right-click it to delete the row.
//! - **Drummer:** the style, the busyness and loudness on a pad (drag the dot), the swing and
//!   how often it fills, the pieces of the kit that play, and a new variation. The lanes show
//!   what it plays.
use crate::model::Track;
pub use crate::model::TrackKind;
pub use live::pattern_region;

pub mod drummer;
pub mod edit;
pub mod grid;
pub mod library;
pub mod names;
pub mod pointer;
pub use names::*;

pub mod values;
pub use values::EditMode;

/// What the editors remember between frames.
#[derive(Default)]
pub struct StepView {
    pub mode: EditMode,
    /// Learn (Add): notes played add rows.
    pub learn: bool,
    /// Live Record: notes played while the song plays switch steps on.
    pub live: bool,
    /// The Pattern Browser is open.
    pub browser: bool,
    pub library: library::Library,
    pub gesture: Option<grid::Gesture>,
    /// The pitch sounding because a row's name is held.
    pub held: Option<u8>,
    /// How far a row's name has been dragged towards its next pitch.
    pub pitch_drag: f32,
    pub scroll_y: f32,
}

/// Whether a track plays a drum kit (so its pattern rows are named after the drums).
pub fn is_drum_track(t: &Track) -> bool {
    t.kind == TrackKind::Drummer
        || t.drums.is_some()
        || t.acoustic.is_some()
        || t.instrument.is_some_and(|i| i.contains("Drum"))
}

pub mod live;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

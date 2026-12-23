//! The Arrangement track (Logic Pro: Global Tracks > Arrangement), shown above the tracks with
//! Track > Show Arrangement Track: the sections of the song.
//!
//! - **+** in its header adds a section of eight bars after the last one; a double-click on an
//!   empty spot adds one there. Double-click a section to rename it, or right-click it for the
//!   usual names, its colour and the rest.
//! - Drag a section to move it with everything in it: onto the middle of another section they
//!   change places, elsewhere it is inserted there. Option-drag copies it. Drag its right edge
//!   to change its length.
//! - Delete empties the selected section of its regions; Delete again removes the section and
//!   closes the gap.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;

#[derive(Clone, Copy)]
pub struct Drag {
    pub section: usize,
    /// The right edge is held.
    pub resize: bool,
    /// Where in the section it was grabbed, in bars.
    pub grab: f64,
}

#[derive(Default)]
pub struct ArrangementTrack {
    pub shown: bool,
    pub selected: Option<usize>,
    /// The section being renamed, and what is typed.
    pub renaming: Option<(usize, String)>,
    pub drag: Option<Drag>,
}

/// The entries run here.
const LABELS: &[&str] = &["Show Arrangement Track"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| s.arrangement.shown,
    apply: |_, _, s| s.arrangement.shown = !s.arrangement.shown,
    window: Some(WindowId::ArrangementRename),
    ..Feature::NONE
};

//! The Chord track (Logic Pro: Global Tracks > Chord), shown above the tracks with Track > Show
//! Chord Track.
//!
//! - **+** in its header, or a double-click on an empty spot: the key's chord there, one bar
//!   long.
//! - Double-click a chord (or right-click > Edit Chord…): its name, root, quality and bass.
//! - Drag a chord to move it, drag its right edge to make it longer or shorter.
//! - Delete removes the selected chord.
//! - Right-click > Create MIDI Region from Chords writes the chords on the selected track.
//!
//! The Score editor writes the chord names above its staves.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;

#[derive(Clone, Copy)]
pub struct Drag {
    pub chord: usize,
    /// The right edge is held (the chord keeps its start).
    pub resize: bool,
    /// Where in the chord it was grabbed, in quarter notes.
    pub grab: f64,
}

#[derive(Default)]
pub struct ChordTrack {
    pub shown: bool,
    pub selected: Option<usize>,
    /// The chord whose editor is open.
    pub editing: Option<usize>,
    /// What is typed in the editor's name field.
    pub text: String,
    /// The name field takes the keyboard when the editor opens.
    pub focus: bool,
    pub drag: Option<Drag>,
}

impl ChordTrack {
    pub fn edit(&mut self, p: &Project, i: usize) {
        if let Some(c) = p.chords.get(i) {
            self.selected = Some(i);
            self.editing = Some(i);
            self.text = c.name(p.spells_flats());
            self.focus = true;
        }
    }

    pub fn delete(&mut self, p: &mut Project, i: usize) {
        if i < p.chords.len() {
            p.chords.remove(i);
        }
        self.selected = None;
        self.editing = None;
        self.drag = None;
    }
}

/// The entries run here.
const LABELS: &[&str] = &["Show Chord Track"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| s.chords.shown,
    apply: |_, _, s| s.chords.shown = !s.chords.shown,
    window: Some(WindowId::ChordEditor),
    ..Feature::NONE
};

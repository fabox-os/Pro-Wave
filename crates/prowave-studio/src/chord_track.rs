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
use crate::tracks_area::TracksView;
use prowave_document::chords::{self, Chord, Quality, MIN_LEN};

/// The width of the handle at a chord's right edge, in points.
pub const EDGE: f32 = 6.0;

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

/// What a menu or a double click asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Edit(usize),
    Delete(usize),
    /// Delete All Chords.
    Clear,
    /// Create MIDI Region from Chords, on the selected track.
    MakeRegion,
}

/// Whether the chord block from `x0` to `x1` is held by its right edge at `x`.
pub fn on_edge(x0: f32, x1: f32, x: f32) -> bool {
    x >= x1 - EDGE.min((x1 - x0) / 3.0)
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

    /// Forgets a selection the project no longer has.
    pub fn prune(&mut self, p: &Project) {
        if self.selected.is_some_and(|i| i >= p.chords.len()) {
            self.selected = None;
        }
    }

    /// The + of the header: the key's chord on the bar at the playhead, with its editor.
    pub fn add_at_playhead(&mut self, p: &mut Project) {
        let bar = p.beats_to_bar(p.position_beats).floor();
        if let Some(i) = p.add_chord(p.bar_to_beats(bar)) {
            self.edit(p, i);
        }
    }

    /// A double click on an empty spot at `at`: a chord on that bar, or at `snapped`, the grid
    /// line before it, when the bar is taken. Its editor opens.
    pub fn add_at(&mut self, p: &mut Project, at: f64, snapped: f64) {
        let bar = p.bar_to_beats(p.beats_to_bar(at).floor());
        let beat = if p.chord_at(bar).is_some() {
            snapped
        } else {
            bar
        };
        if let Some(i) = p.add_chord(beat) {
            self.edit(p, i);
        }
    }

    /// A drag of chord `i` begins with the pointer at beat `at`, on its right edge when
    /// `resize`.
    pub fn drag_begins(&mut self, p: &Project, i: usize, at: f64, resize: bool) {
        // Dragging can reorder the chords under an open editor.
        self.editing = None;
        if let Some(c) = p.chords.get(i) {
            self.selected = Some(i);
            self.drag = Some(Drag {
                chord: i,
                resize,
                grab: at - c.beat,
            });
        }
    }

    /// The pointer of the drag under way is at beat `at`.
    pub fn drag_to(&mut self, p: &mut Project, at: f64, snap: &dyn Fn(f64) -> f64) {
        let Some(d) = self.drag else {
            return;
        };
        let Some(c) = p.chords.get_mut(d.chord) else {
            return;
        };
        if d.resize {
            c.len = (snap(at) - c.beat).max(MIN_LEN);
        } else {
            c.beat = snap((at - d.grab).max(0.0));
        }
    }

    /// The drag was let go: the chord takes its place among the others.
    pub fn drag_ends(&mut self, p: &mut Project) {
        if let Some(d) = self.drag.take() {
            if d.chord < p.chords.len() {
                self.selected = Some(p.settle_chord(d.chord));
            }
        }
    }

    /// Carries out a choice about the chords.
    pub fn run(&mut self, p: &mut Project, tracks: &mut TracksView, action: Action) {
        match action {
            Action::Edit(i) => self.edit(p, i),
            Action::Delete(i) => self.delete(p, i),
            Action::Clear => {
                p.chords.clear();
                self.delete(p, 0);
            }
            Action::MakeRegion => {
                let ti = p.selected_track;
                if let Some(ri) = chords::write_region(p, ti) {
                    tracks.select_only(ti, ri);
                }
            }
        }
    }

    /// The editor's name field holds what was typed: the chord it names, when it can be read.
    pub fn typed(&mut self, p: &mut Project) {
        let Some(c) = self.editing.and_then(|i| p.chords.get_mut(i)) else {
            return;
        };
        if let Some(read) = Chord::parse(&self.text, c.beat, c.len) {
            *c = read;
        }
    }

    /// The editor's lists chose `root`, `quality` and `bass`: the name field follows.
    pub fn choose(&mut self, p: &mut Project, root: u8, quality: Quality, bass: Option<u8>) {
        let flats = p.spells_flats();
        let Some(c) = self.editing.and_then(|i| p.chords.get_mut(i)) else {
            return;
        };
        if (c.root, c.quality, c.bass) != (root, quality, bass) {
            (c.root, c.quality, c.bass) = (root, quality, bass);
            self.text = c.name(flats);
        }
    }
}

/// How a quality is listed: by its suffix, "maj" for a major chord.
pub fn quality_label(q: Quality) -> &'static str {
    match q.suffix() {
        "" => "maj",
        s => s,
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

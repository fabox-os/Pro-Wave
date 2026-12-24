//! What the editor panel shows for the selected region, and the pieces of the Piano Roll that
//! come from it: its colour, its bar numbers and the names of its keys.
use crate::model::{Generator, Project};
use crate::rgb::Rgb;
use crate::ViewState;

use super::target_region;

/// What the panel shows, and the region it is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// No MIDI region.
    Empty,
    /// A take folder, which has no notes of its own to edit.
    Folder(usize, usize),
    /// The Score, which its tab chose.
    Score(usize, usize),
    /// A Pattern or Drummer region, which has its own editor.
    Steps {
        at: (usize, usize),
        drummer: bool,
    },
    Notes(usize, usize),
}

impl Shown {
    pub fn region(self) -> Option<(usize, usize)> {
        match self {
            Shown::Empty => None,
            Shown::Folder(t, r) | Shown::Score(t, r) | Shown::Notes(t, r) => Some((t, r)),
            Shown::Steps { at, .. } => Some(at),
        }
    }

    /// Whether the region is an ordinary MIDI region, which the Score can show too.
    pub fn ordinary(self) -> bool {
        matches!(self, Shown::Score(..) | Shown::Notes(..))
    }

    /// The place of the lit tab among [`TABS`].
    pub fn tab(self) -> usize {
        match self {
            Shown::Score(..) => 1,
            Shown::Steps { drummer: false, .. } => 2,
            Shown::Steps { drummer: true, .. } => 3,
            _ => 0,
        }
    }

    /// The message in place of the notes, when there are none to edit.
    pub fn message(self) -> Option<&'static str> {
        match self {
            Shown::Empty => Some("Select a MIDI region to edit its notes"),
            Shown::Folder(..) => Some("This is a take folder: flatten it to edit its notes"),
            _ => None,
        }
    }
}

/// The editors of the panel.
pub const TABS: [&str; 5] = [
    "Piano Roll",
    "Score",
    "Step Sequencer",
    "Drummer Editor",
    "Smart Tempo",
];

/// What the panel shows now.
pub fn shown(p: &Project, s: &ViewState) -> Shown {
    let Some((t, r)) = target_region(p, s) else {
        return Shown::Empty;
    };
    let region = &p.tracks[t].regions[r];
    if let Some(g) = &region.generated {
        let drummer = matches!(g.source, Generator::Drummer(_));
        return Shown::Steps {
            at: (t, r),
            drummer,
        };
    }
    if region.folder.is_some() {
        Shown::Folder(t, r)
    } else if s.score_tab {
        Shown::Score(t, r)
    } else {
        Shown::Notes(t, r)
    }
}

/// The region the notes are of, as the Piano Roll reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    /// Where the region starts in the song, in beats.
    pub origin: f64,
    /// The bar and beat length where the region starts (the grid draws every bar on its own).
    pub beats_per_bar: f64,
    pub beat_unit: f64,
    pub len_beats: f32,
    pub start_bar: f32,
    pub name: String,
    pub track_name: String,
    /// The bright colour of the region's strip and ruler.
    pub color: Rgb,
    /// The playhead in beats from the region's start.
    pub position: f64,
}

impl Region {
    pub fn new(p: &Project, (t, r): (usize, usize)) -> Self {
        let region = &p.tracks[t].regions[r];
        let origin = p.region_start_beats(region);
        Self {
            origin,
            beats_per_bar: p.bar_len_at(origin),
            beat_unit: p.beat_unit_at(origin),
            len_beats: p.region_len_beats(region) as f32,
            start_bar: region.start_bar,
            name: region.name.clone(),
            track_name: p.tracks[t].name.clone(),
            color: bar_color(p.tracks[t].color),
            position: p.position_beats - origin,
        }
    }

    /// The bars that start between `from` and `to` (beats from the region's start), as (beats
    /// from the region's start, 0-based bar number).
    pub fn bar_starts(&self, p: &Project, from: f32, to: f32) -> Vec<(f64, u32)> {
        let (a, b) = (self.origin + from as f64, self.origin + to as f64);
        p.bars_in(a, b)
            .into_iter()
            .map(|b| (b.start - self.origin, b.bar0))
            .filter(|(rel, _)| *rel >= from as f64 - 1e-9)
            .collect()
    }

    /// Whether the ruler numbers the bar `bar0`: every bar when they are wide, else every
    /// second, fourth and so on, counted from the region's first.
    pub fn labels_bar(&self, bar0: u32, beat_px: f32) -> bool {
        let every = [1i32, 2, 4, 8, 16]
            .into_iter()
            .find(|n| *n as f32 * self.beats_per_bar as f32 * beat_px >= 36.0)
            .unwrap_or(32);
        (bar0 as i32 - (self.start_bar as i32 - 1)) % every == 0
    }
}

/// The bright bar colour Logic gives a region in the editor (a yellow track: 253, 197, 0).
pub fn bar_color(c: Rgb) -> Rgb {
    let max = c.0.max(c.1).max(c.2).max(1) as f32;
    let s = |v: u8| v as f32 * 253.0 / max;
    let (r, g, b) = (s(c.0), s(c.1), s(c.2));
    let lum = 0.3 * r + 0.59 * g + 0.11 * b;
    let k = |v: f32| (lum + (v - lum) * 1.3).clamp(0.0, 253.0) as u8;
    Rgb(k(r), k(g), k(b))
}

pub fn is_black(pitch: i32) -> bool {
    matches!(pitch.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}

/// Logic octave naming: pitch 60 is C3.
pub fn c_label(pitch: i32) -> String {
    format!("C{}", pitch / 12 - 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Track, TrackKind};

    #[test]
    fn the_region_decides_the_editor_and_the_score_tab_the_score() {
        let mut p = Project::empty();
        let mut s = ViewState::new();
        assert_eq!(shown(&p, &s), Shown::Empty);
        p.tracks = vec![Track::new("Keys", TrackKind::Instrument)];
        p.selected_track = 0;
        p.add_midi_region(0, 1.0, 2.0).expect("a region");
        assert_eq!(shown(&p, &s), Shown::Notes(0, 0));
        assert_eq!(shown(&p, &s).tab(), 0);
        s.score_tab = true;
        assert_eq!(shown(&p, &s), Shown::Score(0, 0));
        assert_eq!((shown(&p, &s).tab(), shown(&p, &s).ordinary()), (1, true));
        assert_eq!(
            Shown::Folder(0, 0).message(),
            Some("This is a take folder: flatten it to edit its notes")
        );
    }

    #[test]
    fn the_keys_are_named_as_logic_names_them() {
        assert_eq!(c_label(60), "C3");
        assert!(is_black(61) && !is_black(64));
        assert_eq!(bar_color(Rgb(100, 100, 100)), Rgb(253, 253, 253));
    }
}

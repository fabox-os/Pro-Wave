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
use crate::i18n::tr;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use crate::model::Project;
use crate::rgb::Rgb;
use crate::tracks_area::TracksView;
use prowave_document::arrangement::{self as arr, Section, MAX_BAR};

/// The width of the handle at a section's right edge, in points.
pub const EDGE: f32 = 6.0;
/// The longest name a section can be given.
pub const MAX_NAME: usize = 64;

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

/// What letting go of a dragged section does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Drop {
    /// Insert it before what is at this bar now.
    Move(u32),
    /// Insert a copy before what is at this bar now.
    Copy(u32),
    Swap(usize),
}

/// What a menu or a double click asked for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Rename(usize),
    Name(usize, &'static str),
    Color(usize, Rgb),
    Duplicate(usize),
    /// Removes the section's regions.
    Clear(usize),
    Delete(usize),
}

/// Whether the section block from `x0` to `x1` is held by its right edge at `x`.
pub fn on_edge(x0: f32, x1: f32, x: f32) -> bool {
    x >= x1 - EDGE.min((x1 - x0) / 3.0)
}

/// What dropping section `i`, grabbed `grab` bars into it, does with the pointer at bar `at`.
pub fn drop_at(sections: &[Section], i: usize, at: f64, grab: f64, copy: bool) -> Option<Drop> {
    let own = sections.get(i)?;
    let over = sections
        .iter()
        .position(|s| f64::from(s.start_bar) <= at && at < f64::from(s.end_bar()));
    if over == Some(i) {
        return None;
    }
    if let Some(j) = over {
        let s = &sections[j];
        let part = (at - f64::from(s.start_bar)) / f64::from(s.len_bars);
        return Some(match (copy, part) {
            (true, p) if p < 0.5 => Drop::Copy(s.start_bar),
            (true, _) => Drop::Copy(s.end_bar()),
            (false, p) if p < 0.25 => Drop::Move(s.start_bar),
            (false, p) if p > 0.75 => Drop::Move(s.end_bar()),
            (false, _) => Drop::Swap(j),
        });
    }
    // In free space: it starts where its outline is.
    let start = (at - grab).round().clamp(0.0, f64::from(MAX_BAR - 1)) as u32;
    if start == own.start_bar {
        return None;
    }
    // A start inside a section means before that section.
    let clear = |bar: u32| {
        sections
            .iter()
            .find(|s| s.start_bar < bar && bar < s.end_bar())
            .map_or(bar, |s| s.start_bar)
    };
    Some(if copy {
        Drop::Copy(clear(start))
    } else if start > own.start_bar {
        // Its own bars go from before it, so it lands on `start`.
        Drop::Move(start + own.len_bars)
    } else {
        Drop::Move(clear(start))
    })
}

/// Drops section `i`. Returns where the section (or its copy) is now.
pub fn apply_drop(p: &mut Project, i: usize, drop: Drop) -> Option<usize> {
    let name = p.arrangement.get(i)?.name.clone();
    let color = p.arrangement[i].color;
    let to = match drop {
        Drop::Move(to) => {
            let s = &p.arrangement[i];
            let lands = if to > s.start_bar {
                to.saturating_sub(s.len_bars)
            } else {
                to
            };
            arr::move_section(p, i, to).then_some(lands)
        }
        Drop::Copy(to) => arr::copy_section(p, i, to).then_some(to),
        Drop::Swap(j) => {
            let to = p.arrangement.get(j)?.start_bar;
            let (from, len) = (p.arrangement[i].start_bar, p.arrangement[j].len_bars);
            // Moving right, the two lengths change which bar it lands on.
            let lands = if to > from {
                (to + len).saturating_sub(p.arrangement[i].len_bars)
            } else {
                to
            };
            arr::swap_sections(p, i, j).then_some(lands)
        }
    }?;
    p.arrangement
        .iter()
        .position(|s| s.start_bar == to && s.name == name && s.color == color)
}

/// The names offered for a section.
pub fn names() -> [&'static str; 7] {
    [
        tr("Intro"),
        tr("Verse"),
        tr("Pre-Chorus"),
        tr("Chorus"),
        tr("Bridge"),
        tr("Solo"),
        tr("Outro"),
    ]
}

/// The name of the next new section: an intro, then verses and choruses in turn.
pub fn next_name(p: &Project) -> &'static str {
    match p.arrangement.last() {
        None => tr("Intro"),
        Some(s) if s.name == tr("Verse") => tr("Chorus"),
        Some(_) => tr("Verse"),
    }
}

impl ArrangementTrack {
    /// Forgets a selection the project no longer has.
    pub fn prune(&mut self, p: &Project) {
        if self.selected.is_some_and(|i| i >= p.arrangement.len()) {
            self.selected = None;
        }
    }

    /// Adds a section of eight bars, after the last one or at `bar`, and selects it.
    pub fn add(&mut self, p: &mut Project, bar: Option<u32>) {
        let name = next_name(p);
        self.selected = p.add_section(bar, name);
    }

    /// A drag of section `i` begins with the pointer at bar `at`, on its right edge when
    /// `resize`.
    pub fn drag_begins(&mut self, p: &Project, i: usize, at: f64, resize: bool) {
        self.renaming = None;
        if let Some(sec) = p.arrangement.get(i) {
            self.selected = Some(i);
            self.drag = Some(Drag {
                section: i,
                resize,
                grab: at - f64::from(sec.start_bar),
            });
        }
    }

    /// The pointer of the drag under way is at bar `at`, copying when `copy`: a held edge
    /// resizes at once; otherwise returns what letting go there would do.
    pub fn drag_to(&self, p: &mut Project, at: f64, copy: bool) -> Option<Drop> {
        let d = self.drag?;
        let start = p.arrangement.get(d.section)?.start_bar;
        if d.resize {
            let end = at.round().max(0.0) as u32;
            p.resize_section(d.section, end.saturating_sub(start));
            return None;
        }
        drop_at(&p.arrangement, d.section, at, d.grab, copy)
    }

    /// The drag was let go, dropping as [`ArrangementTrack::drag_to`] said.
    pub fn drag_ends(&mut self, p: &mut Project, drop: Option<Drop>) {
        if let (Some(d), Some(drop)) = (self.drag.take(), drop) {
            self.selected = apply_drop(p, d.section, drop);
        }
    }

    /// Carries out a choice about a section.
    pub fn run(&mut self, p: &mut Project, tracks: &mut TracksView, action: Action) {
        match action {
            Action::Rename(i) => {
                self.selected = Some(i);
                self.renaming = p.arrangement.get(i).map(|s| (i, s.name.clone()));
            }
            Action::Name(i, name) => {
                if let Some(s) = p.arrangement.get_mut(i) {
                    s.name = name.to_string();
                }
            }
            Action::Color(i, color) => {
                if let Some(s) = p.arrangement.get_mut(i) {
                    s.color = color;
                }
            }
            Action::Duplicate(i) => {
                if let Some(end) = p.arrangement.get(i).map(Section::end_bar) {
                    self.selected = apply_drop(p, i, Drop::Copy(end));
                }
            }
            Action::Clear(i) => {
                arr::clear_section(p, i);
                tracks.clear_selection();
            }
            Action::Delete(i) => {
                arr::delete_section(p, i);
                self.selected = None;
                tracks.clear_selection();
            }
        }
    }

    /// What the Delete key does with the selected section: its regions first, then itself.
    pub fn delete_key(&mut self, p: &mut Project, tracks: &mut TracksView) -> bool {
        let Some(i) = self.selected else {
            return false;
        };
        let action = if arr::has_regions(p, i) {
            Action::Clear(i)
        } else {
            Action::Delete(i)
        };
        self.run(p, tracks, action);
        true
    }

    /// Takes the name typed in the rename field, unless it is empty.
    pub fn take_name(&mut self, p: &mut Project, name: &str) {
        if let Some((i, _)) = self.renaming.take() {
            if let Some(s) = p.arrangement.get_mut(i).filter(|_| !name.trim().is_empty()) {
                s.name = name.trim().to_string();
            }
        }
    }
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn three() -> Project {
        let mut p = Project::empty();
        for (i, name) in ["A", "B", "C"].into_iter().enumerate() {
            p.add_section(Some(i as u32 * 8), name).unwrap();
        }
        p
    }

    fn names_of(p: &Project) -> String {
        p.arrangement
            .iter()
            .map(|s| format!("{}@{} ", s.name, s.start_bar))
            .collect()
    }

    #[test]
    fn dropping_on_the_middle_swaps_on_an_edge_inserts() {
        let p = three();
        let at = |bar, copy| drop_at(&p.arrangement, 0, bar, 1.0, copy);
        assert_eq!(at(3.0, false), None, "onto itself");
        assert_eq!(at(12.0, false), Some(Drop::Swap(1)));
        assert_eq!(at(17.0, false), Some(Drop::Move(16)));
        assert_eq!(at(23.0, false), Some(Drop::Move(24)));
        assert_eq!(at(17.0, true), Some(Drop::Copy(16)));
        assert_eq!(at(21.0, true), Some(Drop::Copy(24)));
        assert_eq!(at(33.0, false), Some(Drop::Move(40)), "lands on bar 32");
        assert_eq!(at(33.0, true), Some(Drop::Copy(32)));
    }

    #[test]
    fn a_dropped_section_stays_selected_where_it_lands() {
        let mut p = three();
        assert_eq!(apply_drop(&mut p, 0, Drop::Move(24)), Some(2));
        assert_eq!(names_of(&p), "B@0 C@8 A@16 ");
        let mut p = three();
        assert_eq!(apply_drop(&mut p, 0, Drop::Swap(2)), Some(2));
        assert_eq!(names_of(&p), "C@0 B@8 A@16 ");
        let mut p = three();
        assert_eq!(apply_drop(&mut p, 0, Drop::Move(40)), Some(2));
        assert_eq!(names_of(&p), "B@0 C@8 A@32 ");
        let mut p = three();
        assert_eq!(apply_drop(&mut p, 2, Drop::Copy(0)), Some(0));
        assert_eq!(names_of(&p), "C@0 A@8 B@16 C@24 ");
    }

    #[test]
    fn new_sections_are_named_in_turn() {
        let mut p = Project::empty();
        for want in ["Intro", "Verse", "Chorus", "Verse"] {
            assert_eq!(next_name(&p), tr(want));
            let name = next_name(&p);
            p.add_section(None, name).unwrap();
        }
    }
}

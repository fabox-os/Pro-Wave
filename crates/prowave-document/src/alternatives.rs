//! Project alternatives (Logic's File > Alternatives): several versions of one project, saved in
//! one file. The one on screen is the `Project` itself; the others are kept as they were left.
//! The first is the main one, which cannot be deleted.
//!
//! The windows and menu entries are in `alternatives_ui`; reading and writing is in
//! `project_io`.
use crate::i18n::tr;
use crate::model::Project;
use std::sync::Arc;

/// More alternatives than this are neither made nor read from a file.
pub const MAX_ALTERNATIVES: usize = 32;

#[derive(Clone)]
pub struct Slot {
    pub name: String,
    /// The alternative as it was left; `None` for the one being edited.
    pub stored: Option<Arc<Project>>,
}

/// The alternatives of a project, in the order they were made. Empty for a project that has
/// only its main one.
#[derive(Clone, Default)]
pub struct Alternatives {
    pub slots: Vec<Slot>,
}

impl Alternatives {
    /// The alternatives read from a file: exactly one is the one being edited.
    pub fn from_slots(mut slots: Vec<Slot>) -> Self {
        let mut current = false;
        slots.retain(|s| s.stored.is_some() || !std::mem::replace(&mut current, true));
        slots.truncate(MAX_ALTERNATIVES);
        if !slots.is_empty() && slots.iter().all(|s| s.stored.is_some()) {
            // A file that does not say which one it holds: it is one more.
            slots.truncate(MAX_ALTERNATIVES - 1);
            slots.push(Slot {
                name: main_name(),
                stored: None,
            });
        }
        if slots.len() < 2 {
            slots.clear();
        }
        Self { slots }
    }

    /// The position of the one being edited.
    pub fn current(&self) -> usize {
        self.slots
            .iter()
            .position(|s| s.stored.is_none())
            .unwrap_or(0)
    }

    pub fn len(&self) -> usize {
        self.slots.len().max(1)
    }

    /// Never: a project always has the version being edited.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// The names, in order.
    pub fn names(&self) -> Vec<String> {
        if self.slots.is_empty() {
            vec![main_name()]
        } else {
            self.slots.iter().map(|s| s.name.clone()).collect()
        }
    }
}

pub fn main_name() -> String {
    tr("Main").to_string()
}

/// A name no alternative has: "Alternative 2", "Alternative 3"…
pub fn free_name(p: &Project) -> String {
    let names = p.alternatives.names();
    (names.len() + 1..)
        .map(|n| crate::i18n::trf("Alternative {}", &[&n]))
        .find(|name| !names.iter().any(|x| x == name))
        .unwrap_or_default()
}

/// Whether `name` is free for alternative `at` (`None`: a new one).
pub fn name_is_free(p: &Project, name: &str, at: Option<usize>) -> bool {
    let wanted = name.to_lowercase();
    !p.alternatives
        .names()
        .iter()
        .enumerate()
        .any(|(i, n)| Some(i) != at && n.to_lowercase() == wanted)
}

/// `p` as an alternative is kept: without the others, and without what is not an edit.
fn snapshot(p: &Project) -> Arc<Project> {
    let mut kept = p.clone();
    kept.alternatives = Alternatives::default();
    kept.playing = false;
    kept.recording = false;
    kept.counting_in = false;
    kept.position_beats = 0.0;
    kept.selected_track = 0;
    Arc::new(kept)
}

fn ensure_slots(p: &mut Project) {
    if p.alternatives.slots.is_empty() {
        p.alternatives.slots.push(Slot {
            name: main_name(),
            stored: None,
        });
    }
}

/// File > Alternatives > New Alternative: keeps the one on screen and goes on editing a copy of
/// it called `name`. False when the name is taken or there are too many.
pub fn create(p: &mut Project, name: &str) -> bool {
    if p.alternatives.len() >= MAX_ALTERNATIVES || !name_is_free(p, name, None) {
        return false;
    }
    ensure_slots(p);
    let kept = snapshot(p);
    let current = p.alternatives.current();
    if let Some(slot) = p.alternatives.slots.get_mut(current) {
        slot.stored = Some(kept);
    }
    p.alternatives.slots.push(Slot {
        name: name.to_string(),
        stored: None,
    });
    true
}

/// Puts alternative `to` on screen, keeping the one that was there. The playhead stays.
pub fn switch(p: &mut Project, to: usize) -> bool {
    let Some(next) = p.alternatives.slots.get(to).and_then(|s| s.stored.clone()) else {
        return false;
    };
    let kept = snapshot(p);
    let current = p.alternatives.current();
    let mut slots = std::mem::take(&mut p.alternatives.slots);
    if let Some(slot) = slots.get_mut(current) {
        slot.stored = Some(kept);
    }
    if let Some(slot) = slots.get_mut(to) {
        slot.stored = None;
    }
    let name = std::mem::take(&mut p.name);
    let (position, song_rev) = (p.position_beats, p.song_rev.wrapping_add(1));
    *p = Arc::unwrap_or_clone(next);
    p.name = name;
    p.position_beats = position;
    p.song_rev = song_rev;
    p.alternatives.slots = slots;
    true
}

pub fn rename(p: &mut Project, at: usize, name: &str) -> bool {
    if !name_is_free(p, name, Some(at)) {
        return false;
    }
    // The main alternative of a project with no other has no slot to hold a name.
    let Some(slot) = p.alternatives.slots.get_mut(at) else {
        return false;
    };
    slot.name = name.to_string();
    true
}

/// Deletes alternative `at`, which is not the main one. When it is the one on screen, the main
/// one takes its place.
pub fn delete(p: &mut Project, at: usize) -> bool {
    if at == 0 || at >= p.alternatives.slots.len() {
        return false;
    }
    if at == p.alternatives.current() && !switch(p, 0) {
        return false;
    }
    p.alternatives.slots.remove(at);
    if p.alternatives.slots.len() == 1 && p.alternatives.slots[0].name == main_name() {
        p.alternatives.slots.clear();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_alternative_keeps_its_own_edits() {
        let mut p = Project::demo();
        p.tempo = 100.0;
        assert!(create(&mut p, "Slow"));
        p.tempo = 60.0;
        assert_eq!(p.alternatives.current(), 1);
        p.position_beats = 7.0;
        let rev = p.song_rev;
        assert!(switch(&mut p, 0));
        assert_eq!((p.tempo, p.alternatives.current()), (100.0, 0));
        assert_eq!(p.position_beats, 7.0, "the playhead stays");
        assert_ne!(p.song_rev, rev, "the engine rebuilds its song");
        p.tempo = 130.0;
        assert!(switch(&mut p, 1));
        assert_eq!(p.tempo, 60.0);
        assert!(switch(&mut p, 0));
        assert_eq!(p.tempo, 130.0);
        assert!(!switch(&mut p, 0), "already on screen");
        assert!(!switch(&mut p, 9));
    }

    #[test]
    fn names_are_unique_and_the_main_one_stays() {
        let mut p = Project::demo();
        assert!(!delete(&mut p, 0));
        assert!(!create(&mut p, "main"), "case does not tell two apart");
        assert!(create(&mut p, "B"));
        assert!(!create(&mut p, "b"));
        assert!(!rename(&mut p, 0, "B"));
        assert!(rename(&mut p, 1, "b"), "its own name");
        assert!(!delete(&mut p, 0), "not the main one");
        assert_eq!(free_name(&p), "Alternative 3");
    }

    #[test]
    fn deleting_the_one_on_screen_shows_the_main_one() {
        let mut p = Project::demo();
        p.tempo = 100.0;
        create(&mut p, "B");
        p.tempo = 90.0;
        create(&mut p, "C");
        assert!(delete(&mut p, 2));
        assert_eq!((p.tempo, p.alternatives.current()), (100.0, 0));
        assert_eq!(p.alternatives.names(), ["Main", "B"]);
        assert!(delete(&mut p, 1));
        assert!(p.alternatives.slots.is_empty());
        assert_eq!(p.alternatives.names(), ["Main"]);
    }

    #[test]
    fn there_is_a_limit() {
        let mut p = Project::demo();
        for n in 1..MAX_ALTERNATIVES {
            assert!(create(&mut p, &n.to_string()), "{n}");
        }
        assert!(!create(&mut p, "one more"));
    }

    #[test]
    fn a_file_with_a_strange_list_still_has_one_current_alternative() {
        let kept = Some(Arc::new(Project::demo()));
        let slot = |name: &str, stored| Slot {
            name: name.into(),
            stored,
        };
        let two = Alternatives::from_slots(vec![
            slot("a", None),
            slot("b", None),
            slot("c", kept.clone()),
        ]);
        assert_eq!(two.names(), ["a", "c"]);
        assert_eq!(two.current(), 0);
        let none = Alternatives::from_slots(vec![slot("a", kept.clone())]);
        assert_eq!((none.len(), none.current()), (2, 1));
        assert!(Alternatives::from_slots(vec![slot("a", None)])
            .slots
            .is_empty());
    }
}

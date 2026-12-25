//! Hidden tracks (Hide/Show Selected Tracks, Hide View, Hide Group) and track alternatives:
//! versions of a track's regions, of which the track plays one.
use super::{MixGroup, Project, TrackAlternative, TrackKind, MAX_GROUPS};

/// The most versions a track keeps.
pub const MAX_TRACK_ALTERNATIVES: usize = 32;
/// The most groups that can be hidden from view (one bit each).
const HIDEABLE_GROUPS: usize = 32;

impl Project {
    /// Makes a mix group named `name` (with every attribute on) and returns its index, or
    /// `None` at the limit.
    pub fn add_group(&mut self, name: &str) -> Option<usize> {
        if self.groups.len() >= MAX_GROUPS {
            return None;
        }
        self.groups.push(MixGroup::new(name));
        Some(self.groups.len() - 1)
    }

    /// Puts track `i` in group `g` (or in none). Folders and VCA tracks have no strip to group.
    pub fn assign_group(&mut self, i: usize, g: Option<usize>) -> bool {
        let valid = g.is_none_or(|g| g < self.groups.len());
        match self.tracks.get_mut(i) {
            Some(t) if valid && !matches!(t.kind, TrackKind::Folder | TrackKind::Vca) => {
                let changed = t.group != g;
                t.group = g;
                changed
            }
            _ => false,
        }
    }

    fn hidden_itself(&self, i: usize) -> bool {
        let t = &self.tracks[i];
        (self.extras.hide_view && t.extra.hidden)
            || t.group
                .is_some_and(|g| g < HIDEABLE_GROUPS && self.extras.hidden_groups & (1 << g) != 0)
    }

    /// Whether track `i` is kept off the screen by Hide View or a hidden group, or because it
    /// lies inside a stack that is.
    pub fn hidden_by_view(&self, i: usize) -> bool {
        let mut level = self.tracks[i].indent;
        if self.hidden_itself(i) {
            return true;
        }
        for j in (0..i).rev() {
            if self.tracks[j].indent < level {
                if self.hidden_itself(j) {
                    return true;
                }
                level = self.tracks[j].indent;
            }
        }
        false
    }

    /// Whether track `i` takes no row in the Tracks area.
    pub fn row_hidden(&self, i: usize) -> bool {
        self.hidden_by_fold(i) || self.hidden_by_view(i)
    }

    /// Hide/Show Group: group `g`'s tracks leave the screen, or come back. False when there is
    /// no such group.
    pub fn toggle_hidden_group(&mut self, g: usize) -> bool {
        if g >= self.groups.len().min(HIDEABLE_GROUPS) {
            return false;
        }
        self.extras.hidden_groups ^= 1 << g;
        true
    }

    /// The name of the version of track `i` on show.
    pub fn alternative_name(&self, i: usize) -> String {
        match self.tracks.get(i) {
            Some(t) if !t.extra.alternative_name.is_empty() => t.extra.alternative_name.clone(),
            _ => "A".into(),
        }
    }

    /// The first letter (then number) no version of track `i` has.
    fn free_alternative_name(&self, i: usize) -> String {
        let shown = self.alternative_name(i);
        let taken = |n: &str| {
            shown == n
                || self.tracks[i]
                    .extra
                    .alternatives
                    .iter()
                    .any(|a| a.name == n)
        };
        ('A'..='Z')
            .map(String::from)
            .chain((27..).map(|n: u32| n.to_string()))
            .find(|n| !taken(n))
            .unwrap_or_default()
    }

    /// New (or Duplicate) Track Alternative: the track's regions are kept as a version and it
    /// gets a new one, empty or a copy. False for a track without regions of its own.
    pub fn new_alternative(&mut self, i: usize, duplicate: bool) -> bool {
        if !self.tracks.get(i).is_some_and(|t| {
            t.kind.has_regions() && t.extra.alternatives.len() < MAX_TRACK_ALTERNATIVES
        }) {
            return false;
        }
        let next = self.free_alternative_name(i);
        let name = self.alternative_name(i);
        let t = &mut self.tracks[i];
        let regions = if duplicate {
            t.regions.clone()
        } else {
            std::mem::take(&mut t.regions)
        };
        t.extra
            .alternatives
            .push(TrackAlternative { name, regions });
        t.extra.alternative_name = next;
        self.song_rev = self.song_rev.wrapping_add(1);
        true
    }

    /// Shows inactive version `k` of track `i`; the one on show joins the others at the end.
    pub fn activate_alternative(&mut self, i: usize, k: usize) -> bool {
        let name = self.alternative_name(i);
        let Some(t) = self.tracks.get_mut(i) else {
            return false;
        };
        if k >= t.extra.alternatives.len() {
            return false;
        }
        let next = t.extra.alternatives.remove(k);
        let regions = std::mem::replace(&mut t.regions, next.regions);
        t.extra
            .alternatives
            .push(TrackAlternative { name, regions });
        t.extra.alternative_name = next.name;
        self.song_rev = self.song_rev.wrapping_add(1);
        true
    }

    /// Activate Next (or Previous) Track Alternative: the versions turn like a ring.
    pub fn step_alternative(&mut self, i: usize, forward: bool) -> bool {
        if forward {
            return self.activate_alternative(i, 0);
        }
        let Some(n) = self.tracks.get(i).map(|t| t.extra.alternatives.len()) else {
            return false;
        };
        if n == 0 || !self.activate_alternative(i, n - 1) {
            return false;
        }
        // The one that was on show goes to the front, so that going forward brings it back.
        let others = &mut self.tracks[i].extra.alternatives;
        others.rotate_right(1);
        true
    }

    /// Delete Inactive Track Alternatives.
    pub fn delete_inactive_alternatives(&mut self, i: usize) -> bool {
        let Some(t) = self.tracks.get_mut(i) else {
            return false;
        };
        let had = !t.extra.alternatives.is_empty();
        t.extra.alternatives.clear();
        t.extra.show_alternatives = false;
        had
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn alternatives_swap_what_the_track_plays_and_turn_like_a_ring() {
        let mut p = Project::demo();
        let first = p.tracks[1].regions.len();
        assert!(first > 0);
        assert!(p.new_alternative(1, false));
        assert!(p.tracks[1].regions.is_empty(), "a new version is empty");
        assert_eq!(p.alternative_name(1), "B");
        assert!(p.new_alternative(1, true));
        assert_eq!(p.alternative_name(1), "C");
        p.add_midi_region(1, 1.0, 1.0).unwrap();

        assert!(p.step_alternative(1, true));
        assert_eq!(
            (p.alternative_name(1).as_str(), p.tracks[1].regions.len()),
            ("A", first)
        );
        assert!(p.step_alternative(1, true));
        assert_eq!(p.alternative_name(1), "B");
        assert!(p.step_alternative(1, false), "back");
        assert_eq!(p.alternative_name(1), "A");
        assert!(p.step_alternative(1, false));
        assert_eq!(
            (p.alternative_name(1).as_str(), p.tracks[1].regions.len()),
            ("C", 1)
        );

        assert!(p.delete_inactive_alternatives(1));
        assert!(!p.step_alternative(1, true), "nothing to turn to");
        assert_eq!(p.tracks[1].regions.len(), 1);
    }

    #[test]
    fn hidden_tracks_and_groups_take_no_room_only_while_hidden() {
        let mut p = Project::demo();
        p.tracks[1].extra.hidden = true;
        assert!(!p.row_hidden(1), "Hide View is off");
        p.extras.hide_view = true;
        assert!(p.row_hidden(1) && !p.row_hidden(0));
        let g = p.add_group("Drums").unwrap();
        p.assign_group(0, Some(g));
        assert!(!p.toggle_hidden_group(1), "no second group");
        assert!(p.toggle_hidden_group(0));
        assert!(p.row_hidden(0));
        assert!(p.toggle_hidden_group(0));
        assert!(!p.row_hidden(0));
    }
}

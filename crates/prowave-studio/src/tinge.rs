//! Tinge, region colours (View > Show Colors, and Color Regions by Track Color).
//!
//! The Colors window holds the 32 colours of Assign Track Color. A click on a colour gives it to
//! the selected regions, or, with no region selected, to the selected track. A region with its
//! own colour keeps it when its track's colour changes; Color Regions by Track Color takes it
//! away again. The window stays open while you work, and each click changes the project in one
//! go, so each is one undo step. The colour is saved with the region in the project file.
pub use crate::model::Project;
use crate::ViewState;

/// The regions the window colours: the selected regions that are there.
pub fn targets(p: &Project, s: &ViewState) -> Vec<(usize, usize)> {
    s.tracks
        .selection()
        .into_iter()
        .filter(|&(t, r)| p.tracks.get(t).is_some_and(|tr| r < tr.regions.len()))
        .collect()
}

/// Whether Color Regions by Track Color has something to do: a selected region with its own
/// colour.
pub fn can_reset(p: &Project, s: &ViewState) -> bool {
    targets(p, s)
        .into_iter()
        .any(|(t, r)| p.tracks[t].regions[r].params.color.is_some())
}

/// Color Regions by Track Color: the selected regions take their track's colour again.
pub fn color_by_track(p: &mut Project, s: &ViewState) {
    for (t, r) in targets(p, s) {
        p.tracks[t].regions[r].params.color = None;
    }
}

//! Tinge, region colours (View > Show Colors, and Color Regions by Track Color).
//!
//! The Colors window holds the 32 colours of Assign Track Color. A click on a colour gives it to
//! the selected regions, or, with no region selected, to the selected track. A region with its
//! own colour keeps it when its track's colour changes; Color Regions by Track Color takes it
//! away again. The window stays open while you work, and each click changes the project in one
//! go, so each is one undo step. The colour is saved with the region in the project file.
pub use crate::model::Project;
use crate::rgb::Rgb;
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

/// The colour the window marks as current: that of the first selected region (its own, or its
/// track's), or the selected track's.
pub fn current(p: &Project, s: &ViewState) -> Option<Rgb> {
    match targets(p, s).first() {
        Some(&(t, r)) => {
            let track = &p.tracks[t];
            Some(track.regions[r].params.color.unwrap_or(track.color))
        }
        None => p.tracks.get(p.selected_track).map(|t| t.color),
    }
}

/// A colour picked in the window: the selected regions take it, or, with none selected, the
/// selected track. Returns whether anything changed.
pub fn give_color(p: &mut Project, s: &ViewState, color: Rgb) -> bool {
    let regions = targets(p, s);
    if regions.is_empty() {
        let Some(t) = p.tracks.get_mut(p.selected_track) else {
            return false;
        };
        let changed = t.color != color;
        t.color = color;
        return changed;
    }
    let mut changed = false;
    for (t, r) in regions {
        let params = &mut p.tracks[t].regions[r].params;
        changed |= params.color != Some(color);
        params.color = Some(color);
    }
    changed
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

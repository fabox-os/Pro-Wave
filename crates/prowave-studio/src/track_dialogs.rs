//! The Track menu's windows (Logic Pro: Track > Rename Track, Assign Track Color, Assign Track
//! Icon, and Configure Track Header in the Tracks area's View menu).
//!
//! Each one changes the track or the header display at once and closes; Cancel and the window's
//! close button change nothing.
pub use crate::model::Project;

/// A window of the Track menu, and the track it is about (by index).
#[derive(Clone, Debug, PartialEq)]
pub enum TrackDialog {
    Rename { track: usize, name: String },
    Color { track: usize },
    Icon { track: usize },
    Header,
}

/// The track a dialog is about, if it is about one.
impl TrackDialog {
    pub fn track(&self) -> Option<usize> {
        match self {
            TrackDialog::Rename { track, .. }
            | TrackDialog::Color { track }
            | TrackDialog::Icon { track } => Some(*track),
            TrackDialog::Header => None,
        }
    }
}

/// The longest name Rename Track accepts, in characters.
pub const MAX_TRACK_NAME: usize = 64;

/// Track > Rename Track: the name without its surrounding spaces, at most [`MAX_TRACK_NAME`]
/// characters. An empty name, or a track that is not there, changes nothing (`false`).
pub fn rename_track(p: &mut Project, track: usize, name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() || track >= p.tracks.len() {
        return false;
    }
    p.tracks[track].name = name.chars().take(MAX_TRACK_NAME).collect();
    true
}

/// The dialog a Track menu entry opens for the selected track, if it opens one.
pub fn open_for(label: &str, p: &Project) -> Option<TrackDialog> {
    let t = p.selected_track;
    let name = || p.tracks.get(t).map(|tr| tr.name.clone());
    match label {
        "Rename Track" => Some(TrackDialog::Rename {
            track: t,
            name: name()?,
        }),
        "Assign Track Color…" => (t < p.tracks.len()).then_some(TrackDialog::Color { track: t }),
        "Assign Track Icon…" => (t < p.tracks.len()).then_some(TrackDialog::Icon { track: t }),
        "Configure Track Header…" => Some(TrackDialog::Header),
        _ => None,
    }
}

/// The button above the track headers: the selected track again, below itself and in its VCA.
/// A drum kit's stack is copied whole.
pub fn duplicate_selected_track(p: &mut Project) {
    if p.duplicate_drum_stack(p.selected_track, true) {
        return;
    }
    let Some(track) = p.tracks.get(p.selected_track).cloned() else {
        return;
    };
    let copy = p.selected_track + 1;
    p.tracks.insert(copy, track.without_pad());
    p.vca_inserted(copy);
    // The shift also moved the copy's own entry.
    p.tracks[copy].vca = p.tracks[p.selected_track].vca;
    p.selected_track = copy;
    p.song_rev += 1;
}

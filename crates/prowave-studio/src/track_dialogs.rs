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

//! The Track menu's windows (Logic Pro: Track > Rename Track, Assign Track Color, Assign Track
//! Icon, and Configure Track Header in the Tracks area's View menu).
//!
//! Each one changes the track or the header display at once and closes; Cancel and the window's
//! close button change nothing.
use crate::i18n::tr;
use crate::model::HeaderPart;
pub use crate::model::Project;
use crate::rgb::Rgb;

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

/// The colour swatches of Assign Track Color.
pub const TRACK_COLORS: [Rgb; 32] = [
    Rgb(0x4e, 0xb0, 0x4a),
    Rgb(0x3f, 0x5f, 0xc0),
    Rgb(0xd9, 0xaa, 0x2a),
    Rgb(0x7a, 0x4f, 0xc0),
    Rgb(0xc0, 0x3f, 0x3f),
    Rgb(0xe0, 0x7a, 0x2a),
    Rgb(0x2a, 0xb0, 0xb0),
    Rgb(0xd0, 0x5a, 0x9a),
    Rgb(0x8a, 0xc0, 0x3f),
    Rgb(0x3f, 0x9a, 0xe0),
    Rgb(0xa0, 0x6a, 0x3a),
    Rgb(0x9a, 0x9a, 0x9a),
    Rgb(0xe0, 0xe0, 0x6a),
    Rgb(0x6a, 0x3a, 0x80),
    Rgb(0x4a, 0x4a, 0x4a),
    Rgb(0xf0, 0xa0, 0xb0),
    // Darker, softer and paler shades, so a project with many tracks and clips can use a
    // colour for each family of sounds (issue #118).
    Rgb(0x2e, 0x7d, 0x4f),
    Rgb(0x27, 0x40, 0x8b),
    Rgb(0xb8, 0x86, 0x0b),
    Rgb(0x4b, 0x3f, 0xa0),
    Rgb(0x8c, 0x2f, 0x39),
    Rgb(0xc2, 0x57, 0x1a),
    Rgb(0x1f, 0x7a, 0x7a),
    Rgb(0xb0, 0x30, 0x7a),
    Rgb(0xb5, 0xd3, 0x34),
    Rgb(0x6c, 0xc4, 0xf0),
    Rgb(0xd2, 0xb4, 0x8c),
    Rgb(0x6b, 0x7f, 0x99),
    Rgb(0x8f, 0x4a, 0x9e),
    Rgb(0xf4, 0xb3, 0x93),
    Rgb(0x8f, 0xe3, 0xb9),
    Rgb(0xb9, 0xa7, 0xf0),
];

/// The name of a header part in Configure Track Header. The texts are literal `tr` calls so the
/// translation test finds them.
pub fn part_label(part: HeaderPart) -> &'static str {
    match part {
        HeaderPart::Number => tr("Track Number"),
        HeaderPart::Icon => tr("Track Icon"),
        HeaderPart::Name => tr("Track Name"),
        HeaderPart::Buttons => tr("Mute, Solo, Record and Monitor"),
        HeaderPart::Volume => tr("Volume Slider and Meter"),
        HeaderPart::Pan => tr("Pan Knob"),
    }
}

/// Configure Track Header: shows or hides one part of every track header.
pub fn set_header_part(p: &mut Project, part: HeaderPart, shown: bool) {
    p.header_hidden.retain(|h| *h != part);
    if !shown {
        p.header_hidden.push(part);
    }
}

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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

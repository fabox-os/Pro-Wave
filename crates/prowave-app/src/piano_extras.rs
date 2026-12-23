//! The interface of [`prowave_studio::piano_extras`].
pub(crate) use prowave_studio::piano_extras::*;

use crate::i18n::tr;
use crate::model::Track;
use prowave_instruments::{orchestra, Kind};

/// The rates Note Repeat offers: label and length in beats.
pub const REPEAT_RATES: [(&str, f32); 6] = [
    ("1/4 Note", 1.0),
    ("1/8 Note", 0.5),
    ("1/8 Triplet", 1.0 / 3.0),
    ("1/16 Note", 0.25),
    ("1/16 Triplet", 1.0 / 6.0),
    ("1/32 Note", 0.125),
];

/// The most Q-Flam either way.
pub const MOST_FLAM: f32 = 120.0;

/// The articulation names of the track's instrument, when it has an articulation set.
pub fn articulation_names(t: &Track) -> Option<&'static [&'static str]> {
    let family = match t.synth.as_ref()?.kind {
        Kind::Strings => orchestra::Family::Strings,
        Kind::Horns => orchestra::Family::Horns,
        _ => return None,
    };
    Some(orchestra::articulations(family))
}

/// The label of Articulation ID `id` on the track.
pub fn articulation_label(t: &Track, id: u8) -> String {
    if id == 0 {
        return tr("None").to_string();
    }
    let name = articulation_names(t).and_then(|n| n.get(usize::from(id) - 1));
    match name {
        Some(name) => format!("{id} {}", tr(name)),
        None => id.to_string(),
    }
}

/// The entries of the Articulation popup. Returns the ID picked.
pub fn articulation_menu(ui: &mut egui::Ui, t: &Track, current: Option<u8>) -> Option<u8> {
    let count = articulation_names(t).map_or(16, <[_]>::len) as u8;
    let mut picked = None;
    for id in 0..=count {
        if ui
            .selectable_label(current == Some(id), articulation_label(t, id))
            .clicked()
        {
            picked = Some(id);
            ui.close();
        }
    }
    picked
}

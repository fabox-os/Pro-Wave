//! The interface of [`prowave_studio::piano_extras`].
pub(crate) use prowave_studio::piano_extras::*;

use crate::model::Track;

/// The entries of the Articulation popup. Returns the ID picked.
pub fn articulation_menu(ui: &mut egui::Ui, t: &Track, current: Option<u8>) -> Option<u8> {
    let mut picked = None;
    for id in 0..=most_articulation(t) {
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

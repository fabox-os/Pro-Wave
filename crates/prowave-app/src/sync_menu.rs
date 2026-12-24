//! The interface of [`prowave_studio::sync_menu`].
use crate::model::Project;
use prowave_studio::sync_menu::{apply, Sub};

/// The menu's entries.
pub fn items(ui: &mut egui::Ui, p: &mut Project) {
    for sub in Sub::DISPLAY {
        submenu(ui, p, sub);
    }
    ui.separator();
    for sub in Sub::SYNC {
        submenu(ui, p, sub);
    }
}

/// One submenu; its MIDI ports are asked for only while it is open.
fn submenu(ui: &mut egui::Ui, p: &mut Project, sub: Sub) {
    ui.menu_button(sub.title(), |ui| {
        if let Some(pick) = crate::native_popup::lines(ui, &sub.items(p)) {
            apply(p, pick);
        }
    });
}

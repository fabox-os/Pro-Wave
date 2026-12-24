//! The interface of [`prowave_studio::quick_access`].
#[cfg(target_arch = "wasm32")]
pub(crate) use prowave_studio::quick_access::*;

use crate::i18n::tr;
use crate::model::Project;
use crate::UiState;
use prowave_studio::quick_access::moves_text;

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let q = &mut s.quick_access;
    if !q.open {
        return;
    }
    let mut open = true;
    egui::Window::new(tr("Automation Quick Access"))
        .id(egui::Id::unique("quick_access"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(q.controller_text());
            if q.learning {
                ui.label(tr("Move a knob or fader of your controller now."));
            }
            if let Some(text) = moves_text(p) {
                ui.weak(text);
            }
            ui.horizontal(|ui| {
                let text = if q.learning {
                    tr("Cancel")
                } else {
                    tr("Learn")
                };
                if ui.button(text).clicked() {
                    q.toggle_learn();
                }
                if ui
                    .add_enabled(q.learned.is_some(), egui::Button::new(tr("Forget")))
                    .clicked()
                {
                    q.forget();
                }
            });
        });
    if !open {
        q.close();
    }
}

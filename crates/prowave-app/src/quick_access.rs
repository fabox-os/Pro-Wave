//! The interface of [`prowave_studio::quick_access`].
#[cfg(target_arch = "wasm32")]
pub(crate) use prowave_studio::quick_access::*;

use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::UiState;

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
            ui.label(match q.learned {
                Some((channel, number)) => trf(
                    "Controller {} on channel {}",
                    &[&number, &(u16::from(channel) + 1)],
                ),
                None => tr("No controller is assigned.").to_string(),
            });
            if q.learning {
                ui.label(tr("Move a knob or fader of your controller now."));
            }
            if let Some(t) = p.tracks.get(p.selected_track) {
                let name = crate::automation::lane_label(t, t.auto.shown);
                ui.weak(trf("It moves: {} – {}", &[&t.name, &name]));
            }
            ui.horizontal(|ui| {
                let text = if q.learning {
                    tr("Cancel")
                } else {
                    tr("Learn")
                };
                if ui.button(text).clicked() {
                    q.learning = !q.learning;
                }
                if ui
                    .add_enabled(q.learned.is_some(), egui::Button::new(tr("Forget")))
                    .clicked()
                {
                    q.learned = None;
                    q.save();
                }
            });
        });
    if !open {
        q.open = false;
        q.learning = false;
    }
}

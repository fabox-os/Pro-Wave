//! The interface of [`prowave_studio::step_editor::library`].
pub(crate) use prowave_studio::step_editor::library::*;

use crate::i18n::tr;
use crate::pattern::PatternParams;
use crate::widgets::{TEXT, TEXT_DIM};
use egui::{Rect, Ui, UiBuilder};

/// The browser's list in `area`; returns the pattern clicked.
pub(crate) fn show(ui: &mut Ui, library: &mut Library, area: Rect) -> Option<PatternParams> {
    let mut chosen = None;
    let mut delete = None;
    let factory = factory();
    let saved = library.entries().to_vec();
    ui.painter_at(area)
        .rect_filled(area, 0.0, egui::Color32::from_gray(0x30));
    ui.scope_builder(UiBuilder::new().max_rect(area.shrink(6.0)), |ui| {
        ui.set_clip_rect(area);
        egui::ScrollArea::vertical()
            .id_salt("pattern_browser")
            .show(ui, |ui| {
                ui.colored_label(TEXT, tr("Factory Patterns"));
                for e in &factory {
                    if ui.selectable_label(false, &e.name).clicked() {
                        chosen = Some(e.pattern.clone());
                    }
                }
                for (title, templates) in [(tr("My Patterns"), false), (tr("My Templates"), true)] {
                    ui.add_space(6.0);
                    ui.colored_label(TEXT, title);
                    for e in saved.iter().filter(|e| e.is_template() == templates) {
                        let resp = ui.selectable_label(false, &e.name);
                        if resp.clicked() {
                            chosen = Some(e.pattern.clone());
                        }
                        crate::widgets::context_menu(&resp, |ui| {
                            if ui.button(tr("Delete")).clicked() {
                                delete = Some(e.name.clone());
                                ui.close();
                            }
                        });
                    }
                }
                if saved.is_empty() {
                    ui.colored_label(TEXT_DIM, tr("Nothing saved yet"));
                }
            });
    });
    if let Some(name) = delete {
        // The list is kept; a file that cannot be written keeps the entry next time.
        let _ = library.remove(&name);
    }
    chosen
}

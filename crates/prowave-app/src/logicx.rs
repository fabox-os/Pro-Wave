//! The Logic Pro Import window; the import itself is `prowave_document::logicx`.
use crate::i18n::{tr, trf};
pub(crate) use prowave_document::logicx::*;

/// Shows the Logic Pro Import window with `report` until it is closed.
pub fn show_report(ctx: &egui::Context, report: &mut Option<Report>) {
    let Some(shown) = report.clone() else {
        return;
    };
    let mut open = true;
    let mut close = false;
    egui::Window::new(tr("Logic Pro Import"))
        .id(egui::Id::unique("logicx_import_report"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(trf(
                "{} tracks imported, {} plug-ins with their settings, {} plug-ins not found on this computer, {} stock plug-ins not carried over",
                &[&shown.tracks, &shown.with_settings, &shown.missing.len(), &shown.stock.len()],
            ));
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| {
                    if !shown.missing.is_empty() {
                        ui.add_space(8.0);
                        ui.strong(tr("Not found on this computer"));
                        for (name, vendor) in &shown.missing {
                            ui.label(format!("{name} ({vendor})"));
                        }
                    }
                    if !shown.stock.is_empty() {
                        ui.add_space(8.0);
                        ui.strong(tr("Stock plug-ins not carried over"));
                        for name in &shown.stock {
                            ui.label(name);
                        }
                    }
                    if !shown.notes.is_empty() {
                        ui.add_space(8.0);
                        ui.strong(tr("Other things not carried over"));
                        for note in &shown.notes {
                            ui.label(note);
                        }
                    }
                });
            ui.add_space(8.0);
            if ui.button(tr("OK")).clicked() {
                close = true;
            }
        });
    if close || !open {
        *report = None;
    }
}

//! The interface of [`prowave_studio::adm_export`].
pub(crate) use prowave_studio::adm_export::*;

#[cfg(test)]
use crate::export_job::Progress;
use crate::i18n::tr;
use crate::model::Project;
use crate::UiState;
#[cfg(test)]
use prowave_engine::spatial::Role;
#[cfg(test)]
use std::path::Path;

/// A master of `p`, with Dolby Atmos on, in `dir`, for `export_samples_tests`.
#[cfg(test)]
pub(crate) fn samples(p: &Project, dir: &Path, name: &str) -> Result<(), String> {
    export(p, Options::default(), &dir.join(name), &Progress::default())?;
    Ok(())
}

fn progress(ctx: &egui::Context, s: &mut UiState) {
    poll(s);
    if let Some(job) = s.file_menu.adm.job.as_ref() {
        crate::export_job::window(job, ctx, tr("Exporting ADM BWF"));
    }
}

/// The dialog's body. Returns whether Export and whether Cancel were clicked.
fn dialog(ui: &mut egui::Ui, p: &mut Project, o: &mut Options) -> (bool, bool) {
    ui.set_width(440.0);
    ui.heading(tr("Project as ADM BWF"));
    ui.add_space(6.0);
    ui.label(room_text(p));
    if !p.atmos.on {
        p.atmos.on |= ui.button(tr("Turn On Dolby Atmos")).clicked();
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(tr("Sample Rate"));
        for rate in RATES {
            ui.radio_value(&mut o.rate, rate, format!("{rate} Hz"));
        }
        ui.label(tr("24-bit"));
    });
    ui.add_space(6.0);
    for note in notes() {
        ui.label(egui::RichText::new(note).weak());
    }
    ui.add_space(10.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let export = egui::Button::new(tr("Export…"));
        let go = ui.add_enabled(p.atmos.on, export).clicked();
        (go, ui.button(tr("Cancel")).clicked())
    })
    .inner
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    progress(ctx, s);
    let Some(mut o) = s.file_menu.adm.dialog else {
        return;
    };
    let modal =
        egui::Modal::new(egui::Id::unique("export-adm")).show(ctx, |ui| dialog(ui, p, &mut o));
    let (go, cancel) = modal.inner;
    s.file_menu.adm.dialog = Some(o);
    if cancel || modal.should_close() {
        s.file_menu.adm.dialog = None;
    } else if go {
        if let Some(path) = crate::file_commands::pick_spec(destination(p)) {
            s.file_menu.adm.dialog = None;
            start(p, s, o, path.with_extension("wav"));
        }
    }
}

#[cfg(test)]
mod tests;

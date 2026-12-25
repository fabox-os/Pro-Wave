//! The interface of [`prowave_studio::signing`].
pub(crate) use prowave_studio::signing::*;

use crate::i18n::tr;
use crate::model::Project;
use crate::UiState;
use prowave_project::signature;
#[cfg(test)]
use prowave_project::signature::{Fault, Status};
#[cfg(test)]
use std::path::{Path, PathBuf};

/// What the file on disk says, and the trust buttons.
fn file_lines(ui: &mut egui::Ui, state: &mut State, store: &Store) {
    let status = file_status(state, store);
    for (warning, text) in status.lines {
        if warning {
            ui.colored_label(ui.visuals().warn_fg_color, text);
        } else {
            ui.label(text);
        }
    }
    if let Some((text, key, name)) = status.button {
        if ui.button(text).clicked() {
            state.trust(key, name.as_deref());
        }
    }
}

pub(crate) fn show(ctx: &egui::Context, _: &mut Project, s: &mut UiState) {
    let Some(mut prefs) = s.file_menu.signing.dialog.clone() else {
        return;
    };
    let state = &mut s.file_menu.signing;
    let store = state.store();
    let before = prefs.clone();
    let mut close = false;
    let modal = egui::Modal::new(egui::Id::unique("project-signature")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(tr("Project Signature"));
        ui.add_space(6.0);
        file_lines(ui, state, &store);
        ui.separator();
        ui.strong(tr("Your Signature"));
        ui.horizontal(|ui| {
            ui.label(tr("Name"));
            let edit = egui::TextEdit::singleline(&mut prefs.name)
                .char_limit(signature::MAX_SIGNER_CHARS)
                .desired_width(280.0);
            ui.add(edit);
        });
        let (warning, key) = own_key(&store);
        if warning {
            ui.colored_label(ui.visuals().warn_fg_color, key);
        } else {
            ui.label(key);
        }
        ui.checkbox(
            &mut prefs.sign,
            tr("Sign the project every time it is saved"),
        );
        let saved = state.project.is_some();
        let sign = ui.add_enabled(saved, egui::Button::new(tr("Sign Saved File")));
        if sign.clicked() {
            state.sign_saved(&prefs.name);
        }
        if let Some(e) = &state.error {
            ui.colored_label(ui.visuals().warn_fg_color, e);
        }
        ui.add_space(6.0);
        ui.label(egui::RichText::new(note()).weak());
        ui.add_space(6.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            close = ui.button(tr("Close")).clicked();
        });
    });
    if prefs != before {
        state.save_prefs(&prefs);
    }
    state.dialog = (!close && !modal.should_close()).then_some(prefs);
}

#[cfg(test)]
mod tests;

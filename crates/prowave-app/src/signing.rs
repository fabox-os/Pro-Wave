//! The interface of [`prowave_studio::signing`].
pub(crate) use prowave_studio::signing::*;

use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::UiState;
use prowave_project::signature::{self, Fault, Status};
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
use web_time::UNIX_EPOCH;

fn shown(name: &str) -> &str {
    if name.trim().is_empty() {
        tr("Unnamed")
    } else {
        name
    }
}

/// A project was opened from `path`: says who signed it, and opens the window when the
/// signature does not match.
pub(crate) fn opened(s: &mut UiState, path: &Path) {
    let state = &mut s.file_menu.signing;
    let message = match state.check(path) {
        Status::Unsigned => return,
        Status::Broken(_) => {
            state.dialog = Some(state.store().prefs());
            s.status = Some(tr("the project's signature does not match the file").into());
            return;
        }
        Status::Valid {
            signer, public_key, ..
        } => {
            let store = state.store();
            let own = matches!(store.identity(), Ok(Some(i)) if i.public_key() == public_key);
            let who = shown(&signer);
            if own {
                trf("signed by {} (your key)", &[&who])
            } else if store.trusted().iter().any(|(k, _)| *k == public_key) {
                trf("signed by {} (a key you trust)", &[&who])
            } else {
                trf(
                    "signed by {} (a key you have not trusted: see File > Project Signature)",
                    &[&who],
                )
            }
        }
    };
    // Missing media matter more than who signed.
    s.status.get_or_insert(message);
}

/// The open project was saved to `path`: signs it if the user asked for that.
pub(crate) fn saved(s: &mut UiState, path: &Path) {
    let state = &mut s.file_menu.signing;
    let was_signed = state
        .project
        .as_ref()
        .is_some_and(|(_, status)| *status != Status::Unsigned);
    let store = state.store();
    let prefs = store.prefs();
    if prefs.sign {
        s.status = Some(match store.sign(path, &prefs.name) {
            Ok(()) => tr("saved and signed").into(),
            Err(e) => trf("saved, but could not sign it: {}", &[&e]),
        });
    } else if was_signed {
        s.status = Some(tr("saved without a signature: the file was signed before").into());
    }
    state.check(path);
}

/// A copy of the project was written to `path`: it is signed like a save.
pub(crate) fn saved_copy(s: &mut UiState, path: &Path) {
    let store = s.file_menu.signing.store();
    let prefs = store.prefs();
    if prefs.sign {
        if let Err(e) = store.sign(path, &prefs.name) {
            s.status = Some(trf("saved, but could not sign it: {}", &[&e]));
        }
    }
}

fn fault_text(fault: &Fault) -> String {
    match fault {
        Fault::Unreadable => tr("The signature cannot be read.").into(),
        Fault::BadSignature => tr("The signature is not valid.").into(),
        Fault::Changed(f) => trf("Changed since it was signed: {}", &[f]),
        Fault::Added(f) => trf("Added since it was signed: {}", &[f]),
        Fault::Removed(f) => trf("Removed since it was signed: {}", &[f]),
    }
}

/// What the file on disk says, and the trust buttons.
fn file_status(ui: &mut egui::Ui, state: &mut State, store: &Store) {
    let Some((_, status)) = &state.project else {
        ui.label(tr("Save the project to sign it."));
        return;
    };
    let warning = ui.visuals().warn_fg_color;
    match status.clone() {
        Status::Unsigned => {
            ui.label(tr("This project is not signed."));
        }
        Status::Broken(fault) => {
            ui.colored_label(warning, tr("The signature does not match this file."));
            ui.label(fault_text(&fault));
        }
        Status::Valid {
            signer,
            public_key,
            signed_at,
        } => {
            let when = crate::tidemark::time_text(
                UNIX_EPOCH + std::time::Duration::from_secs(signed_at.min(1 << 40)),
            );
            ui.label(trf("Signed by “{}” on {}.", &[&shown(&signer), &when]));
            ui.label(trf("Key: {}", &[&signature::fingerprint(&public_key)]));
            ui.label(tr("The file has not changed since it was signed."));
            let own = matches!(store.identity(), Ok(Some(i)) if i.public_key() == public_key);
            let trusted = store.trusted().into_iter().find(|(k, _)| *k == public_key);
            let mut change = None;
            if own {
                ui.label(tr("This is your key."));
            } else if let Some((_, name)) = trusted {
                ui.label(trf("You trust this key as “{}”.", &[&shown(&name)]));
                if ui.button(tr("Forget This Key")).clicked() {
                    change = Some(None);
                }
            } else {
                ui.colored_label(
                    warning,
                    tr("You have not trusted this key. Compare it with the signer's own."),
                );
                if ui.button(tr("Trust This Key")).clicked() {
                    change = Some(Some(signer.as_str()));
                }
            }
            if let Some(name) = change {
                state.error = store.trust(public_key, name).err();
            }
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
        file_status(ui, state, &store);
        ui.separator();
        ui.strong(tr("Your Signature"));
        ui.horizontal(|ui| {
            ui.label(tr("Name"));
            let edit = egui::TextEdit::singleline(&mut prefs.name)
                .char_limit(signature::MAX_SIGNER_CHARS)
                .desired_width(280.0);
            ui.add(edit);
        });
        match store.identity() {
            Ok(Some(identity)) => {
                let key = signature::fingerprint(&identity.public_key());
                ui.label(trf("Your key: {}", &[&key]));
            }
            Ok(None) => {
                ui.label(tr("Your key is made the first time you sign."));
            }
            Err(e) => {
                ui.colored_label(ui.visuals().warn_fg_color, e);
            }
        }
        ui.checkbox(&mut prefs.sign, tr("Sign the project every time it is saved"));
        let path = state.project.as_ref().map(|(path, _)| path.clone());
        let sign = ui.add_enabled(path.is_some(), egui::Button::new(tr("Sign Saved File")));
        if let Some(path) = path.filter(|_| sign.clicked()) {
            state.error = store.sign(&path, &prefs.name).err();
            state.check(&path);
        }
        if let Some(e) = &state.error {
            ui.colored_label(ui.visuals().warn_fg_color, e);
        }
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(tr(
                "A signature shows that the file has not changed since someone holding that key signed it. The name is whatever the signer typed.",
            ))
            .weak(),
        );
        ui.add_space(6.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            close = ui.button(tr("Close")).clicked();
        });
    });
    if prefs != before {
        state.error = store.save_prefs(&prefs).err();
    }
    state.dialog = (!close && !modal.should_close()).then_some(prefs);
}

#[cfg(test)]
mod tests;

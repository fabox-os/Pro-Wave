//! Signed projects (File > Project Signature…): the user's Ed25519 key, the keys they trust,
//! signing on every save and checking the signature of a project as it opens. The signature
//! itself is `prowave_project::signature`.
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::Project;
use crate::UiState;
use prowave_project::signature::{self, Fault, Identity, Status};
use std::io::Write;
use std::path::{Path, PathBuf};
use web_time::{SystemTime, UNIX_EPOCH};

const LABELS: &[&str] = &["Project Signature…"];
/// Most keys remembered as trusted.
const MAX_TRUSTED: usize = 1000;

/// Where the key and the settings are kept: the app's settings folder.
#[derive(Clone, Default)]
pub(crate) struct Store {
    dir: Option<PathBuf>,
}

#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub(crate) struct Prefs {
    /// Sign every save.
    sign: bool,
    name: String,
}

impl Store {
    fn user() -> Self {
        Self {
            dir: crate::recent_files::config_dir(),
        }
    }

    fn read(&self, file: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.as_ref()?.join(file)).ok()
    }

    fn write(&self, file: &str, text: &str) -> Result<(), String> {
        let dir = self.dir.as_ref().ok_or_else(no_folder)?;
        std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(dir.join(file), text))
            .map_err(|e| e.to_string())
    }

    /// The user's key, `None` before the first signature.
    fn identity(&self) -> Result<Option<Identity>, String> {
        let Some(text) = self.read("signing-key") else {
            return Ok(None);
        };
        signature::from_hex::<32>(text.trim())
            .and_then(|seed| Identity::from_seed(&seed))
            .map(Some)
            // Never replaced without the user knowing.
            .ok_or_else(|| tr("the signing key file is damaged").into())
    }

    /// The user's key, made now if there is none. Only its owner can read the file.
    fn identity_or_new(&self) -> Result<Identity, String> {
        if let Some(identity) = self.identity()? {
            return Ok(identity);
        }
        let dir = self.dir.as_ref().ok_or_else(no_folder)?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let seed = signature::new_seed().ok_or_else(no_folder)?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
            .open(dir.join("signing-key"))
            .and_then(|mut f| writeln!(f, "{}", signature::to_hex(&seed)))
            .map_err(|e| e.to_string())?;
        Identity::from_seed(&seed).ok_or_else(no_folder)
    }

    fn prefs(&self) -> Prefs {
        let mut prefs = Prefs::default();
        for line in self.read("signing.txt").unwrap_or_default().lines() {
            match line.split_once('=') {
                Some(("sign", v)) => prefs.sign = v == "yes",
                Some(("name", v)) => prefs.name = v.into(),
                _ => {}
            }
        }
        prefs
    }

    fn save_prefs(&self, prefs: &Prefs) -> Result<(), String> {
        let name = prefs.name.replace(['\n', '\r'], " ");
        let sign = if prefs.sign { "yes" } else { "no" };
        self.write("signing.txt", &format!("sign={sign}\nname={name}\n"))
    }

    fn trusted(&self) -> Vec<([u8; 32], String)> {
        self.read("trusted-signers.txt")
            .unwrap_or_default()
            .lines()
            .take(MAX_TRUSTED)
            .filter_map(|line| {
                let (key, name) = line.split_once(' ').unwrap_or((line, ""));
                Some((signature::from_hex(key)?, name.to_string()))
            })
            .collect()
    }

    /// Trusts `key` under `name`, or forgets it.
    fn trust(&self, key: [u8; 32], name: Option<&str>) -> Result<(), String> {
        let mut all = self.trusted();
        all.retain(|(k, _)| *k != key);
        if let Some(name) = name {
            all.push((key, name.replace(['\n', '\r'], " ")));
        }
        let text: String = all
            .iter()
            .map(|(k, n)| format!("{} {n}\n", signature::to_hex(k)))
            .collect();
        self.write("trusted-signers.txt", &text)
    }

    fn sign(&self, path: &Path, name: &str) -> Result<(), String> {
        let identity = self.identity_or_new()?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        signature::sign(path, &identity, name, now).map_err(|e| e.to_string())
    }
}

fn no_folder() -> String {
    tr("there is no settings folder for the signing key").into()
}

#[derive(Default)]
pub(crate) struct State {
    store: Option<Store>,
    /// The open project's file and what its signature said last.
    project: Option<(PathBuf, Status)>,
    dialog: Option<Prefs>,
    /// The last failure in the window.
    error: Option<String>,
}

impl State {
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.dialog.is_some()
    }

    fn store(&mut self) -> Store {
        self.store.get_or_insert_with(Store::user).clone()
    }

    /// Checks the file at `path` and remembers it.
    fn check(&mut self, path: &Path) -> Status {
        // A file that cannot be read has no signature to speak of: opening it says why.
        let status = signature::verify(path).unwrap_or(Status::Unsigned);
        self.project = Some((path.to_path_buf(), status.clone()));
        status
    }
}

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

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| {
        let state = &mut s.file_menu.signing;
        state.error = None;
        if let Some(path) = state.project.as_ref().map(|(path, _)| path.clone()) {
            state.check(&path);
        }
        state.dialog = Some(state.store().prefs());
    },
    window: Some(WindowId::Signing),
    ..Feature::NONE
};

#[cfg(test)]
mod tests;

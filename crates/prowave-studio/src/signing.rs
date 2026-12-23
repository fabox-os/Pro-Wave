//! Signed projects (File > Project Signature…): the user's Ed25519 key, the keys they trust,
//! signing on every save and checking the signature of a project as it opens. The signature
//! itself is `prowave_project::signature`.
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use prowave_project::signature;
use prowave_project::signature::Identity;
use prowave_project::signature::Status;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use web_time::SystemTime;
use web_time::UNIX_EPOCH;

const LABELS: &[&str] = &["Project Signature…"];
/// Most keys remembered as trusted.
const MAX_TRUSTED: usize = 1000;

/// Where the key and the settings are kept: the app's settings folder.
#[derive(Clone, Default)]
pub struct Store {
    pub dir: Option<PathBuf>,
}

#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub struct Prefs {
    /// Sign every save.
    pub sign: bool,
    pub name: String,
}

impl Store {
    fn user() -> Self {
        Self {
            dir: crate::recent_files::config_dir(),
        }
    }

    pub fn read(&self, file: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.as_ref()?.join(file)).ok()
    }

    pub fn write(&self, file: &str, text: &str) -> Result<(), String> {
        let dir = self.dir.as_ref().ok_or_else(no_folder)?;
        std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(dir.join(file), text))
            .map_err(|e| e.to_string())
    }

    /// The user's key, `None` before the first signature.
    pub fn identity(&self) -> Result<Option<Identity>, String> {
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
    pub fn identity_or_new(&self) -> Result<Identity, String> {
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

    pub fn prefs(&self) -> Prefs {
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

    pub fn save_prefs(&self, prefs: &Prefs) -> Result<(), String> {
        let name = prefs.name.replace(['\n', '\r'], " ");
        let sign = if prefs.sign { "yes" } else { "no" };
        self.write("signing.txt", &format!("sign={sign}\nname={name}\n"))
    }

    pub fn trusted(&self) -> Vec<([u8; 32], String)> {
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
    pub fn trust(&self, key: [u8; 32], name: Option<&str>) -> Result<(), String> {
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

    pub fn sign(&self, path: &Path, name: &str) -> Result<(), String> {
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
pub struct State {
    pub store: Option<Store>,
    /// The open project's file and what its signature said last.
    pub project: Option<(PathBuf, Status)>,
    pub dialog: Option<Prefs>,
    /// The last failure in the window.
    pub error: Option<String>,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn store(&mut self) -> Store {
        self.store.get_or_insert_with(Store::user).clone()
    }

    /// Checks the file at `path` and remembers it.
    pub fn check(&mut self, path: &Path) -> Status {
        // A file that cannot be read has no signature to speak of: opening it says why.
        let status = signature::verify(path).unwrap_or(Status::Unsigned);
        self.project = Some((path.to_path_buf(), status.clone()));
        status
    }
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub const FEATURE: Feature = Feature {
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

pub fn shown(name: &str) -> &str {
    if name.trim().is_empty() {
        tr("Unnamed")
    } else {
        name
    }
}

/// A project was opened from `path`: says who signed it, and opens the window when the
/// signature does not match.
pub fn opened(s: &mut crate::ViewState, path: &Path) {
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
pub fn saved(s: &mut crate::ViewState, path: &Path) {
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
pub fn saved_copy(s: &mut crate::ViewState, path: &Path) {
    let store = s.file_menu.signing.store();
    let prefs = store.prefs();
    if prefs.sign {
        if let Err(e) = store.sign(path, &prefs.name) {
            s.status = Some(trf("saved, but could not sign it: {}", &[&e]));
        }
    }
}

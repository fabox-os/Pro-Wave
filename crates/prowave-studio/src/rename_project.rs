//! File > Project Management > Rename Project… (as in Logic): renames the project and, when it
//! has one, its file, in the folder it is in. Nothing is overwritten, and unsaved changes stay
//! unsaved.
use crate::file_commands::{content, FileCmd};
use crate::i18n::trf;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
use crate::prompts::{self, Reply};
use crate::session::Session;
use crate::ViewState;
use std::path::{Path, PathBuf};

const LABELS: &[&str] = &["Rename Project…"];

#[derive(Default)]
pub struct State {
    pub window: Option<Naming>,
    /// The name to give the project, taken by `FileCmd::Rename`.
    pub pending: Option<String>,
}

pub struct Naming {
    pub name: String,
    pub error: Option<String>,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }
}

fn open(p: &mut Project, s: &mut ViewState) {
    s.file_menu.rename.window = Some(Naming {
        name: p.name.clone(),
        error: None,
    });
}

/// The answer of the Rename Project window.
pub fn answer(s: &mut ViewState, reply: Reply) {
    let Some(mut w) = s.file_menu.rename.window.take() else {
        return;
    };
    if reply == Reply::Cancel {
        return;
    }
    match prompts::valid_name(&w.name) {
        Some(name) => {
            s.file_menu.rename.pending = Some(name);
            s.file_cmd = Some(FileCmd::Rename);
        }
        None => {
            w.error = Some(prompts::name_help().to_string());
            s.file_menu.rename.window = Some(w);
        }
    }
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, p, s| open(p, s),
    window: Some(WindowId::RenameProject),
    ..Feature::NONE
};

/// The path `file` would have under `name`. An error if something else is there already.
fn renamed_path(file: &Path, name: &str) -> Result<PathBuf, String> {
    // Not `with_extension`: a name may have a dot in it.
    let to = file.with_file_name(format!("{name}.{}", prowave_project::EXTENSION));
    let same_file = || match (std::fs::canonicalize(file), std::fs::canonicalize(&to)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if to != file && to.symlink_metadata().is_ok() && !same_file() {
        return Err(trf("There is already a file named {}.", &[&name]));
    }
    Ok(to)
}

impl Session {
    /// Gives the project the name asked for.
    pub fn rename_project(&mut self) {
        let Some(name) = self.ui.file_menu.rename.pending.take() else {
            return;
        };
        let was_saved = content(&self.project) == self.saved;
        if let Some(old) = self.path.clone() {
            let done = renamed_path(&old, &name).and_then(|new| {
                std::fs::rename(&old, &new)
                    .map(|()| new)
                    .map_err(|e| e.to_string())
            });
            match done {
                Ok(new) => {
                    self.ui.recent.remove(&old);
                    self.ui.recent.add(&new);
                    self.path = Some(new);
                }
                Err(e) => {
                    self.ui.file_menu.rename.window = Some(Naming {
                        name,
                        error: Some(e),
                    });
                    return;
                }
            }
        }
        self.project.name.clone_from(&name);
        // The file's own name is what a project is called when it is opened again, so a saved
        // project has no new unsaved change.
        if self.path.is_some() {
            self.saved.name.clone_from(&name);
            if was_saved {
                self.saved = content(&self.project);
            }
        }
        // The autosaved copy names the old file.
        self.drop_recovery_copy();
        self.ui.status = Some(trf("renamed to {}", &[&name]));
    }
}

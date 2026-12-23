//! File > Project Management > Rename Project… (as in Logic): renames the project and, when it
//! has one, its file, in the folder it is in. Nothing is overwritten, and unsaved changes stay
//! unsaved.
use crate::file_commands::{content, FileCmd};
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::Project;
use crate::prompts::{self, Reply};
use crate::{App, UiState};
use std::path::{Path, PathBuf};

const LABELS: &[&str] = &["Rename Project…"];

#[derive(Default)]
pub(crate) struct State {
    window: Option<Naming>,
    /// The name to give the project, taken by `FileCmd::Rename`.
    pending: Option<String>,
}

struct Naming {
    name: String,
    error: Option<String>,
}

impl State {
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.window.is_some()
    }
}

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

impl App {
    /// Gives the project the name asked for.
    pub(crate) fn rename_project(&mut self) {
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
        self.tidemark_drop();
        self.ui.status = Some(trf("renamed to {}", &[&name]));
    }
}

fn open(p: &mut Project, s: &mut UiState) {
    s.file_menu.rename.window = Some(Naming {
        name: p.name.clone(),
        error: None,
    });
}

fn answer(s: &mut UiState, reply: Reply) {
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

pub(crate) fn show(ctx: &egui::Context, _: &mut Project, s: &mut UiState) {
    let Some(w) = s.file_menu.rename.window.as_mut() else {
        return;
    };
    let reply = prompts::name_window(
        ctx,
        "rename-project",
        tr("Rename Project"),
        &mut w.name,
        tr("Rename"),
        w.error.as_deref(),
    );
    if let Some(reply) = reply {
        answer(s, reply);
    }
}

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, p, s| open(p, s),
    window: Some(WindowId::RenameProject),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::file_commands::tests::app;

    fn rename(a: &mut App, name: &str) {
        crate::menus::apply("Rename Project…", &mut a.project, &mut a.ui);
        a.ui.file_menu.rename.window.as_mut().unwrap().name = name.into();
        answer(&mut a.ui, Reply::Ok);
        if let Some(cmd) = a.ui.file_cmd.take() {
            a.run_file_cmd(cmd, &egui::Context::default());
        }
    }

    #[test]
    fn renaming_a_saved_project_renames_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app();
        assert!(a.save_to(&dir.path().join("Old")));
        rename(&mut a, "New v2.0");
        let new = dir.path().join("New v2.0.prowave");
        assert!(new.is_file() && !dir.path().join("Old.prowave").exists());
        assert_eq!(a.path.as_deref(), Some(new.as_path()));
        assert_eq!(a.project.name, "New v2.0");
        assert_eq!(content(&a.project), a.saved, "nothing left to save");
    }

    #[test]
    fn renaming_keeps_unsaved_changes_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app();
        std::fs::write(dir.path().join("Taken.prowave"), b"other").unwrap();
        assert!(a.save_to(&dir.path().join("Mine")));
        a.project.tempo += 1.0;
        rename(&mut a, "Taken");
        assert!(a.ui.file_menu.rename.is_open(), "says why");
        assert_eq!(a.project.name, "Mine");
        assert_eq!(
            std::fs::read(dir.path().join("Taken.prowave")).unwrap(),
            b"other"
        );

        rename(&mut a, "Free");
        assert_eq!(a.project.name, "Free");
        assert_ne!(content(&a.project), a.saved);
    }

    #[test]
    fn an_unsaved_project_only_takes_the_name() {
        let mut a = app();
        rename(&mut a, "Sketch");
        assert_eq!(a.project.name, "Sketch");
        assert_eq!(a.path, None);
    }
}

//! File > Save as Template…: keeps the project, under a name, in the settings folder. The
//! Project Chooser (File > New from Template…) offers these beside the built-in templates, and
//! starting from one gives a new, untitled project.
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::Project;
use crate::prompts::{self, Reply};
use crate::UiState;
use std::path::{Path, PathBuf};

const LABELS: &[&str] = &["Save as Template…"];

/// More templates than this are not listed.
const MAX_LISTED: usize = 200;

#[derive(Default)]
pub(crate) struct State {
    /// Where templates go instead of the settings folder (tests).
    pub(crate) dir: Option<PathBuf>,
    window: Option<Naming>,
}

struct Naming {
    name: String,
    error: Option<&'static str>,
    /// A template of that name exists: asking whether to replace it.
    asking: bool,
}

impl State {
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.window.is_some()
    }
}

/// `<settings folder>/templates`.
fn default_dir() -> Option<PathBuf> {
    crate::recent_files::config_dir().map(|d| d.join("templates"))
}

fn template_path(dir: &Path, name: &str) -> PathBuf {
    // Not `with_extension`: a name may have a dot in it.
    dir.join(format!("{name}.{}", prowave_project::EXTENSION))
}

/// The project files in `dir`, by name.
fn list_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e == prowave_project::EXTENSION)
                && p.is_file()
        })
        .take(MAX_LISTED)
        .collect();
    found.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    found
}

/// The saved templates.
pub(crate) fn list() -> Vec<PathBuf> {
    default_dir().map_or_else(Vec::new, |d| list_in(&d))
}

fn save(p: &Project, dir: &Path, name: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    crate::project_io::save_project(p, &template_path(dir, name))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn open(p: &mut Project, s: &mut UiState) {
    s.file_menu.template.window = Some(Naming {
        name: p.name.clone(),
        error: None,
        asking: false,
    });
}

/// What the person answered, applied to the open window.
fn answer(p: &Project, s: &mut UiState, reply: Reply) {
    let dir = s.file_menu.template.dir.clone().or_else(default_dir);
    let Some(mut w) = s.file_menu.template.window.take() else {
        return;
    };
    if reply == Reply::Cancel {
        // Cancelling the question goes back to the name.
        if w.asking {
            w.asking = false;
            s.file_menu.template.window = Some(w);
        }
        return;
    }
    let Some(name) = prompts::valid_name(&w.name) else {
        w.error = Some(prompts::name_help());
        s.file_menu.template.window = Some(w);
        return;
    };
    let Some(dir) = dir else {
        s.status = Some(tr("No settings folder to keep templates in.").into());
        return;
    };
    if !w.asking && template_path(&dir, &name).exists() {
        w.asking = true;
        s.file_menu.template.window = Some(w);
        return;
    }
    s.status = Some(match save(p, &dir, &name) {
        Ok(()) => trf("saved template: {}", &[&name]),
        Err(e) => trf("cannot save {}: {}", &[&name, &e]),
    });
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(w) = s.file_menu.template.window.as_mut() else {
        return;
    };
    let reply = if w.asking {
        prompts::confirm(
            ctx,
            "replace-template",
            &trf("Replace the template \"{}\"?", &[&w.name.trim()]),
            tr("The one saved before is lost."),
            tr("Replace"),
        )
    } else {
        prompts::name_window(
            ctx,
            "template",
            tr("Save as Template"),
            &mut w.name,
            tr("Save"),
            w.error,
        )
    };
    if let Some(reply) = reply {
        answer(p, s, reply);
    }
}

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, p, s| open(p, s),
    window: Some(WindowId::Templates),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::waker::Waker;

    #[test]
    fn a_template_is_saved_listed_and_opens_with_the_same_tracks() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = (Project::demo(), UiState::new());
        s.file_menu.template.dir = Some(dir.path().to_path_buf());
        crate::menus::apply("Save as Template…", &mut p, &mut s);
        assert!(s.file_menu.template.is_open());
        s.file_menu.template.window.as_mut().unwrap().name = "Band v1.2".into();
        p.tempo = 97.0;
        answer(&p, &mut s, Reply::Ok);
        assert!(!s.file_menu.template.is_open());

        let found = list_in(dir.path());
        assert_eq!(found, [dir.path().join("Band v1.2.prowave")]);
        let waker = Waker::default();
        let (opened, warnings) = crate::project_io::open_project(&found[0], &waker).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(opened.tracks.len(), p.tracks.len());
        assert_eq!(opened.tempo, 97.0);
    }

    #[test]
    fn an_existing_template_is_only_replaced_when_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = (Project::demo(), UiState::new());
        s.file_menu.template.dir = Some(dir.path().to_path_buf());
        p.tempo = 100.0;
        save(&p, dir.path(), "Mine").unwrap();
        p.tempo = 140.0;
        open(&mut p, &mut s);
        s.file_menu.template.window.as_mut().unwrap().name = "Mine".into();
        answer(&p, &mut s, Reply::Ok);
        let waker = Waker::default();
        let tempo = || {
            crate::project_io::open_project(&dir.path().join("Mine.prowave"), &waker)
                .unwrap()
                .0
                .tempo
        };
        assert!(s.file_menu.template.is_open(), "asks first");
        assert_eq!(tempo(), 100.0);
        answer(&p, &mut s, Reply::Cancel);
        assert!(s.file_menu.template.is_open(), "back to the name");
        answer(&p, &mut s, Reply::Ok);
        answer(&p, &mut s, Reply::Ok);
        assert!(!s.file_menu.template.is_open());
        assert_eq!(tempo(), 140.0);
    }

    #[test]
    fn a_name_that_would_leave_the_folder_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = (Project::demo(), UiState::new());
        s.file_menu.template.dir = Some(dir.path().join("t"));
        open(&mut p, &mut s);
        s.file_menu.template.window.as_mut().unwrap().name = "../escape".into();
        answer(&p, &mut s, Reply::Ok);
        assert!(s.file_menu.template.is_open());
        assert!(!dir.path().join("escape.prowave").exists());
    }
}

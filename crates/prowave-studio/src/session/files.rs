//! The project as a file: replacing it, opening, saving and importing. The dialogs are the
//! interface's; here is what happens once it has a path.
use super::Session;
use crate::file_commands::{content, reveal, FileCmd};
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::waker::Waker;
use crate::{
    file_browser, import, keys, logicx, logicx_import, midi_file, project_io, rex_import,
    score_import, signing,
};
use std::path::{Path, PathBuf};

impl Session {
    /// Whether `cmd` has to ask before it runs: New, Close, Open and Open Recent ask what to do
    /// with unsaved changes, and Revert asks before throwing them away. The question, or why
    /// there is nothing to revert, is then in the view state.
    pub fn ask_before(&mut self, cmd: FileCmd) -> bool {
        let discards = matches!(
            cmd,
            FileCmd::New
                | FileCmd::Close
                | FileCmd::Open
                | FileCmd::OpenRecent
                | FileCmd::NewFrom(_)
                | FileCmd::NewFromSaved
        );
        if cmd == FileCmd::Revert {
            self.request_revert();
            true
        } else if discards && self.has_unsaved_changes() {
            self.ui.ask_save = Some(cmd);
            true
        } else {
            false
        }
    }

    /// Revert needs a saved file and something to throw away; otherwise it says why not.
    fn request_revert(&mut self) {
        if self.path.is_none() {
            self.ui.status =
                Some(tr("nothing to revert to: the project has not been saved yet").into());
        } else if !self.has_unsaved_changes() {
            self.ui.status = Some(tr("no unsaved changes to revert").into());
        } else {
            self.ui.ask_revert = true;
        }
    }

    /// Swaps in a whole new project and resets editor state that indexes into the old one.
    pub fn replace(&mut self, mut p: Project, path: Option<PathBuf>) {
        // A new song revision makes `EngineSync` rebuild and swap the engine's song.
        p.song_rev = self.project.song_rev.wrapping_add(1);
        self.project = p;
        self.path = path;
        self.saved = content(&self.project);
        self.drop_recovery_copy();
        self.ui.reset_views();
        keys::screensets::opened(&self.project, &mut self.ui);
        // Undo stays within one project.
        self.history.reset(&self.project);
        // A project is open now, so the Project Chooser has done its job.
        self.ui.chooser = None;
    }

    /// Opens `path`, replacing the current project (no prompt; callers ask first). A Logic Pro
    /// bundle opens as a new project that has no file yet.
    pub fn open(&mut self, path: &Path, waker: &Waker) {
        if logicx::is_bundle(path) {
            self.open_logicx(path, waker);
            return;
        }
        match project_io::open_project(path, waker) {
            Ok((p, warnings)) => {
                self.replace(p, Some(path.to_path_buf()));
                self.ui.recent.add(path);
                if !warnings.is_empty() {
                    self.ui.status = Some(trf("missing media: {}", &[&warnings.join(", ")]));
                }
                signing::opened(&mut self.ui, path);
            }
            Err(e) => {
                self.ui.recent.remove(path);
                self.ui.status = Some(trf("cannot open {}: {}", &[&path.display(), &e]));
            }
        }
    }

    /// Makes a new, untitled project from a saved template.
    pub fn new_from_saved(&mut self, template: &Path, waker: &Waker) {
        match project_io::open_project(template, waker) {
            Ok((mut p, warnings)) => {
                p.name = "Untitled".into();
                self.replace(p, None);
                if !warnings.is_empty() {
                    self.ui.status = Some(trf("missing media: {}", &[&warnings.join(", ")]));
                }
            }
            Err(e) => {
                self.ui.status = Some(trf("cannot open {}: {}", &[&template.display(), &e]));
            }
        }
    }

    /// Makes a new project from a Logic Pro bundle. The project has no file, so Save asks where
    /// to put it: the bundle is never written to.
    fn open_logicx(&mut self, path: &Path, waker: &Waker) {
        match logicx::new_project(path, waker) {
            Ok((p, report)) => {
                let tracks = report.tracks;
                self.replace(p, None);
                self.ui.logicx_report = Some(report);
                self.ui.status = Some(trf(
                    "imported {} tracks from {}",
                    &[&tracks, &path.display()],
                ));
            }
            Err(e) => self.ui.status = Some(trf("cannot open {}: {}", &[&path.display(), &e])),
        }
    }

    /// Writes the project to `path` and makes it the current file. Returns whether it was.
    pub fn save_to(&mut self, path: &Path) -> bool {
        match project_io::save_project(&self.project, path) {
            Ok(path) => {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    self.project.name = stem.to_string();
                }
                self.ui.recent.add(&path);
                self.path = Some(path.clone());
                self.saved = content(&self.project);
                self.drop_recovery_copy();
                self.ui.status = None;
                signing::saved(&mut self.ui, &path);
                true
            }
            Err(e) => {
                self.ui.status = Some(trf("cannot save {}: {}", &[&path.display(), &e]));
                false
            }
        }
    }

    /// Writes the project to `path` without making it the current file: the title, the unsaved
    /// state and Open Recent stay as they were.
    pub fn save_copy_to(&mut self, path: &Path) -> bool {
        match project_io::save_project(&self.project, path) {
            Ok(path) => {
                self.ui.status = Some(trf("saved a copy: {}", &[&path.display()]));
                signing::saved_copy(&mut self.ui, &path);
                true
            }
            Err(e) => {
                self.ui.status = Some(trf("cannot save {}: {}", &[&path.display(), &e]));
                false
            }
        }
    }

    /// File > Show in File Manager: opens the folder that holds the project file, with the
    /// project selected where the system supports it.
    pub fn reveal_project(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        if let Err(e) = reveal(&path) {
            self.ui.status = Some(format!("{}: {e}", path.display()));
        }
    }

    /// Brings a file into the project, by what its name says it is.
    pub fn import(&mut self, path: &Path, waker: &Waker) {
        if logicx::is_bundle(path) {
            // A Logic Pro project opens as a new project, as File > Open does, after the question
            // about unsaved changes. Open Recent takes the path from `recent_pick`.
            self.ui.recent_pick = Some(path.to_path_buf());
            if !self.ask_before(FileCmd::OpenRecent) {
                if let Some(path) = self.ui.recent_pick.take() {
                    self.open(&path, waker);
                }
            }
            waker.wake();
            return;
        }
        if file_browser::open_other(&mut self.project, &mut self.ui, path, waker) {
            self.history.record(&self.project);
            return;
        }
        if midi_file::is_midi_path(path) {
            self.ui.status = Some(match midi_file::import_path(&mut self.project, path) {
                Ok(n) => trf("imported {} tracks from {}", &[&n, &path.display()]),
                Err(e) => trf("cannot import {}: {}", &[&path.display(), &e]),
            });
            return;
        }
        if logicx_import::is_supported_path(path) {
            self.ui.status = Some(match logicx_import::preview(&mut self.project, path) {
                Ok(status) => {
                    self.history.record(&self.project);
                    status
                }
                Err(e) => trf("cannot import {}: {}", &[&path.display(), &e]),
            });
            return;
        }
        if rex_import::is_supported_path(path) {
            self.ui.status = Some(match rex_import::import(&mut self.project, path, waker) {
                Ok(status) => {
                    self.history.record(&self.project);
                    status
                }
                Err(e) => trf("cannot import {}: {}", &[&path.display(), &e]),
            });
            return;
        }
        if score_import::is_supported_path(path) {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let result = match ext.as_str() {
                "mxl" | "xml" | "musicxml" => {
                    score_import::import_musicxml(&mut self.project, path)
                }
                "gp" => score_import::import_guitarpro(&mut self.project, path),
                _ => score_import::import_hydrogen(&mut self.project, path),
            };
            self.ui.status = Some(match result {
                Ok(n) => {
                    self.history.record(&self.project);
                    trf("imported {} tracks from {}", &[&n, &path.display()])
                }
                Err(e) => trf("cannot import {}: {}", &[&path.display(), &e]),
            });
            return;
        }
        if !import::is_audio_path(path) {
            self.ui.status = Some(trf("not an audio file: {}", &[&path.display()]));
            return;
        }
        if let Err(e) = import::import_audio(&mut self.project, path, waker) {
            self.ui.status = Some(trf("cannot import {}: {}", &[&path.display(), &e]));
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

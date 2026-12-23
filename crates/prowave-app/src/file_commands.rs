//! The interface of [`prowave_studio::file_commands`].
pub(crate) use prowave_studio::file_commands::*;

use crate::i18n::{tr, trf};
#[cfg(test)]
use crate::keys::Key;
use crate::model::Project;
#[cfg(test)]
use crate::project_io;
use crate::{egui_edge::ContextWaker, App};
pub use prowave_document::project_io::content;
pub use reveal::{open_external, reveal};
use rfd::FileDialog;
use std::path::Path;

fn dialog() -> FileDialog {
    FileDialog::new().add_filter(tr("Pro Wave Project"), &[prowave_project::EXTENSION])
}

/// File > Open's picker: Pro Wave projects, and Logic Pro bundles (which open as a new project).
fn open_dialog() -> FileDialog {
    dialog().add_filter(tr("Logic Pro Project"), &["logicx"])
}

/// The answer to the "save changes?" prompt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Answer {
    Save,
    DontSave,
    Cancel,
}

impl App {
    /// Runs a File menu command. New / Open / Open Recent first ask what to do with unsaved
    /// changes, and Revert asks before throwing them away.
    pub fn run_file_cmd(&mut self, cmd: FileCmd, ctx: &egui::Context) {
        if !self.session.ask_before(cmd) {
            self.do_file_cmd(cmd, ctx);
        }
        ctx.request_repaint();
    }

    fn do_file_cmd(&mut self, cmd: FileCmd, ctx: &egui::Context) {
        match cmd {
            FileCmd::New | FileCmd::Close => self.session.replace(Project::empty(), None),
            FileCmd::NewFrom(t) => self.session.replace(t.project(), None),
            FileCmd::Open => {
                #[cfg(target_arch = "wasm32")]
                {
                    crate::web::ask_open();
                    return;
                }
                if let Some(path) = open_dialog().set_title(tr("Open Project")).pick_file() {
                    self.open(&path, ctx);
                }
            }
            FileCmd::Save => {
                self.save();
            }
            FileCmd::SaveAs => {
                self.save_as();
            }
            FileCmd::SaveCopy => {
                self.save_copy();
            }
            FileCmd::OpenRecent => {
                if let Some(path) = self.session.ui.recent_pick.take() {
                    self.open(&path, ctx);
                }
            }
            FileCmd::NewFromSaved => {
                if let Some(path) = self.session.ui.recent_pick.take() {
                    self.session.new_from_saved(&path, &ctx.waker());
                }
            }
            FileCmd::Rename => self.session.rename_project(),
            FileCmd::Revert => self.revert(ctx),
            FileCmd::Quit => {
                self.session.tidemark.quit_confirmed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// The "Do you want to save the changes…?" prompt. Drawn by the app itself (not a system
    /// message box), so it looks the same everywhere and needs no helper program on Linux.
    pub fn show_save_prompt(&mut self, ctx: &egui::Context) {
        let Some(cmd) = self.session.ui.ask_save else {
            return;
        };
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique(("file", "save_prompt"))).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading("Pro Wave");
            ui.add_space(6.0);
            ui.label(trf(
                "Do you want to save the changes made to the project \"{}\"?",
                &[&self.session.project.name],
            ));
            ui.label(tr("Your changes will be lost if you don't save them."));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Don't Save")).clicked() {
                    answer = Some(Answer::DontSave);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr("Save")).clicked() {
                        answer = Some(Answer::Save);
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        answer = Some(Answer::Cancel);
                    }
                });
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(Answer::Cancel);
        }
        let Some(answer) = answer else {
            return;
        };
        self.session.ui.ask_save = None;
        let proceed = match answer {
            Answer::Save => self.save(),
            Answer::DontSave => true,
            Answer::Cancel => false,
        };
        if proceed {
            self.do_file_cmd(cmd, ctx);
        } else {
            self.session.ui.recent_pick = None;
        }
        ctx.request_repaint();
    }

    /// The "revert to the last saved version?" prompt, drawn like the save prompt.
    pub fn show_revert_prompt(&mut self, ctx: &egui::Context) {
        if !self.session.ui.ask_revert {
            return;
        }
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique(("file", "revert_prompt"))).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading("Pro Wave");
            ui.add_space(6.0);
            ui.label(trf(
                "Do you want to revert the project \"{}\" to the last saved version?",
                &[&self.session.project.name],
            ));
            ui.label(tr("All changes made since it was saved will be lost."));
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("Revert")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(false);
        }
        let Some(revert) = answer else {
            return;
        };
        self.session.ui.ask_revert = false;
        if revert {
            self.revert(ctx);
        }
        ctx.request_repaint();
    }

    /// Reloads the project from its file, dropping unsaved changes (no prompt).
    fn revert(&mut self, ctx: &egui::Context) {
        if let Some(path) = self.session.path.clone() {
            self.open(&path, ctx);
        }
    }

    /// Opens `path`, replacing the current project (no prompt; callers ask first).
    pub fn open(&mut self, path: &Path, ctx: &egui::Context) {
        #[cfg(target_arch = "wasm32")]
        {
            crate::web::open(self, path);
            return;
        }
        self.session.open(path, &ctx.waker());
    }

    /// Save to the current file, or ask for one. Returns false if cancelled or failed.
    fn save(&mut self) -> bool {
        match self.session.path.clone() {
            Some(path) => self.save_to(&path),
            None => self.save_as(),
        }
    }

    fn save_as(&mut self) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            crate::web::ask_name(self);
            return false;
        }
        let name = format!(
            "{}.{}",
            self.session.project.name,
            prowave_project::EXTENSION
        );
        match dialog()
            .set_title(tr("Save As"))
            .set_file_name(name)
            .save_file()
        {
            Some(path) => self.save_to(&path),
            None => false,
        }
    }

    /// Save A Copy As…: writes the project elsewhere and keeps working in the current file.
    fn save_copy(&mut self) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            return crate::web::download(self);
        }
        let name = format!(
            "{} copy.{}",
            self.session.project.name,
            prowave_project::EXTENSION
        );
        match dialog()
            .set_title(tr("Save A Copy As"))
            .set_file_name(name)
            .save_file()
        {
            Some(path) => self.session.save_copy_to(&path),
            None => false,
        }
    }

    pub fn save_to(&mut self, path: &Path) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            return crate::web::save_to(self, path);
        }
        self.session.save_to(path)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;
    use crate::waker::Waker;

    pub(crate) fn app() -> App {
        crate::web_app::app(Project::demo())
    }

    #[test]
    fn playhead_and_selection_are_not_unsaved_changes() {
        let mut p = Project::demo();
        let before = content(&p);
        p.position_beats = 12.0;
        p.selected_track = 2;
        assert_eq!(content(&p), before);
        p.tempo += 1.0;
        assert_ne!(content(&p), before);
    }

    #[test]
    fn menu_entries_and_key_commands() {
        assert_eq!(FileCmd::from_menu("Save As…"), Some(FileCmd::SaveAs));
        assert_eq!(FileCmd::from_menu("Bounce"), None);
        assert_eq!(FileCmd::from_menu("Close Project"), Some(FileCmd::Close));
        let save_as = FileCmd::SaveAs.shortcut().unwrap();
        assert!(save_as.modifiers.shift && save_as.key == Key::S);
        assert!(!FileCmd::Save.shortcut().unwrap().modifiers.shift);
        assert_eq!(
            FileCmd::from_menu("Save A Copy As…"),
            Some(FileCmd::SaveCopy)
        );
        assert_eq!(FileCmd::from_menu("Revert to Saved"), Some(FileCmd::Revert));
        assert!(FileCmd::SaveCopy.shortcut().is_none() && FileCmd::OpenRecent.shortcut().is_none());
    }

    #[test]
    fn save_then_open_tracks_path_name_and_clean_state() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app();
        a.session.project.tempo = 97.0;
        assert_ne!(content(&a.session.project), a.session.saved);

        assert!(a.save_to(&dir.path().join("Night Drive")));
        let file = dir.path().join("Night Drive.prowave");
        assert_eq!(a.session.path.as_deref(), Some(file.as_path()));
        assert_eq!(a.session.project.name, "Night Drive");
        assert_eq!(content(&a.session.project), a.session.saved);

        let rev = a.session.project.song_rev;
        a.session.project.tempo = 120.0;
        a.open(&file, &ctx);
        assert_eq!(a.session.project.tempo, 97.0);
        assert_ne!(
            a.session.project.song_rev, rev,
            "engine must rebuild the song"
        );
        assert_eq!(content(&a.session.project), a.session.saved);
    }

    #[test]
    fn new_with_unsaved_changes_asks_first() {
        let ctx = egui::Context::default();

        let mut clean = app();
        let rev = clean.session.project.song_rev;
        clean.run_file_cmd(FileCmd::New, &ctx);
        assert!(
            clean.session.ui.ask_save.is_none(),
            "nothing to lose, no prompt"
        );
        assert_ne!(
            clean.session.project.song_rev, rev,
            "New replaced the project"
        );

        let mut dirty = app();
        dirty.session.project.tempo += 1.0;
        let tracks = dirty.session.project.tracks.len();
        dirty.run_file_cmd(FileCmd::New, &ctx);
        assert_eq!(dirty.session.ui.ask_save, Some(FileCmd::New));
        assert_eq!(
            dirty.session.project.tracks.len(),
            tracks,
            "not replaced until answered"
        );

        // Drawing the prompt (nobody clicks) keeps it open.
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            dirty.show_save_prompt(ui.ctx())
        });
        out.textures_delta.clear();
        assert_eq!(dirty.session.ui.ask_save, Some(FileCmd::New));
    }

    #[test]
    fn save_commands_never_prompt() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut a = app();
        a.session.project.tempo += 1.0;
        a.save_to(&dir.path().join("x"));
        a.session.project.tempo += 1.0;
        a.run_file_cmd(FileCmd::Save, &ctx);
        assert!(a.session.ui.ask_save.is_none());
        assert_eq!(content(&a.session.project), a.session.saved);
    }

    #[test]
    fn open_failure_keeps_the_project_and_reports() {
        let mut a = app();
        let tracks = a.session.project.tracks.len();
        a.open(
            Path::new("does-not-exist.prowave"),
            &egui::Context::default(),
        );
        assert_eq!(a.session.project.tracks.len(), tracks);
        assert!(a.session.ui.status.is_some());
    }

    #[test]
    fn saving_and_opening_feed_open_recent_and_a_broken_file_is_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app();
        assert!(a.save_to(&dir.path().join("One")));
        assert!(a.save_to(&dir.path().join("Two")));
        let (one, two) = (
            dir.path().join("One.prowave"),
            dir.path().join("Two.prowave"),
        );
        assert_eq!(a.session.ui.recent.paths(), [two.clone(), one.clone()]);

        a.open(&one, &ctx);
        assert_eq!(a.session.ui.recent.paths()[0], one);

        let bad = dir.path().join("Bad.prowave");
        std::fs::write(&bad, b"not a zip").unwrap();
        a.session.ui.recent.add(&bad);
        a.open(&bad, &ctx);
        assert!(!a.session.ui.recent.paths().contains(&bad));
        assert!(a
            .session
            .ui
            .status
            .as_deref()
            .unwrap()
            .starts_with("cannot open"));
    }

    #[test]
    fn open_recent_asks_before_discarding_changes() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app();
        assert!(a.save_to(&dir.path().join("Saved")));
        let file = dir.path().join("Saved.prowave");

        a.session.project.tempo = 61.0;
        a.session.ui.recent_pick = Some(file.clone());
        a.run_file_cmd(FileCmd::OpenRecent, &ctx);
        assert_eq!(a.session.ui.ask_save, Some(FileCmd::OpenRecent));
        assert_eq!(a.session.project.tempo, 61.0, "not replaced until answered");

        // "Don't Save": the pending project opens and the pick is used up.
        a.session.ui.ask_save = None;
        a.do_file_cmd(FileCmd::OpenRecent, &ctx);
        assert_ne!(a.session.project.tempo, 61.0);
        assert!(a.session.ui.recent_pick.is_none());
    }

    #[test]
    fn revert_needs_a_saved_file_and_a_confirmed_change() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app();
        a.run_file_cmd(FileCmd::Revert, &ctx);
        assert!(!a.session.ui.ask_revert);
        assert!(a
            .session
            .ui
            .status
            .as_deref()
            .unwrap()
            .contains("not been saved"));

        assert!(a.save_to(&dir.path().join("Song")));
        a.run_file_cmd(FileCmd::Revert, &ctx);
        assert!(!a.session.ui.ask_revert);
        assert!(a
            .session
            .ui
            .status
            .as_deref()
            .unwrap()
            .contains("no unsaved changes"));

        let saved_tempo = a.session.project.tempo;
        a.session.project.tempo += 10.0;
        a.run_file_cmd(FileCmd::Revert, &ctx);
        assert!(a.session.ui.ask_revert, "asks before throwing changes away");
        assert_eq!(a.session.project.tempo, saved_tempo + 10.0);

        a.revert(&ctx);
        assert_eq!(a.session.project.tempo, saved_tempo);
        assert_eq!(content(&a.session.project), a.session.saved);
    }

    #[test]
    fn save_a_copy_leaves_the_current_project_alone() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app();
        assert!(a.save_to(&dir.path().join("Original")));
        let (path, name) = (a.session.path.clone(), a.session.project.name.clone());
        let recent = a.session.ui.recent.paths().to_vec();

        a.session.project.tempo += 5.0;
        assert!(a.session.save_copy_to(&dir.path().join("Backup")));
        let copy = dir.path().join("Backup.prowave");
        assert!(copy.is_file());
        assert_eq!(
            (a.session.path.clone(), a.session.project.name.clone()),
            (path, name)
        );
        assert_ne!(
            content(&a.session.project),
            a.session.saved,
            "still has unsaved changes"
        );
        assert_eq!(a.session.ui.recent.paths(), recent.as_slice());

        // The copy holds the current state, tempo included.
        let (opened, _) = project_io::open_project(&copy, &Waker::default()).unwrap();
        assert_eq!(opened.tempo, a.session.project.tempo);
        assert_eq!(opened.name, "Backup");
    }

    #[test]
    fn an_edited_time_signature_is_saved_and_restored() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app();
        assert!(a
            .session
            .project
            .step_signature(crate::model::SigPart::Numerator, 2));
        assert!(a
            .session
            .project
            .step_signature(crate::model::SigPart::Denominator, 1));
        assert_eq!(a.session.project.sig, (6, 8));
        assert_ne!(
            content(&a.session.project),
            a.session.saved,
            "a new signature is an unsaved change"
        );

        assert!(a.save_to(&dir.path().join("Waltz")));
        a.session.project.sig = (4, 4);
        a.open(&dir.path().join("Waltz.prowave"), &ctx);
        assert_eq!(a.session.project.sig, (6, 8));
        assert_eq!(a.session.project.bar_len(0), 3.0);
    }
}

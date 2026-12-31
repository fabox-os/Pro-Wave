//! File > New… / Open… / Open Recent / Save / Save As… / Save A Copy As… / Revert to Saved:
//! native dialogs (rfd), key commands and the "save changes?" and "revert?" prompts.
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::start_screen::Template;
use crate::{project_io, App};
use egui::{Key, KeyboardShortcut, Modifiers};
use prowave_project::ProjectDoc;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileCmd {
    New,
    /// Closes the project and leaves a new, empty one.
    Close,
    Open,
    OpenFolder,
    ExportDawproject,
    Alternatives(crate::project_alternatives::Mode),
    Save,
    SaveAs,
    /// Writes the project to another file, which does not become the current one.
    SaveCopy,
    /// Writes a new standalone template archive without changing the open project.
    SaveTemplate,
    /// Choose a native project archive to instantiate as an untitled project.
    OpenTemplate,
    NewFromUserTemplate,
    /// Reloads the project from its file, after asking.
    Revert,
    /// Closes the window, after the "save changes?" question (see `tidemark`).
    Quit,
    /// Opens `UiState::recent_pick` (File > Open Recent).
    OpenRecent,
    /// Starts a new project from a template (Project Chooser).
    NewFrom(Template),
}

impl FileCmd {
    /// Save As before Save: egui ignores an extra Shift when matching Cmd+S.
    const ALL: [FileCmd; 4] = [FileCmd::SaveAs, FileCmd::Save, FileCmd::Open, FileCmd::New];

    /// Logic's key commands: Cmd+N, Cmd+O, Cmd+S, Shift+Cmd+S (Ctrl on Windows/Linux). The
    /// other commands are menu-only.
    pub fn shortcut(self) -> Option<KeyboardShortcut> {
        let (modifiers, key) = match self {
            FileCmd::New => (Modifiers::COMMAND, Key::N),
            FileCmd::Open => (Modifiers::COMMAND, Key::O),
            FileCmd::Save => (Modifiers::COMMAND, Key::S),
            FileCmd::SaveAs => (Modifiers::COMMAND | Modifiers::SHIFT, Key::S),
            FileCmd::OpenFolder
            | FileCmd::ExportDawproject
            | FileCmd::Alternatives(_)
            | FileCmd::Close
            | FileCmd::SaveCopy
            | FileCmd::SaveTemplate
            | FileCmd::OpenTemplate
            | FileCmd::NewFromUserTemplate
            | FileCmd::Revert
            | FileCmd::OpenRecent
            | FileCmd::NewFrom(_)
            | FileCmd::Quit => return None,
        };
        Some(KeyboardShortcut::new(modifiers, key))
    }

    /// The File menu entry that runs this command.
    pub fn from_menu(label: &str) -> Option<Self> {
        match label {
            "New…" => Some(FileCmd::New),
            "Close Project" => Some(FileCmd::Close),
            "Open…" => Some(FileCmd::Open),
            "Open Project Folder…" => Some(FileCmd::OpenFolder),
            "DAWproject (Audio/MIDI)…" => Some(FileCmd::ExportDawproject),
            "Save" => Some(FileCmd::Save),
            "Save As…" => Some(FileCmd::SaveAs),
            "Save A Copy As…" => Some(FileCmd::SaveCopy),
            "Save as Template…" => Some(FileCmd::SaveTemplate),
            "Revert to Saved" => Some(FileCmd::Revert),
            "Project Alternatives…" => Some(FileCmd::Alternatives(
                crate::project_alternatives::Mode::Manage,
            )),
            "New Alternative…" => Some(FileCmd::Alternatives(
                crate::project_alternatives::Mode::New,
            )),
            "Rename Alternative…" => Some(FileCmd::Alternatives(
                crate::project_alternatives::Mode::Rename,
            )),
            "Delete Alternative" => Some(FileCmd::Alternatives(
                crate::project_alternatives::Mode::Delete,
            )),
            _ => None,
        }
    }
}

/// The file command whose key command was pressed this frame, if any (consumes the keys).
pub fn pressed(ctx: &egui::Context) -> Option<FileCmd> {
    FileCmd::ALL.into_iter().find(|c| {
        c.shortcut()
            .is_some_and(|s| ctx.input_mut(|i| i.consume_shortcut(&s)))
    })
}

/// What gets saved, minus state that changes on its own (playhead, selected track), so that
/// playing or clicking around does not count as an unsaved change.
pub fn content(p: &Project) -> ProjectDoc {
    content_with_media(p).0
}

/// [`content`] and the audio files the document names.
pub fn content_with_media(p: &Project) -> (ProjectDoc, Vec<prowave_project::MediaFile>) {
    let (mut doc, media) = project_io::to_doc(p);
    doc.position_beats = 0.0;
    doc.selected_track = 0;
    for alternative in &mut doc.alternatives {
        alternative.arrangement.position_beats = 0.0;
        alternative.arrangement.selected_track = 0;
    }
    (doc, media)
}

fn save_dialog() -> rfd::AsyncFileDialog {
    rfd::AsyncFileDialog::new().add_filter(tr("Pro Wave Project"), &[prowave_project::EXTENSION])
}

/// File > Open's picker: Pro Wave projects, and Logic Pro bundles (which open as a new project).
fn open_dialog() -> rfd::AsyncFileDialog {
    rfd::AsyncFileDialog::new()
        .add_filter(tr("Pro Wave Project"), &[prowave_project::EXTENSION])
        .add_filter(tr("Logic Pro Project"), &["logicx"])
        .add_filter(tr("GarageBand Project"), &["band", "zip"])
        .add_filter("DAWproject", &["dawproject"])
}

/// Opens the system's file manager with `path` (the project file) selected.
pub fn reveal(path: &Path) -> std::io::Result<()> {
    reveal_command(path).spawn().map(|_| ())
}

/// The command that shows `path` in the file manager: Explorer selects the file, Finder
/// reveals it and `xdg-open` opens the folder that holds it.
fn reveal_command(path: &Path) -> std::process::Command {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("explorer");
        cmd.arg(format!("/select,{}", path.display()));
        cmd
    }
    #[cfg(target_os = "macos")]
    {
        let mut cmd = std::process::Command::new("open");
        cmd.arg("-R").arg(path);
        cmd
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut cmd = std::process::Command::new("xdg-open");
        cmd.arg(
            path.parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or(path),
        );
        cmd
    }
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
        if self.picker.busy() {
            self.ui.status = Some(tr("Complete or cancel the open file dialog.").into());
            return;
        }
        // Open first asks for the path. Unsaved changes are considered only after a selection.
        if matches!(
            cmd,
            FileCmd::Open | FileCmd::OpenFolder | FileCmd::OpenTemplate
        ) {
            self.do_file_cmd(cmd, ctx);
            ctx.request_repaint();
            return;
        }
        let discards = matches!(
            cmd,
            FileCmd::New
                | FileCmd::Close
                | FileCmd::Open
                | FileCmd::OpenFolder
                | FileCmd::OpenRecent
                | FileCmd::NewFrom(_)
                | FileCmd::NewFromUserTemplate
        );
        if cmd == FileCmd::Revert {
            self.request_revert();
        } else if discards && content(&self.project) != self.saved {
            self.ui.ask_save = Some(cmd);
        } else {
            self.do_file_cmd(cmd, ctx);
        }
        ctx.request_repaint();
    }

    fn do_file_cmd(&mut self, cmd: FileCmd, ctx: &egui::Context) {
        match cmd {
            FileCmd::New | FileCmd::Close => self.replace(Project::empty(), None),
            FileCmd::NewFrom(t) => self.replace(t.project(), None),
            FileCmd::NewFromUserTemplate => {
                if let Some(path) = self.ui.recent_pick.take() {
                    self.open_template(&path, ctx);
                }
            }
            FileCmd::OpenTemplate => {
                let mut dialog = rfd::AsyncFileDialog::new()
                    .set_title(tr("Open template file…"))
                    .add_filter(tr("Pro Wave Project"), &[prowave_project::EXTENSION]);
                if let Some(dir) = crate::start_screen::template_dir().filter(|d| d.is_dir()) {
                    dialog = dialog.set_directory(dir);
                }
                self.request_picker(
                    crate::file_picker::Action::OpenTemplate,
                    crate::file_picker::Mode::File,
                    dialog,
                );
            }
            FileCmd::SaveTemplate => self.request_save_template(),
            FileCmd::Open => self.request_picker(
                crate::file_picker::Action::Open,
                crate::file_picker::Mode::File,
                open_dialog().set_title(tr("Open Project")),
            ),
            FileCmd::OpenFolder => self.request_picker(
                crate::file_picker::Action::Open,
                crate::file_picker::Mode::Folder,
                rfd::AsyncFileDialog::new().set_title(tr("Open Project Folder…")),
            ),
            FileCmd::ExportDawproject => self.export_dawproject(),
            FileCmd::Alternatives(mode) => {
                if self.can_edit_alternatives() {
                    self.ui.alternatives.open(&self.project, mode);
                }
            }
            FileCmd::Save => {
                if let Some(path) = self.path.clone() {
                    self.save_to(&path);
                } else {
                    self.request_project_save(None);
                }
            }
            FileCmd::SaveAs => self.request_project_save(None),
            FileCmd::SaveCopy => self.request_save_copy(),
            FileCmd::OpenRecent => {
                if let Some(path) = self.ui.recent_pick.take() {
                    self.open(&path, ctx);
                }
            }
            FileCmd::Revert => self.revert(ctx),
            FileCmd::Quit => {
                self.tidemark.quit_confirmed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// The "Do you want to save the changes…?" prompt. Drawn by the app itself (not a system
    /// message box), so it looks the same everywhere and needs no helper program on Linux.
    pub fn show_save_prompt(&mut self, ctx: &egui::Context) {
        let Some(cmd) = self.ui.ask_save else {
            return;
        };
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique(("file", "save_prompt"))).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading("Pro Wave");
            ui.add_space(6.0);
            ui.label(trf(
                "Do you want to save the changes made to the project \"{}\"?",
                &[&self.project.name],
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
        self.ui.ask_save = None;
        let proceed = match answer {
            Answer::Save => {
                if let Some(path) = self.path.clone() {
                    self.save_to(&path)
                } else {
                    // The user's follow-on command is carried by this picker, not executed
                    // until a native archive was written successfully. Cancel is non-destructive.
                    self.request_project_save(Some(cmd));
                    ctx.request_repaint();
                    return;
                }
            }
            Answer::DontSave => true,
            Answer::Cancel => false,
        };
        if proceed {
            self.do_file_cmd(cmd, ctx);
        } else {
            self.ui.recent_pick = None;
        }
        ctx.request_repaint();
    }

    /// The "revert to the last saved version?" prompt, drawn like the save prompt.
    pub fn show_revert_prompt(&mut self, ctx: &egui::Context) {
        if !self.ui.ask_revert {
            return;
        }
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique(("file", "revert_prompt"))).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading("Pro Wave");
            ui.add_space(6.0);
            ui.label(trf(
                "Do you want to revert the project \"{}\" to the last saved version?",
                &[&self.project.name],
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
        self.ui.ask_revert = false;
        if revert {
            self.revert(ctx);
        }
        ctx.request_repaint();
    }

    /// Revert needs a saved file and something to throw away; otherwise it says why not.
    fn request_revert(&mut self) {
        if self.path.is_none() {
            self.ui.status =
                Some(tr("nothing to revert to: the project has not been saved yet").into());
        } else if content(&self.project) == self.saved {
            self.ui.status = Some(tr("no unsaved changes to revert").into());
        } else {
            self.ui.ask_revert = true;
        }
    }

    /// Reloads the project from its file, dropping unsaved changes (no prompt).
    fn revert(&mut self, ctx: &egui::Context) {
        if let Some(path) = self.path.clone() {
            self.open(&path, ctx);
        }
    }

    /// Opens `path`, replacing the current project (no prompt; callers ask first). A Logic Pro
    /// bundle opens as a new project that has no file yet.
    pub fn open(&mut self, path: &Path, ctx: &egui::Context) {
        if crate::dawproject_ui::is_project(path) {
            self.open_dawproject(path, ctx);
            return;
        }
        if crate::logicx::is_bundle(path) {
            self.open_logicx(path, ctx);
            return;
        }
        if crate::garageband::is_bundle(path) || path.is_dir() {
            match crate::garageband::new_project(path, ctx) {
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
            return;
        }
        match project_io::open_project(path, ctx) {
            Ok((p, warnings)) => {
                self.replace(p, Some(path.to_path_buf()));
                self.ui.recent.add(path);
                if !warnings.is_empty() {
                    self.ui.status = Some(trf("missing media: {}", &[&warnings.join(", ")]));
                }
            }
            Err(e) => {
                self.ui.recent.remove(path);
                self.ui.status = Some(trf("cannot open {}: {}", &[&path.display(), &e]));
            }
        }
    }

    /// Makes a new project from a Logic Pro bundle. The project has no file, so Save asks where
    /// to put it: the bundle is never written to.
    fn open_logicx(&mut self, path: &Path, ctx: &egui::Context) {
        match crate::logicx::new_project(path, ctx) {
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

    /// Open a template without ever making its archive the destination of Save. Each open
    /// extracts its embedded media into a distinct session folder, just like a native project.
    fn open_template(&mut self, path: &Path, ctx: &egui::Context) {
        match project_io::open_project(path, ctx) {
            Ok((mut p, warnings)) => {
                p.name = "Untitled".into();
                p.position_beats = 0.0;
                p.selected_track = 0;
                p.playing = false;
                p.recording = false;
                p.counting_in = false;
                self.replace(p, None);
                self.ui.status = if warnings.is_empty() {
                    None
                } else {
                    Some(trf("missing media: {}", &[&warnings.join(", ")]))
                };
            }
            Err(e) => self.ui.status = Some(trf("cannot open {}: {}", &[&path.display(), &e])),
        }
    }

    fn request_save_template(&mut self) {
        let title = format!("{}.{}", self.project.name, prowave_project::EXTENSION);
        let mut dialog = rfd::AsyncFileDialog::new()
            .set_title(tr("Save as Template…"))
            .add_filter(tr("Pro Wave Project"), &[prowave_project::EXTENSION])
            .set_file_name(title);
        if let Some(dir) = crate::start_screen::template_dir() {
            if std::fs::create_dir_all(&dir).is_ok() {
                dialog = dialog.set_directory(dir);
            }
        }
        self.request_picker(
            crate::file_picker::Action::SaveTemplate,
            crate::file_picker::Mode::Save,
            dialog,
        );
    }

    /// Publish an independent native archive, preserving embedded media and the current
    /// project's dirty state, path, title and recent list. No clobber even if the native
    /// picker supplied a path with the wrong extension or another process created it.
    pub(crate) fn save_template_to(&mut self, path: &Path) -> bool {
        let mut path = path.to_path_buf();
        if path.extension().and_then(|e| e.to_str()) != Some(prowave_project::EXTENSION) {
            path.set_extension(prowave_project::EXTENSION);
        }
        let result = (|| -> Result<(), String> {
            if path.exists() || std::fs::symlink_metadata(&path).is_ok() {
                return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists).to_string());
            }
            let parent = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let stage = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
            let archive = stage.path().join("template.prowave");
            let (mut doc, media) = content_with_media(&self.project);
            doc.name = "Untitled".into();
            prowave_project::save(&archive, &doc, &media).map_err(|e| e.to_string())?;
            tempfile::TempPath::try_from_path(archive)
                .map_err(|e| e.to_string())?
                .persist_noclobber(&path)
                .map_err(|e| e.to_string())?;
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.ui.status = Some(trf("saved {}", &[&path.display()]));
                if let Some(chooser) = &mut self.ui.chooser {
                    chooser.refresh_user_templates();
                }
                true
            }
            Err(e) => {
                self.ui.status = Some(trf("cannot save {}: {}", &[&path.display(), &e]));
                false
            }
        }
    }

    /// Queue the Save As picker without blocking the GUI. A pending action (e.g. opening
    /// another project) is authorized only after the actual save succeeds.
    fn request_project_save(&mut self, after: Option<FileCmd>) {
        let name = format!("{}.{}", self.project.name, prowave_project::EXTENSION);
        self.request_picker(
            crate::file_picker::Action::SaveProject(after),
            crate::file_picker::Mode::Save,
            save_dialog().set_title(tr("Save As")).set_file_name(name),
        );
    }

    pub(crate) fn complete_project_save(
        &mut self,
        path: Option<PathBuf>,
        after: Option<FileCmd>,
        ctx: &egui::Context,
    ) {
        let saved = path.as_deref().is_some_and(|path| self.save_to(path));
        if let Some(cmd) = after {
            if saved {
                self.do_file_cmd(cmd, ctx);
            } else {
                self.ui.recent_pick = None;
            }
        }
        ctx.request_repaint();
    }

    /// The copy is a separate archive and never changes the current project's path.
    fn request_save_copy(&mut self) {
        let name = format!("{} copy.{}", self.project.name, prowave_project::EXTENSION);
        self.request_picker(
            crate::file_picker::Action::SaveCopy,
            crate::file_picker::Mode::Save,
            save_dialog()
                .set_title(tr("Save A Copy As"))
                .set_file_name(name),
        );
    }

    /// Writes the project to `path` without making it the current file: the title, the unsaved
    /// state and Open Recent stay as they were.
    pub fn save_copy_to(&mut self, path: &Path) -> bool {
        match project_io::save_project(&self.project, path) {
            Ok(path) => {
                self.ui.status = Some(trf("saved a copy: {}", &[&path.display()]));
                true
            }
            Err(e) => {
                self.ui.status = Some(trf("cannot save {}: {}", &[&path.display(), &e]));
                false
            }
        }
    }

    pub fn save_to(&mut self, path: &Path) -> bool {
        match project_io::save_project(&self.project, path) {
            Ok(path) => {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    self.project.name = stem.to_string();
                }
                self.ui.recent.add(&path);
                self.path = Some(path);
                self.saved = content(&self.project);
                self.tidemark_drop();
                self.ui.status = None;
                true
            }
            Err(e) => {
                self.ui.status = Some(trf("cannot save {}: {}", &[&path.display(), &e]));
                false
            }
        }
    }

    /// Swaps in a whole new project and resets editor state that indexes into the old one.
    pub(crate) fn replace(&mut self, mut p: Project, path: Option<PathBuf>) {
        // A new song revision makes `EngineSync` rebuild and swap the engine's song.
        p.song_rev = self.project.song_rev.wrapping_add(1);
        // An AI client opted in to the previous project only.
        self.mcp_bridge = None;
        self.ui.mcp_enabled = false;
        if let Some(sync) = self.sync.as_mut() {
            sync.reset_vst3_instruments();
        }
        self.project = p;
        self.path = path;
        self.saved = content(&self.project);
        self.tidemark_drop();
        self.ui.reset_views();
        // Undo stays within one project.
        self.history.reset(&self.project);
        // A project is open now, so the Project Chooser has done its job.
        self.ui.chooser = None;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;

    #[cfg(target_os = "windows")]
    #[test]
    fn the_file_manager_command_selects_the_project_file() {
        let cmd = reveal_command(Path::new(r"C:\Music\song.prowave"));
        assert_eq!(
            cmd.get_program(),
            std::ffi::OsStr::new("explorer"),
            "Explorer selects the file"
        );
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, [r"/select,C:\Music\song.prowave"]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_file_manager_command_reveals_the_project_file() {
        let cmd = reveal_command(Path::new("/Users/me/Music/song.prowave"));
        assert_eq!(cmd.get_program(), std::ffi::OsStr::new("open"));
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, ["-R", "/Users/me/Music/song.prowave"]);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn the_file_manager_command_opens_the_project_folder() {
        let cmd = reveal_command(Path::new("/home/me/Music/song.prowave"));
        assert_eq!(cmd.get_program(), std::ffi::OsStr::new("xdg-open"));
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, ["/home/me/Music"]);
    }

    pub(crate) fn app() -> App {
        let project = Project::demo();
        App {
            mcp_bridge: None,
            picker: crate::file_picker::Picker::default(),
            saved: content(&project),
            semaphore: crate::semaphore::Semaphore::default(),
            tidemark: crate::tidemark::Tidemark::off(),
            history: crate::undo::History::new(&project),
            project,
            ui: crate::UiState::new(),
            sync: None,
            bounce: None,
            region_bounce: None,
            path: None,
            native_menu: None,
            bench: None,
            shots: None,
            shot: None,
            shot_exit: Default::default(),
            frames_since_record: 0,
            midi: None,
            controllers: Default::default(),
            edisyn: Default::default(),
            midi_out: None,
            mtc_in: None,
            clock_in: crate::clock_in::ClockIn::default(),
            clock_follow: crate::clock_follow::ClockFollower::default(),
            chase: crate::mtc_in::Chase::default(),
            updater: crate::updater::Updater::new(),
        }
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
        assert!(save_as.modifiers.shift && save_as.logical_key == Key::S);
        assert!(!FileCmd::Save.shortcut().unwrap().modifiers.shift);
        assert_eq!(
            FileCmd::from_menu("Save A Copy As…"),
            Some(FileCmd::SaveCopy)
        );
        assert_eq!(FileCmd::from_menu("Revert to Saved"), Some(FileCmd::Revert));
        assert!(FileCmd::SaveCopy.shortcut().is_none() && FileCmd::OpenRecent.shortcut().is_none());
    }

    #[test]
    fn user_template_menu_save_reopen_embeds_media_and_does_not_replace_project() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app();
        let wav = dir.path().join("template-audio.wav");
        crate::project_io::tests::write_wav(&wav);
        crate::import::import_audio(&mut a.project, &wav, &ctx).unwrap();
        let source = dir.path().join("Source.prowave");
        assert!(a.save_to(&source));
        let original = std::fs::read(&source).unwrap();
        a.project.tempo = 111.0;
        a.project.position_beats = 12.0;
        let current = content(&a.project);
        let saved = a.saved.clone();
        let recent = a.ui.recent.paths().to_vec();
        assert!(crate::menus::enabled(
            "Save as Template…",
            &a.project,
            &a.ui
        ));
        crate::menus::apply("Save as Template…", &mut a.project, &mut a.ui);
        assert_eq!(a.ui.file_cmd.take(), Some(FileCmd::SaveTemplate));
        // Simulate the native picker's completion; the OS dialog itself needs a desktop.
        let template = dir.path().join("My Template.prowave");
        a.complete_picker(
            crate::file_picker::Action::SaveTemplate,
            Some(template.clone()),
            &ctx,
        );
        let archive = std::fs::read(&template).unwrap();
        assert_eq!(a.path.as_deref(), Some(source.as_path()));
        assert_eq!(a.saved, saved);
        assert_eq!(content(&a.project), current);
        assert_eq!(a.ui.recent.paths(), recent);
        assert_eq!(std::fs::read(&source).unwrap(), original);
        // Extension normalization is also covered by no-clobber.
        assert!(!a.save_template_to(&dir.path().join("Source.other")));
        assert!(!a.save_template_to(&template));
        assert_eq!(std::fs::read(&source).unwrap(), original);
        assert_eq!(std::fs::read(&template).unwrap(), archive);

        // A selected template still goes through the unsaved-changes gate.
        a.complete_picker(crate::file_picker::Action::OpenTemplate, None, &ctx);
        assert_eq!(a.ui.ask_save, None);
        a.complete_picker(
            crate::file_picker::Action::OpenTemplate,
            Some(template.clone()),
            &ctx,
        );
        assert_eq!(a.ui.ask_save, Some(FileCmd::NewFromUserTemplate));
        assert_eq!(content(&a.project), current);
        a.ui.ask_save = None; // Answer Don't Save.
        a.do_file_cmd(FileCmd::NewFromUserTemplate, &ctx);
        assert_eq!(a.project.tempo, 111.0);
        assert_eq!(a.project.position_beats, 0.0);
        assert_eq!(a.project.name, "Untitled");
        assert!(a.path.is_none());
        assert_eq!(a.ui.recent.paths(), recent);
        assert_eq!(
            a.project.tracks[0].regions[0].notes.len(),
            current.tracks[0].regions[0].notes.len()
        );
        let audio = a.project.tracks.last().unwrap().regions[0]
            .audio
            .as_ref()
            .unwrap();
        assert_eq!(audio.file.read_stereo().unwrap().len(), 44_100);
        let first = crate::project_io::to_doc(&a.project).1[0].source.clone();
        assert_ne!(first, wav);
        a.open_template(&template, &ctx);
        assert_ne!(
            crate::project_io::to_doc(&a.project).1[0].source,
            first,
            "a new extraction per project"
        );
        assert!(a.path.is_none());
        a.project.tempo = 112.0;
        assert!(a.save_to(&dir.path().join("New Song.prowave")));
        assert_eq!(std::fs::read(&template).unwrap(), archive);
        assert_eq!(std::fs::read(&source).unwrap(), original);
    }

    #[test]
    fn save_then_open_tracks_path_name_and_clean_state() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app();
        a.project.tempo = 97.0;
        assert_ne!(content(&a.project), a.saved);

        assert!(a.save_to(&dir.path().join("Night Drive")));
        let file = dir.path().join("Night Drive.prowave");
        assert_eq!(a.path.as_deref(), Some(file.as_path()));
        assert_eq!(a.project.name, "Night Drive");
        assert_eq!(content(&a.project), a.saved);

        let rev = a.project.song_rev;
        a.project.tempo = 120.0;
        a.open(&file, &ctx);
        assert_eq!(a.project.tempo, 97.0);
        assert_ne!(a.project.song_rev, rev, "engine must rebuild the song");
        assert_eq!(content(&a.project), a.saved);
    }

    #[test]
    fn new_with_unsaved_changes_asks_first() {
        let ctx = egui::Context::default();

        let mut clean = app();
        let rev = clean.project.song_rev;
        clean.run_file_cmd(FileCmd::New, &ctx);
        assert!(clean.ui.ask_save.is_none(), "nothing to lose, no prompt");
        assert_ne!(clean.project.song_rev, rev, "New replaced the project");

        let mut dirty = app();
        dirty.project.tempo += 1.0;
        let tracks = dirty.project.tracks.len();
        dirty.run_file_cmd(FileCmd::New, &ctx);
        assert_eq!(dirty.ui.ask_save, Some(FileCmd::New));
        assert_eq!(
            dirty.project.tracks.len(),
            tracks,
            "not replaced until answered"
        );

        // Drawing the prompt (nobody clicks) keeps it open.
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            dirty.show_save_prompt(ui.ctx())
        });
        out.textures_delta.clear();
        assert_eq!(dirty.ui.ask_save, Some(FileCmd::New));
    }

    #[test]
    fn unnamed_dirty_project_saves_before_discarding_and_cancel_or_failure_do_not_discard() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut a = app();
        a.path = None;
        a.project.tempo = 117.0;
        a.project.name = "saved".into();
        let original = content(&a.project);
        a.run_file_cmd(FileCmd::Close, &ctx);
        assert_eq!(a.ui.ask_save, Some(FileCmd::Close));
        // Same pending action used by the Save answer of the modal.
        a.ui.ask_save = None;
        a.complete_project_save(None, Some(FileCmd::Close), &ctx);
        assert_eq!(content(&a.project), original);
        assert!(a.path.is_none());
        // A path below an ordinary file is guaranteed to fail the actual write.
        let blocker = dir.path().join("not-a-directory");
        std::fs::write(&blocker, b"x").unwrap();
        a.complete_project_save(Some(blocker.join("no.prowave")), Some(FileCmd::Close), &ctx);
        assert_eq!(content(&a.project), original);
        assert!(a.path.is_none());
        let path = dir.path().join("saved.prowave");
        a.complete_project_save(Some(path.clone()), Some(FileCmd::Close), &ctx);
        assert!(path.is_file());
        assert!(a.project.tracks.iter().all(|t| t.regions.is_empty()));
        assert!(a.path.is_none());
        // Reopening yields the original dirty project's content, not the new empty project.
        a.open(&path, &ctx);
        assert_eq!(content(&a.project), original);
    }

    #[test]
    fn save_commands_never_prompt() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut a = app();
        a.project.tempo += 1.0;
        a.save_to(&dir.path().join("x"));
        a.project.tempo += 1.0;
        a.run_file_cmd(FileCmd::Save, &ctx);
        assert!(a.ui.ask_save.is_none());
        assert_eq!(content(&a.project), a.saved);
    }

    #[test]
    fn open_failure_keeps_the_project_and_reports() {
        let mut a = app();
        let tracks = a.project.tracks.len();
        a.open(
            Path::new("does-not-exist.prowave"),
            &egui::Context::default(),
        );
        assert_eq!(a.project.tracks.len(), tracks);
        assert!(a.ui.status.is_some());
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
        assert_eq!(a.ui.recent.paths(), [two.clone(), one.clone()]);

        a.open(&one, &ctx);
        assert_eq!(a.ui.recent.paths()[0], one);

        let bad = dir.path().join("Bad.prowave");
        std::fs::write(&bad, b"not a zip").unwrap();
        a.ui.recent.add(&bad);
        a.open(&bad, &ctx);
        assert!(!a.ui.recent.paths().contains(&bad));
        assert!(a.ui.status.as_deref().unwrap().starts_with("cannot open"));
    }

    #[test]
    fn open_recent_asks_before_discarding_changes() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app();
        assert!(a.save_to(&dir.path().join("Saved")));
        let file = dir.path().join("Saved.prowave");

        a.project.tempo = 61.0;
        a.ui.recent_pick = Some(file.clone());
        a.run_file_cmd(FileCmd::OpenRecent, &ctx);
        assert_eq!(a.ui.ask_save, Some(FileCmd::OpenRecent));
        assert_eq!(a.project.tempo, 61.0, "not replaced until answered");

        // "Don't Save": the pending project opens and the pick is used up.
        a.ui.ask_save = None;
        a.do_file_cmd(FileCmd::OpenRecent, &ctx);
        assert_ne!(a.project.tempo, 61.0);
        assert!(a.ui.recent_pick.is_none());
    }

    #[test]
    fn revert_needs_a_saved_file_and_a_confirmed_change() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app();
        a.run_file_cmd(FileCmd::Revert, &ctx);
        assert!(!a.ui.ask_revert);
        assert!(a.ui.status.as_deref().unwrap().contains("not been saved"));

        assert!(a.save_to(&dir.path().join("Song")));
        a.run_file_cmd(FileCmd::Revert, &ctx);
        assert!(!a.ui.ask_revert);
        assert!(a
            .ui
            .status
            .as_deref()
            .unwrap()
            .contains("no unsaved changes"));

        let saved_tempo = a.project.tempo;
        a.project.tempo += 10.0;
        a.run_file_cmd(FileCmd::Revert, &ctx);
        assert!(a.ui.ask_revert, "asks before throwing changes away");
        assert_eq!(a.project.tempo, saved_tempo + 10.0);

        a.revert(&ctx);
        assert_eq!(a.project.tempo, saved_tempo);
        assert_eq!(content(&a.project), a.saved);
    }

    #[test]
    fn save_a_copy_leaves_the_current_project_alone() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app();
        assert!(a.save_to(&dir.path().join("Original")));
        let (path, name) = (a.path.clone(), a.project.name.clone());
        let recent = a.ui.recent.paths().to_vec();

        a.project.tempo += 5.0;
        assert!(a.save_copy_to(&dir.path().join("Backup")));
        let copy = dir.path().join("Backup.prowave");
        assert!(copy.is_file());
        assert_eq!((a.path.clone(), a.project.name.clone()), (path, name));
        assert_ne!(content(&a.project), a.saved, "still has unsaved changes");
        assert_eq!(a.ui.recent.paths(), recent.as_slice());

        // The copy holds the current state, tempo included.
        let (opened, _) = project_io::open_project(&copy, &egui::Context::default()).unwrap();
        assert_eq!(opened.tempo, a.project.tempo);
        assert_eq!(opened.name, "Backup");
    }

    #[test]
    fn an_edited_time_signature_is_saved_and_restored() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app();
        assert!(a
            .project
            .step_signature(crate::model::SigPart::Numerator, 2));
        assert!(a
            .project
            .step_signature(crate::model::SigPart::Denominator, 1));
        assert_eq!(a.project.sig, (6, 8));
        assert_ne!(
            content(&a.project),
            a.saved,
            "a new signature is an unsaved change"
        );

        assert!(a.save_to(&dir.path().join("Waltz")));
        a.project.sig = (4, 4);
        a.open(&dir.path().join("Waltz.prowave"), &ctx);
        assert_eq!(a.project.sig, (6, 8));
        assert_eq!(a.project.bar_len(0), 3.0);
    }
}

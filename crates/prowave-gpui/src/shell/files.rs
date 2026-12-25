//! The File commands: what they ask before they run, the system's file dialogs, the answers to
//! the prompts, files dropped on the window, and closing.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{App, Context, ExternalPaths, Task, Window};
use prowave_document::model::Project;
use prowave_studio::file_commands::FileCmd;
use prowave_studio::file_dialog::{FileAsk, FileDialogSpec, Picker};
use prowave_studio::session::Requests;
use prowave_studio::tidemark::Tidemark;

use super::{file_menu, Shell};

/// Puts up a file dialog; the task ends with the path chosen, `None` if cancelled.
pub type PickFile = Rc<dyn Fn(FileDialogSpec, &mut Window, &mut App) -> Task<Option<PathBuf>>>;

/// The system's own dialog.
pub(super) fn system_dialog(
    spec: FileDialogSpec,
    window: &mut Window,
    cx: &mut App,
) -> Task<Option<PathBuf>> {
    let mut dialog = rfd::AsyncFileDialog::new().set_parent(window);
    for (name, extensions) in &spec.filters {
        dialog = dialog.add_filter(name, extensions);
    }
    if let Some(title) = &spec.title {
        dialog = dialog.set_title(title);
    }
    if let Some(name) = spec.file_name {
        dialog = dialog.set_file_name(name);
    }
    let answer: Pin<Box<dyn Future<Output = Option<rfd::FileHandle>>>> = match spec.picker {
        Picker::OpenFile => Box::pin(dialog.pick_file()),
        Picker::OpenFolder => Box::pin(dialog.pick_folder()),
        Picker::SaveFile => Box::pin(dialog.save_file()),
    };
    cx.foreground_executor()
        .spawn(async move { answer.await.map(|file| file.path().to_path_buf()) })
}

/// An answer to the question on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    Save,
    DontSave,
    Revert,
    Recover,
    Discard,
    Cancel,
    /// The confirming button of the Library's dialogs.
    Confirm,
}

impl Shell {
    /// What the tick left to the window: the file dialogs and the updater.
    pub(super) fn handle_requests(
        &mut self,
        requests: Requests,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if requests.check_updates {
            self.check_for_updates();
        }
        if let Some(command) = requests.file {
            self.run_file_cmd(command, window, cx);
        }
        let asks = [
            requests.midi.map(|cmd| match cmd {
                prowave_document::midi_file::MidiCmd::Import => FileAsk::MidiImport,
                prowave_document::midi_file::MidiCmd::Export => FileAsk::MidiExport,
            }),
            requests.export_score.then_some(FileAsk::ScoreExport),
            requests.import.map(FileAsk::Import),
            requests.import_audio.then_some(FileAsk::ImportAudio),
            requests.open_band.then_some(FileAsk::OtherProjects),
        ];
        if let Some(ask) = asks.into_iter().flatten().next() {
            self.ask(ask, None, window, cx);
        }
    }

    /// Runs a File command. New, Open and Open Recent first ask what to do with unsaved
    /// changes, and Revert asks before throwing them away.
    pub(super) fn run_file_cmd(
        &mut self,
        command: FileCmd,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.asking {
            return;
        }
        if !self.session.ask_before(command) {
            self.do_file_cmd(command, window, cx);
        }
        self.acted(window, cx);
    }

    fn do_file_cmd(&mut self, command: FileCmd, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            FileCmd::New | FileCmd::Close => self.session.replace(Project::empty(), None),
            FileCmd::NewFrom(template) => self.session.replace(template.project(), None),
            FileCmd::Open => self.ask(FileAsk::Open, None, window, cx),
            FileCmd::Save => self.save(None, window, cx),
            FileCmd::SaveAs => self.ask(FileAsk::SaveAs, None, window, cx),
            FileCmd::SaveCopy => self.ask(FileAsk::SaveCopy, None, window, cx),
            FileCmd::OpenRecent => {
                if let Some(path) = self.session.ui.recent_pick.take() {
                    let waker = self.waker();
                    self.session.open(&path, &waker);
                }
            }
            FileCmd::NewFromSaved => {
                if let Some(path) = self.session.ui.recent_pick.take() {
                    let waker = self.waker();
                    self.session.new_from_saved(&path, &waker);
                }
            }
            FileCmd::Rename => self.session.rename_project(),
            FileCmd::Revert => self.revert(),
            FileCmd::Quit => {
                self.session.tidemark.quit_confirmed = true;
                if self.may_close(window, cx) {
                    window.remove_window();
                }
            }
        }
    }

    /// Reloads the project from its file, dropping unsaved changes.
    fn revert(&mut self) {
        if let Some(path) = self.session.path.clone() {
            let waker = self.waker();
            self.session.open(&path, &waker);
        }
    }

    /// Saves to the project's file, or asks for one, and then runs `then` if it saved.
    fn save(&mut self, then: Option<FileCmd>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.session.path.clone() else {
            self.ask(FileAsk::SaveAs, then, window, cx);
            return;
        };
        let saved = self.session.save_to(&path);
        self.after_save(saved, then, window, cx);
    }

    fn after_save(
        &mut self,
        saved: bool,
        then: Option<FileCmd>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match then {
            Some(command) if saved => self.do_file_cmd(command, window, cx),
            Some(_) => self.session.ui.recent_pick = None,
            None => {}
        }
    }

    /// Puts up the dialog for `ask` and, once it answers, does it, then `then`.
    pub(super) fn ask(
        &mut self,
        ask: FileAsk,
        then: Option<FileCmd>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.asking {
            return;
        }
        self.asking = true;
        let spec = ask.dialog(&self.session.project);
        let answer = (self.pick_file.clone())(spec, window, cx);
        cx.spawn_in(window, async move |shell, cx| {
            let path = answer.await;
            // The window may be gone.
            let _ = shell.update_in(cx, |shell, window, cx| {
                shell.asking = false;
                let waker = shell.waker();
                let done = path.is_some_and(|path| shell.session.file_chosen(ask, &path, &waker));
                shell.after_save(done, then, window, cx);
                shell.acted(window, cx);
            });
        })
        .detach();
        cx.notify();
    }

    /// Whether a question is on screen.
    pub(super) fn prompting(&self) -> bool {
        let ui = &self.session.ui;
        ui.ask_save.is_some()
            || self.sheet_open()
            || ui.ask_revert
            || ui.library.dialog.is_some()
            || ui.file_menu.print.dialog.is_some()
            || ui.file_menu.page.dialog.is_some()
            || ui.key_commands.memory.naming.is_some()
            || !self.session.tidemark.offers.is_empty()
            || file_menu::current(ui).is_some()
    }

    /// Escape on a question: the same as Cancel, where there is one.
    pub(super) fn cancel_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.session.ui.key_commands.memory.naming.is_some() {
            self.answer_naming(false, window, cx);
        } else if !self.cancel_print(window, cx)
            && (self.session.ui.ask_save.is_some() || !self.cancel_file_sheet(window, cx))
        {
            self.answer(Answer::Cancel, window, cx);
        }
    }

    pub(super) fn answer(&mut self, answer: Answer, window: &mut Window, cx: &mut Context<Self>) {
        if self.asking {
            return;
        }
        match answer {
            Answer::Save => {
                if let Some(command) = self.session.ui.ask_save.take() {
                    self.save(Some(command), window, cx);
                }
            }
            Answer::DontSave => {
                if let Some(command) = self.session.ui.ask_save.take() {
                    self.do_file_cmd(command, window, cx);
                }
            }
            Answer::Revert => {
                if std::mem::take(&mut self.session.ui.ask_revert) {
                    self.revert();
                }
            }
            Answer::Recover => {
                let waker = self.waker();
                self.session.recover_offer(&waker);
            }
            Answer::Discard => self.session.discard_offer(),
            Answer::Confirm => {
                let session = &mut self.session;
                prowave_studio::library::actions::confirm(&session.project, &mut session.ui);
                // A name that was refused stays to be put right.
                self.focus_patch_name(window, cx);
            }
            // The recovery question has no Cancel.
            Answer::Cancel => {
                self.session.ui.library.dialog = None;
                if self.session.ui.ask_save.take().is_some() {
                    self.session.ui.recent_pick = None;
                }
                self.session.ui.ask_revert = false;
            }
        }
        window.focus(&self.focus, cx);
        self.acted(window, cx);
    }

    /// The window was asked to close (its close button, Quit): with unsaved changes it may not
    /// yet, and the "save changes?" question is asked first.
    pub fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.asking {
            return false;
        }
        if !self.session.close_requested() {
            self.tick(window, cx);
            return false;
        }
        self.shut_down();
        true
    }

    /// Lets go of the devices, and of the recovery copies of a run that ends well.
    pub(super) fn shut_down(&mut self) {
        self.session.sync = None;
        self.session.midi_out = None;
        self.session.midi = None;
        self.session.mtc_in = None;
        self.session.tidemark = Tidemark::off();
    }

    /// Files dropped on the window go into the project.
    pub(super) fn files_dropped(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.asking || self.prompting() {
            return;
        }
        // An open instrument window takes its own files first.
        for path in paths.paths() {
            let (p, s) = (&mut self.session.project, &mut self.session.ui);
            if !prowave_studio::instruments::drop_file(p, s, path) {
                self.driver.dropped.push(path.clone());
            }
        }
        self.acted(window, cx);
    }
}

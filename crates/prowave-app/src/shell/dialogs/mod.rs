//! Project Settings, Measure Recording Delay, the Key Commands window and the windows about
//! tracks. Those that float are floating windows of the shell; New Tracks and Create Track
//! Stack are sheets over the main window, as Logic's are.

mod audio;
mod keys;
mod settings;
mod sheets;
mod tracks;
pub(in crate::shell) mod widgets;

use gpui::{AppContext, Context, Div, KeyDownEvent, Window};
use prowave_document::i18n::tr;
use prowave_studio::keys::dispatch::Press;
use prowave_studio::project_settings::{follow_audio_tab, MAX_NAME_CHARS};
use prowave_studio::track_dialogs::{TrackDialog, MAX_TRACK_NAME};
use prowave_studio::ViewState;
use prowave_ui_kit::{typing_in_field, CommitBy, TextField, TextFieldEvent};

use super::panel_view::ShellPanel;
use super::{Look, Shell};

pub(super) use sheets::overlay as sheet;
pub(super) use widgets::Typing;

/// The most characters typed in the search field and as a preset's name.
const MAX_TEXT: usize = 64;

/// Which of these floating windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogKind {
    Settings,
    RecordingDelay,
    KeyCommands,
    RenameTrack,
    TrackColor,
    TrackIcon,
    TrackHeader,
    /// View > Show Colors.
    Colors,
}

impl DialogKind {
    /// What the panel is known by.
    pub(super) fn id(self) -> &'static str {
        match self {
            DialogKind::Settings => "project-settings",
            DialogKind::RecordingDelay => "recording-delay",
            DialogKind::KeyCommands => "key-commands",
            DialogKind::RenameTrack => "rename-track",
            DialogKind::TrackColor => "track-color",
            DialogKind::TrackIcon => "track-icon",
            DialogKind::TrackHeader => "track-header-setup",
            DialogKind::Colors => "colors",
        }
    }

    /// The window's title while the view state asks for it.
    pub(super) fn wanted(self, s: &ViewState) -> Option<String> {
        let dialog = s.track_dialog.as_ref();
        let (open, title) = match self {
            DialogKind::Settings => (s.settings_tab.is_some(), "Project Settings"),
            DialogKind::RecordingDelay => (s.recording_delay.window, "Measure Recording Delay"),
            DialogKind::KeyCommands => (s.key_commands.open, "Logic-style Key Commands…"),
            DialogKind::RenameTrack => (
                matches!(dialog, Some(TrackDialog::Rename { .. })),
                "Rename Track",
            ),
            DialogKind::TrackColor => (
                matches!(dialog, Some(TrackDialog::Color { .. })),
                "Assign Track Color…",
            ),
            DialogKind::TrackIcon => (
                matches!(dialog, Some(TrackDialog::Icon { .. })),
                "Assign Track Icon…",
            ),
            DialogKind::TrackHeader => (
                dialog == Some(&TrackDialog::Header),
                "Configure Track Header…",
            ),
            DialogKind::Colors => (s.show_colors, "Colours"),
        };
        open.then(|| tr(title).to_string())
    }

    /// The window was closed: the view state no longer asks for it.
    pub(super) fn closed(self, s: &mut ViewState) {
        match self {
            DialogKind::Settings => s.settings_tab = None,
            DialogKind::RecordingDelay => s.recording_delay.window = false,
            DialogKind::KeyCommands => s.key_commands.open = false,
            // A window of another kind may have taken this one's place.
            DialogKind::RenameTrack
            | DialogKind::TrackColor
            | DialogKind::TrackIcon
            | DialogKind::TrackHeader => {
                if self.wanted(s).is_some() {
                    s.track_dialog = None;
                }
            }
            DialogKind::Colors => s.show_colors = false,
        }
    }

    /// The content size in points, and the least.
    pub(super) fn size(self) -> ((f32, f32), (f32, f32)) {
        match self {
            DialogKind::Settings => ((560.0, 390.0), (520.0, 260.0)),
            DialogKind::RecordingDelay => ((380.0, 230.0), (360.0, 200.0)),
            DialogKind::KeyCommands => ((780.0, 560.0), (660.0, 320.0)),
            DialogKind::RenameTrack => ((320.0, 90.0), (320.0, 90.0)),
            DialogKind::TrackColor => ((284.0, 160.0), (284.0, 160.0)),
            DialogKind::TrackIcon => ((300.0, 200.0), (300.0, 200.0)),
            DialogKind::TrackHeader => ((300.0, 172.0), (300.0, 172.0)),
            DialogKind::Colors => ((348.0, 144.0), (348.0, 144.0)),
        }
    }
}

impl Shell {
    /// Keeps these windows in step with the session after a tick.
    pub(super) fn follow_dialogs(&mut self) {
        let tracks = self.session.project.tracks.len();
        let s = &mut self.session.ui;
        // A dialog about a track that is gone just closes.
        if s.track_dialog
            .as_ref()
            .and_then(TrackDialog::track)
            .is_some_and(|t| t >= tracks)
        {
            s.track_dialog = None;
        }
        if !s.key_commands.open {
            s.key_commands.learning = None;
            s.key_commands.pending = None;
        }
        follow_audio_tab(s);
        s.recording_delay.poll();
        let channels = s.mixer.inputs.channels().max(1);
        s.recording_delay.channel = s.recording_delay.channel.min(channels - 1);
        if !(s.settings_tab.is_some() || s.new_track.open) {
            self.typing_figure = None;
        }
    }

    /// The keys a command waiting to be learnt or a sheet takes. Returns whether this one was
    /// taken.
    pub(super) fn dialog_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.session.ui.key_commands.is_capturing() {
            let mac = cfg!(target_os = "macos");
            let press: Option<Press> = super::keys::press_of(&event.keystroke, event.is_held, mac);
            if let Some(press) = press {
                self.session.ui.key_commands.capture(&[press]);
                self.acted(window, cx);
            }
            return true;
        }
        if !self.sheet_open() {
            return false;
        }
        match event.keystroke.key.as_str() {
            "escape" => {
                self.close_sheet(window, cx);
                true
            }
            // In a field, Return first gives the field's figure.
            "enter" if !typing_in_field(window, cx) => {
                self.create_from_sheet(window, cx);
                true
            }
            _ => false,
        }
    }
}

/// What a field of one of these windows does with its text: `Some` when the edit is over.
type Take = fn(&mut Shell, String, Option<CommitBy>, &mut Window, &mut Context<Shell>);

impl ShellPanel {
    /// Keeps the text fields of a window, and gives a figure being typed the keyboard.
    pub(super) fn follow_dialog(
        &mut self,
        kind: DialogKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shell = self.shell().clone();
        let s = &shell.read(cx).session;
        match kind {
            DialogKind::Settings => {
                let name = s.project.name.clone();
                let field = ("settings-name", MAX_NAME_CHARS, name);
                self.follow_text(0, field, take_project_name, window, cx);
            }
            DialogKind::KeyCommands => {
                let preset = s.ui.key_commands.preset_name.clone();
                let search = s.ui.key_commands.search.clone();
                let field = ("key-preset-name", MAX_TEXT, preset);
                self.follow_text(0, field, take_preset_name, window, cx);
                let field = ("key-search", MAX_TEXT, search);
                self.follow_text(1, field, take_search, window, cx);
            }
            DialogKind::RenameTrack => {
                let name = match &s.ui.track_dialog {
                    Some(TrackDialog::Rename { name, .. }) => name.clone(),
                    _ => return,
                };
                let first = self.fields.is_empty();
                let field = ("rename-track-name", MAX_TRACK_NAME, name);
                self.follow_text(0, field, tracks::take_name, window, cx);
                if let (true, Some((field, _))) = (first, self.fields.first()) {
                    focus_later(field.clone(), window, cx);
                }
            }
            _ => {}
        }
        let handle = window.window_handle();
        let typed = shell.update(cx, |shell, _| {
            let typing = shell.typing_figure.as_mut()?;
            (typing.window == handle && std::mem::take(&mut typing.fresh))
                .then(|| typing.field.clone())
        });
        if let Some(field) = typed {
            focus_later(field, window, cx);
        }
    }

    /// The field at place `at`, made on first use, showing `value` while it is not edited.
    fn follow_text(
        &mut self,
        at: usize,
        (name, limit, value): (&'static str, usize, String),
        take: Take,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.fields.len() == at {
            let field = cx.new(|cx| TextField::new(name, window, cx).limit(limit));
            let events = cx.subscribe_in(&field, window, move |panel, _, event, window, cx| {
                let (text, by) = match event {
                    TextFieldEvent::Changed(text) => (text.to_string(), None),
                    TextFieldEvent::Commit { text, by } => (text.to_string(), Some(*by)),
                    TextFieldEvent::Cancel => return,
                };
                panel.shell().update(cx, |shell, cx| {
                    take(shell, text, by, window, cx);
                    cx.notify();
                });
            });
            self.fields.push((field, events));
        }
        if let Some((field, _)) = self.fields.get(at) {
            let read = field.read(cx);
            if !read.is_editing() && read.text() != value {
                field.update(cx, |field, cx| field.set_text(&value, cx));
            }
        }
    }
}

/// Gives a field the keyboard with all of it selected, once it has been drawn.
fn focus_later(field: gpui::Entity<TextField>, window: &mut Window, cx: &mut Context<ShellPanel>) {
    cx.defer_in(window, move |_, window, cx| {
        field.update(cx, |field, cx| {
            field.select_all(cx);
            field.focus(window, cx);
        });
    });
}

fn take_project_name(
    shell: &mut Shell,
    name: String,
    by: Option<CommitBy>,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    shell.session.project.name = name;
    // A burst of typing is one undo step.
    match by {
        Some(_) => shell.acted(window, cx),
        None => shell.settle(window, cx),
    }
}

fn take_preset_name(
    shell: &mut Shell,
    name: String,
    _: Option<CommitBy>,
    _: &mut Window,
    _: &mut Context<Shell>,
) {
    shell.session.ui.key_commands.preset_name = name;
}

fn take_search(
    shell: &mut Shell,
    text: String,
    _: Option<CommitBy>,
    _: &mut Window,
    _: &mut Context<Shell>,
) {
    shell.session.ui.key_commands.search = text;
}

/// The content of one of these windows.
pub(super) fn content(
    look: &Look,
    kind: DialogKind,
    typing: Option<&Typing>,
    panel: &ShellPanel,
) -> Div {
    match kind {
        DialogKind::Settings => settings::content(look, typing, panel),
        DialogKind::RecordingDelay => audio::delay_window(look),
        DialogKind::KeyCommands => keys::content(look, panel),
        DialogKind::RenameTrack => tracks::rename(look, panel),
        DialogKind::TrackColor => tracks::color(look),
        DialogKind::TrackIcon => tracks::icons(look),
        DialogKind::TrackHeader => tracks::header(look),
        DialogKind::Colors => tracks::colors(look),
    }
}

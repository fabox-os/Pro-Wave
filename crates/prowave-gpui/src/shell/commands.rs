//! Carrying out a menu entry, and what a command leaves for the window to do.

use gpui::{Context, SharedString, Window};
use prowave_studio::window_commands::WindowCommand;
use prowave_studio::{alternatives_ui, menus};

use super::{menubar, Shell};

impl Shell {
    /// Runs the menu entry `id` (see [`menubar`]).
    pub fn pick(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Hiding and About do not wait for a question to be answered.
        if self.application_entry(id, window, cx) {
            return;
        }
        // A question on screen waits for its answer first.
        if self.asking || self.prompting() {
            return;
        }
        if id == menubar::QUIT {
            if self.may_close(window, cx) {
                window.remove_window();
            }
            return;
        }
        // The shell does not look for updates, so the setting is left alone.
        if id == "Check for Updates Automatically" {
            self.unavailable(id, window, cx);
            return;
        }
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        if let Some(entry) = id.strip_prefix("recent:") {
            match entry.parse::<usize>() {
                Ok(i) => {
                    if let Some(path) = s.recent.paths().get(i) {
                        s.recent_pick = Some(path.clone());
                        s.file_cmd = Some(prowave_studio::file_commands::FileCmd::OpenRecent);
                    }
                }
                Err(_) => s.recent.clear(),
            }
        } else if let Some(i) = id.strip_prefix("alternative:") {
            if let Ok(i) = i.parse() {
                alternatives_ui::show_alternative(p, s, i);
            }
        } else if menus::enabled(id, p, s) {
            menus::apply(id, p, s);
        }
        self.acted(window, cx);
    }

    /// Runs a menu entry once the event that chose it is over: it comes without the window.
    pub(super) fn later(&mut self, id: SharedString, cx: &mut Context<Self>) {
        let Some(window) = self.window else {
            return;
        };
        let shell = cx.entity();
        cx.defer(move |cx| {
            // The window may be closing.
            let _ = window.update(cx, |_, window, cx| {
                shell.update(cx, |shell, cx| shell.pick(&id, window, cx));
            });
        });
    }

    /// Full screen, Minimize, Zoom and Bring All to Front.
    pub(super) fn window_command(&mut self, window: &mut Window) {
        match self.session.ui.window_command.take() {
            Some(WindowCommand::FullScreen) => window.toggle_fullscreen(),
            Some(WindowCommand::Minimize) => window.minimize_window(),
            Some(WindowCommand::Zoom) => window.zoom_window(),
            Some(WindowCommand::Front) => window.activate_window(),
            None => {}
        }
    }
}

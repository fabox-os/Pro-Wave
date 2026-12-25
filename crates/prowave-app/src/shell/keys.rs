//! The keyboard: every press goes through the application's keymap, the user's
//! `key-commands.json` included, by the same dispatch as in the egui app.
//!
//! A command takes its key on the way down to the focused element, so nothing else sees it. A
//! key a focused control works with (Space, Return, the arrows…) goes to the control first, and
//! runs its command only if the control leaves it.

use gpui::{Context, KeyDownEvent, Keystroke, Window};
use prowave_studio::keys::dispatch::{Press, Presses};
use prowave_studio::keys::{Key, Modifiers};
use prowave_ui_kit::typing_in_field;

use super::Shell;

/// The keys that a shifted key of a US keyboard types: egui reports them with Shift.
const SHIFTED: &str = "?{}|:+!\"~_<>@#$%^&*()";

/// The press `keystroke` is for the key commands, as egui would report it.
pub(super) fn press_of(keystroke: &Keystroke, repeat: bool, mac: bool) -> Option<Press> {
    let m = keystroke.modifiers;
    let mut shift = m.shift;
    let name = keystroke.key.as_str();
    let key = match name {
        "up" => Key::ArrowUp,
        "down" => Key::ArrowDown,
        "left" => Key::ArrowLeft,
        "right" => Key::ArrowRight,
        "escape" => Key::Escape,
        "tab" => Key::Tab,
        "backspace" => Key::Backspace,
        "enter" => Key::Enter,
        "insert" => Key::Insert,
        "delete" => Key::Delete,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "space" => Key::Space,
        "menu" => Key::Menu,
        "xf86audioplay" => Key::MediaPlayPause,
        "xf86audiostop" => Key::MediaStop,
        "xf86audionext" => Key::MediaTrackNext,
        "xf86audioprev" => Key::MediaTrackPrevious,
        _ => {
            let mut chars = name.chars();
            let (Some(first), more) = (chars.next(), chars.next()) else {
                return None;
            };
            if more.is_none() && SHIFTED.contains(first) {
                shift = true;
                // The character's own name, or the key that types it.
                match first {
                    '<' => Key::Comma,
                    '>' => Key::Period,
                    '"' => Key::Quote,
                    '~' => Key::Backtick,
                    '_' => Key::Minus,
                    '@' => Key::Num2,
                    '#' => Key::Num3,
                    '$' => Key::Num4,
                    '%' => Key::Num5,
                    '^' => Key::Num6,
                    '&' => Key::Num7,
                    '*' => Key::Num8,
                    '(' => Key::Num9,
                    ')' => Key::Num0,
                    _ => Key::from_name(name)?,
                }
            } else if more.is_none() {
                Key::from_name(&first.to_uppercase().to_string())?
            } else {
                // F1 to F35.
                Key::from_name(&name.to_uppercase())?
            }
        }
    };
    let modifiers = Modifiers {
        alt: m.alt,
        ctrl: m.control,
        shift,
        mac_cmd: mac && m.platform,
        command: if mac { m.platform } else { m.control },
    };
    Some(Press {
        key,
        modifiers,
        repeat,
    })
}

/// Whether a focused control may work with the key: it has no Command or Control, and is one
/// that buttons, sliders, lists and fields use.
fn for_a_control(keystroke: &Keystroke) -> bool {
    let m = keystroke.modifiers;
    !m.control
        && !m.platform
        && matches!(
            keystroke.key.as_str(),
            "space"
                | "enter"
                | "up"
                | "down"
                | "left"
                | "right"
                | "home"
                | "end"
                | "pageup"
                | "pagedown"
                | "backspace"
                | "delete"
                | "escape"
        )
}

impl Shell {
    /// A key on its way to the focused element.
    pub(super) fn key_going_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        // Until the file dialog answers, the window does nothing.
        if self.asking {
            cx.stop_propagation();
            return;
        }
        if self.menu_open(window, cx) {
            return;
        }
        // A command waiting for its key, or a sheet.
        if self.dialog_key(event, window, cx) {
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
        // Musical Typing's letters play before anything takes them as a command.
        if self.typing_down(event, window, cx) {
            return;
        }
        // Escape lets go of what is being dragged.
        if key.key == "escape" && cx.stop_active_drag(window) {
            cx.stop_propagation();
            self.tracks.overlay.drop = None;
            return;
        }
        if self.prompting() {
            if key.key == "escape" {
                cx.stop_propagation();
                self.cancel_prompt(window, cx);
                return;
            }
        } else if self.chartroom_key(&key.key, window, cx)
            || (!key.modifiers.modified() && self.chooser_key(&key.key, window, cx))
        {
            cx.stop_propagation();
            return;
        } else if key.key == "escape" {
            if !typing_in_field(window, cx)
                && (self.escape_tool_window(window, cx) || self.escape_about(window, cx))
            {
                cx.stop_propagation();
                return;
            }
            self.driver.escape = true;
        }
        // The Event list's arrows, Home and End are key commands: the table that has the
        // keyboard after a click leaves them theirs.
        let listed = self.event_table_focused(window, cx);
        if listed || !self.focused_elsewhere(window, cx) || !for_a_control(key) {
            self.run_key(event, window, cx);
        }
    }

    /// A key the focused element left.
    pub(super) fn key_coming_up(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.asking || self.menu_open(window, cx) {
            return;
        }
        let key = &event.keystroke;
        if self.focused_elsewhere(window, cx)
            && for_a_control(key)
            && self.run_key(event, window, cx)
        {
            return;
        }
        // F10 opens the menu bar, as on Linux and Windows.
        if key.key == "f10" && !key.modifiers.modified() {
            if let Some(bar) = self.bar.clone() {
                cx.stop_propagation();
                window.defer(cx, move |window, cx| {
                    bar.update(cx, |bar, cx| bar.open_by_key(0, window, cx));
                });
            }
        }
        if key.key == "tab" && !key.modifiers.control && !key.modifiers.platform {
            cx.stop_propagation();
            if key.modifiers.shift {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
        }
    }

    /// The focus a window goes back to: none of its controls.
    pub(super) fn home_focus(&self, window: &Window) -> &gpui::FocusHandle {
        match self.panel_of(window) {
            Some(panel) => &panel.focus,
            None => &self.focus,
        }
    }

    fn focused_elsewhere(&self, window: &Window, cx: &Context<Self>) -> bool {
        let home = self.home_focus(window);
        window.focused(cx).is_some_and(|focus| focus != *home)
    }

    fn menu_open(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.bar
            .as_ref()
            .is_some_and(|bar| bar.read(cx).open_index().is_some())
            || self.host_of(window).read(cx).menu().is_some()
    }

    /// Runs the command of the key, if one can run now. Returns whether one did: nothing else
    /// sees the key then.
    fn run_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mac = cfg!(target_os = "macos");
        let Some(press) = press_of(&event.keystroke, event.is_held, mac) else {
            return false;
        };
        // The editor with the keyboard takes its own keys before the key commands, except
        // while the Step Input Keyboard is open, whose letters come first.
        let step = self.session.ui.key_commands.memory.step_input.open;
        let typing = self.prompting() || typing_in_field(window, cx);
        if !step && !typing && self.piano_key(press, window, cx) {
            cx.stop_propagation();
            window.prevent_default();
            return true;
        }
        // A score under the pointer deletes its selected note, not what else Delete does.
        if !typing && self.score_key(press, window, cx) {
            cx.stop_propagation();
            window.prevent_default();
            return true;
        }
        // As Delete on a list under the pointer, and the Event list's clipboard.
        if !typing && self.list_key(&press, window, cx) {
            cx.stop_propagation();
            window.prevent_default();
            return true;
        }
        if !typing && self.global_key(&press, window, cx) {
            cx.stop_propagation();
            window.prevent_default();
            return true;
        }
        let presses = Presses {
            pressed: vec![press],
            in_text: typing_in_field(window, cx),
            modal_open: self.prompting(),
        };
        let done = self.with_window_keys(|session| session.dispatch_keys(&presses));
        if done.taken.is_empty() {
            let taken = step && !typing && self.piano_key(press, window, cx);
            if taken {
                cx.stop_propagation();
                window.prevent_default();
            }
            return taken;
        }
        cx.stop_propagation();
        window.prevent_default();
        self.tick(window, cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(keys: &'static str, mac: bool) -> Option<Press> {
        press_of(&Keystroke::parse(keys).expect("a key name"), false, mac)
    }

    #[test]
    fn keys_read_as_egui_reports_them() {
        let z = press("ctrl-shift-z", false).expect("z");
        assert_eq!(z.key, Key::Z);
        assert!(z.modifiers.command && z.modifiers.ctrl && z.modifiers.shift);
        assert!(!z.modifiers.mac_cmd);
        let space = press("space", false).expect("space");
        assert_eq!((space.key, space.modifiers), (Key::Space, Modifiers::NONE));
        for (keys, key) in [
            ("enter", Key::Enter),
            (",", Key::Comma),
            ("f10", Key::F10),
            ("pageup", Key::PageUp),
            ("7", Key::Num7),
            ("[", Key::OpenBracket),
        ] {
            assert_eq!(press(keys, false).map(|p| p.key), Some(key), "{keys}");
        }
        for (keys, key) in [
            ("?", Key::Questionmark),
            ("<", Key::Comma),
            ("{", Key::OpenCurlyBracket),
        ] {
            let p = press(keys, false).expect(keys);
            assert_eq!((p.key, p.modifiers.shift), (key, true), "{keys}");
        }
        assert_eq!(press("é", false), None);
    }

    #[test]
    fn command_is_the_platform_key_on_a_mac_only() {
        let s = press("cmd-s", true).expect("s");
        assert!(s.modifiers.command && s.modifiers.mac_cmd && !s.modifiers.ctrl);
        let s = press("cmd-s", false).expect("s");
        assert!(!s.modifiers.command && !s.modifiers.mac_cmd);
        let s = press("ctrl-s", true).expect("s");
        assert!(s.modifiers.ctrl && !s.modifiers.command);
    }
}

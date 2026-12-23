//! Turns Pro Wave's own types into egui's, where the interface is drawn.
use crate::keys::{Key, Modifiers, Shortcut};
use crate::rgb::Rgb;
use crate::waker::Waker;
use egui::Color32;

pub trait ToColor32 {
    fn color32(self) -> Color32;
}

impl ToColor32 for Rgb {
    fn color32(self) -> Color32 {
        Color32::from_rgb(self.0, self.1, self.2)
    }
}

/// An opaque egui colour in the data's own colour type.
pub fn rgb(color: Color32) -> Rgb {
    Rgb(color.r(), color.g(), color.b())
}

pub trait ContextWaker {
    fn waker(&self) -> Waker;
}

impl ContextWaker for egui::Context {
    fn waker(&self) -> Waker {
        let ctx = self.clone();
        Waker::new(move |delay| ctx.request_repaint_after(delay))
    }
}

/// `None` for a key `Key` does not name, which a test keeps from happening.
pub fn own_key(key: egui::Key) -> Option<Key> {
    Key::from_name(key.name())
}

pub fn own_modifiers(m: egui::Modifiers) -> Modifiers {
    Modifiers {
        alt: m.alt,
        ctrl: m.ctrl,
        shift: m.shift,
        mac_cmd: m.mac_cmd,
        command: m.command,
    }
}

pub trait KeyText {
    /// The shortcut as menus print it.
    fn key_text(&self, shortcut: Shortcut) -> String;
}

impl KeyText for egui::Context {
    fn key_text(&self, shortcut: Shortcut) -> String {
        let Shortcut { modifiers: m, key } = shortcut;
        let modifiers = egui::Modifiers {
            alt: m.alt,
            ctrl: m.ctrl,
            shift: m.shift,
            mac_cmd: m.mac_cmd,
            command: m.command,
        };
        egui::Key::from_name(key.name()).map_or_else(String::new, |key| {
            self.format_shortcut(&egui::KeyboardShortcut::new(modifiers, key))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::piano_color::velocity_color;

    #[test]
    fn velocity_colours_are_the_ones_egui_mixes() {
        let green = Color32::from_rgb(60, 185, 70);
        let yellow = Color32::from_rgb(232, 200, 40);
        let red = Color32::from_rgb(216, 43, 40);
        for vel in 0..=127u8 {
            let t = f32::from(vel) / 127.0;
            let mixed = if t < 0.5 {
                green.lerp_to_gamma(yellow, t / 0.5)
            } else {
                yellow.lerp_to_gamma(red, ((t - 0.5) / 0.37).min(1.0))
            };
            assert_eq!(velocity_color(vel).color32(), mixed, "{vel}");
        }
    }

    #[test]
    fn keys_are_named_and_read_as_egui_names_and_reads_them() {
        assert_eq!(Key::ALL.len(), egui::Key::ALL.len());
        for &key in egui::Key::ALL {
            assert_eq!(own_key(key).map(Key::name), Some(key.name()), "{key:?}");
        }
        let spellings = [
            "⏷",
            "ArrowDown",
            "Down",
            "⏴",
            "ArrowLeft",
            "Left",
            "⏵",
            "ArrowRight",
            "Right",
            "⏶",
            "ArrowUp",
            "Up",
            "Escape",
            "Esc",
            "Tab",
            "Backspace",
            "Enter",
            "Return",
            "NumpadEnter",
            "Insert",
            "Delete",
            "Home",
            "End",
            "PageUp",
            "PageDown",
            "Copy",
            "Cut",
            "Paste",
            " ",
            "Space",
            ":",
            "Colon",
            ",",
            "Comma",
            "NumpadComma",
            "-",
            "−",
            "Minus",
            "NumpadSubtract",
            ".",
            "Period",
            "NumpadDecimal",
            "+",
            "Plus",
            "NumpadAdd",
            "=",
            "Equal",
            "Equals",
            "NumpadEqual",
            ";",
            "Semicolon",
            "\\",
            "Backslash",
            "/",
            "Slash",
            "NumpadDivide",
            "|",
            "Pipe",
            "?",
            "Questionmark",
            "!",
            "Exclamationmark",
            "[",
            "OpenBracket",
            "BracketLeft",
            "]",
            "CloseBracket",
            "BracketRight",
            "{",
            "OpenCurlyBracket",
            "}",
            "CloseCurlyBracket",
            "`",
            "Backtick",
            "Backquote",
            "Grave",
            "'",
            "Quote",
            "0",
            "Digit0",
            "Numpad0",
            "1",
            "Digit1",
            "Numpad1",
            "2",
            "Digit2",
            "Numpad2",
            "3",
            "Digit3",
            "Numpad3",
            "4",
            "Digit4",
            "Numpad4",
            "5",
            "Digit5",
            "Numpad5",
            "6",
            "Digit6",
            "Numpad6",
            "7",
            "Digit7",
            "Numpad7",
            "8",
            "Digit8",
            "Numpad8",
            "9",
            "Digit9",
            "Numpad9",
            "a",
            "A",
            "KeyA",
            "b",
            "B",
            "KeyB",
            "c",
            "C",
            "KeyC",
            "d",
            "D",
            "KeyD",
            "e",
            "E",
            "KeyE",
            "f",
            "F",
            "KeyF",
            "g",
            "G",
            "KeyG",
            "h",
            "H",
            "KeyH",
            "i",
            "I",
            "KeyI",
            "j",
            "J",
            "KeyJ",
            "k",
            "K",
            "KeyK",
            "l",
            "L",
            "KeyL",
            "m",
            "M",
            "KeyM",
            "n",
            "N",
            "KeyN",
            "o",
            "O",
            "KeyO",
            "p",
            "P",
            "KeyP",
            "q",
            "Q",
            "KeyQ",
            "r",
            "R",
            "KeyR",
            "s",
            "S",
            "KeyS",
            "t",
            "T",
            "KeyT",
            "u",
            "U",
            "KeyU",
            "v",
            "V",
            "KeyV",
            "w",
            "W",
            "KeyW",
            "x",
            "X",
            "KeyX",
            "y",
            "Y",
            "KeyY",
            "z",
            "Z",
            "KeyZ",
            "F1",
            "F2",
            "F3",
            "F4",
            "F5",
            "F6",
            "F7",
            "F8",
            "F9",
            "F10",
            "F11",
            "F12",
            "F13",
            "F14",
            "F15",
            "F16",
            "F17",
            "F18",
            "F19",
            "F20",
            "F21",
            "F22",
            "F23",
            "F24",
            "F25",
            "F26",
            "F27",
            "F28",
            "F29",
            "F30",
            "F31",
            "F32",
            "F33",
            "F34",
            "F35",
            "BrowserBack",
            "BrowserForward",
            "BrowserRefresh",
            "BrowserSearch",
            "BrowserHome",
            "BrowserFavorites",
            "BrowserStop",
            "MediaPlayPause",
            "MediaTrackNext",
            "MediaTrackPrevious",
            "MediaStop",
            "AudioVolumeMute",
            "AudioVolumeDown",
            "AudioVolumeUp",
            "LaunchMail",
            "LaunchApp1",
            "LaunchApp2",
            "ShiftLeft",
            "ShiftRight",
            "ControlLeft",
            "ControlRight",
            "AltLeft",
            "AltRight",
            "SuperLeft",
            "MetaLeft",
            "OSLeft",
            "SuperRight",
            "MetaRight",
            "OSRight",
            "IntlBackslash",
            "CapsLock",
            "NumLock",
            "ScrollLock",
            "PrintScreen",
            "Pause",
            "ContextMenu",
            "Menu",
            "Apps",
            "Fn",
            "FnLock",
            "Globe",
            "Eject",
            "Help",
            "Power",
            "Sleep",
            "Standby",
            "Clear",
        ];
        for text in spellings {
            let egui = egui::Key::from_name(text).map(egui::Key::name);
            assert!(egui.is_some(), "{text}");
            assert_eq!(Key::from_name(text).map(Key::name), egui, "{text}");
        }
    }
}

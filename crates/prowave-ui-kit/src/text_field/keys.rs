//! What a key means in a field, with the modifiers of macOS or of Windows and Linux.

use gpui::Modifiers;

/// Where the caret goes, or how far a deletion reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Move {
    PrevChar,
    NextChar,
    PrevWord,
    NextWord,
    /// The start and end of the line as it is shown.
    LineStart,
    LineEnd,
    Up,
    Down,
    PageUp,
    PageDown,
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    /// Move the caret; `true` takes the selection with it.
    Move(Move, bool),
    Delete(Move),
    SelectAll,
    Copy,
    Cut,
    Paste,
    Undo,
    Redo,
    Enter,
    Escape,
    /// `true` for Shift-Tab.
    Tab(bool),
}

/// The command of `key` (GPUI's name for it) with `mods`, or `None` if the field leaves the key
/// alone, which is how characters reach it as text.
pub(crate) fn command_for(key: &str, mods: Modifiers, mac: bool) -> Option<Command> {
    let plain = !mods.control && !mods.alt && !mods.platform;
    match key {
        "enter" => return plain.then_some(Command::Enter),
        "escape" => return (plain && !mods.shift).then_some(Command::Escape),
        "tab" => return plain.then_some(Command::Tab(mods.shift)),
        _ => {}
    }
    if mac {
        mac_command(key, mods)
    } else {
        other_command(key, mods)
    }
}

fn mac_command(key: &str, mods: Modifiers) -> Option<Command> {
    let Modifiers {
        control,
        alt,
        shift,
        platform: command,
        ..
    } = mods;
    // The Emacs keys every macOS text field has.
    if control && !alt && !command {
        let to = |m| Some(Command::Move(m, shift));
        return match key {
            "a" => to(Move::LineStart),
            "e" => to(Move::LineEnd),
            "f" => to(Move::NextChar),
            "b" => to(Move::PrevChar),
            "p" => to(Move::Up),
            "n" => to(Move::Down),
            "h" => Some(Command::Delete(Move::PrevChar)),
            "d" => Some(Command::Delete(Move::NextChar)),
            "k" => Some(Command::Delete(Move::LineEnd)),
            _ => None,
        };
    }
    if control || (alt && command) {
        return None;
    }
    let by = |plain, word, line| match (alt, command) {
        (true, _) => word,
        (_, true) => line,
        _ => plain,
    };
    let to = |m| Some(Command::Move(m, shift));
    match key {
        "left" => to(by(Move::PrevChar, Move::PrevWord, Move::LineStart)),
        "right" => to(by(Move::NextChar, Move::NextWord, Move::LineEnd)),
        "up" => to(by(Move::Up, Move::LineStart, Move::Start)),
        "down" => to(by(Move::Down, Move::LineEnd, Move::End)),
        "home" => to(if command {
            Move::Start
        } else {
            Move::LineStart
        }),
        "end" => to(if command { Move::End } else { Move::LineEnd }),
        "pageup" => to(Move::PageUp),
        "pagedown" => to(Move::PageDown),
        "backspace" => Some(Command::Delete(by(
            Move::PrevChar,
            Move::PrevWord,
            Move::LineStart,
        ))),
        "delete" => Some(Command::Delete(by(
            Move::NextChar,
            Move::NextWord,
            Move::LineEnd,
        ))),
        _ if command && !alt => edit_command(key, shift),
        _ => None,
    }
}

fn other_command(key: &str, mods: Modifiers) -> Option<Command> {
    let Modifiers {
        control,
        alt,
        shift,
        platform,
        ..
    } = mods;
    // AltGr arrives as Control with Alt, and types characters.
    if alt || platform {
        return None;
    }
    let by = |plain, word| if control { word } else { plain };
    let to = |m| Some(Command::Move(m, shift));
    match key {
        "left" => to(by(Move::PrevChar, Move::PrevWord)),
        "right" => to(by(Move::NextChar, Move::NextWord)),
        "up" if !control => to(Move::Up),
        "down" if !control => to(Move::Down),
        "home" => to(by(Move::LineStart, Move::Start)),
        "end" => to(by(Move::LineEnd, Move::End)),
        "pageup" if !control => to(Move::PageUp),
        "pagedown" if !control => to(Move::PageDown),
        "backspace" => Some(Command::Delete(by(Move::PrevChar, Move::PrevWord))),
        "delete" if shift && !control => Some(Command::Cut),
        "delete" => Some(Command::Delete(by(Move::NextChar, Move::NextWord))),
        "insert" if shift && !control => Some(Command::Paste),
        "insert" if control && !shift => Some(Command::Copy),
        "y" if control && !shift => Some(Command::Redo),
        _ if control => edit_command(key, shift),
        _ => None,
    }
}

/// The letters that go with Command or Control.
fn edit_command(key: &str, shift: bool) -> Option<Command> {
    match (key, shift) {
        ("a", false) => Some(Command::SelectAll),
        ("c", false) => Some(Command::Copy),
        ("x", false) => Some(Command::Cut),
        ("v", false) => Some(Command::Paste),
        ("z", false) => Some(Command::Undo),
        ("z", true) => Some(Command::Redo),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Keystroke;

    fn on(keys: &str, mac: bool) -> Option<Command> {
        // GPUI asks for a name that lives as long as the program.
        let keys: &'static str = Box::leak(keys.to_string().into_boxed_str());
        let k = Keystroke::parse(keys).expect(keys);
        command_for(&k.key, k.modifiers, mac)
    }

    #[test]
    fn words_and_lines_take_each_platform_s_modifiers() {
        use Command::{Delete, Move as To};
        assert_eq!(on("alt-left", true), Some(To(Move::PrevWord, false)));
        assert_eq!(on("cmd-left", true), Some(To(Move::LineStart, false)));
        assert_eq!(on("cmd-shift-right", true), Some(To(Move::LineEnd, true)));
        assert_eq!(on("cmd-up", true), Some(To(Move::Start, false)));
        assert_eq!(on("alt-backspace", true), Some(Delete(Move::PrevWord)));
        assert_eq!(on("cmd-backspace", true), Some(Delete(Move::LineStart)));
        assert_eq!(on("ctrl-a", true), Some(To(Move::LineStart, false)));
        assert_eq!(on("ctrl-left", false), Some(To(Move::PrevWord, false)));
        assert_eq!(
            on("ctrl-shift-right", false),
            Some(To(Move::NextWord, true))
        );
        assert_eq!(on("home", false), Some(To(Move::LineStart, false)));
        assert_eq!(on("ctrl-end", false), Some(To(Move::End, false)));
        assert_eq!(on("ctrl-backspace", false), Some(Delete(Move::PrevWord)));
        assert_eq!(on("ctrl-delete", false), Some(Delete(Move::NextWord)));
    }

    #[test]
    fn clipboard_and_undo_are_command_on_a_mac_and_control_elsewhere() {
        for (key, command) in [
            ("a", Command::SelectAll),
            ("c", Command::Copy),
            ("x", Command::Cut),
            ("v", Command::Paste),
            ("z", Command::Undo),
            ("shift-z", Command::Redo),
        ] {
            assert_eq!(on(&format!("cmd-{key}"), true), Some(command), "{key}");
            assert_eq!(on(&format!("ctrl-{key}"), false), Some(command), "{key}");
            assert_eq!(on(&format!("cmd-{key}"), false), None, "{key}");
        }
        assert_eq!(on("ctrl-y", false), Some(Command::Redo));
        assert_eq!(on("shift-insert", false), Some(Command::Paste));
    }

    #[test]
    fn characters_and_alt_gr_are_left_to_the_input_method() {
        for mac in [false, true] {
            for keys in ["a", "shift-a", "space", "-", "ctrl-alt-q", "cmd-s", "f5"] {
                assert_eq!(on(keys, mac), None, "{keys} {mac}");
            }
            assert_eq!(on("enter", mac), Some(Command::Enter));
            assert_eq!(on("shift-tab", mac), Some(Command::Tab(true)));
            assert_eq!(on("escape", mac), Some(Command::Escape));
        }
        assert_eq!(on("ctrl-tab", false), None);
        assert_eq!(on("ctrl-enter", false), None);
    }
}

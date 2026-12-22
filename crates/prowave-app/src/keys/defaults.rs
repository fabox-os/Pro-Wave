//! The keys Pro Wave starts with: Logic's default key commands where this app has the command.
use super::command::{Action, Command};
use egui::{Key, KeyboardShortcut, Modifiers};

const PLAIN: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const COMMAND: Modifiers = Modifiers::COMMAND;
const ALT_SHIFT: Modifiers = Modifiers {
    alt: true,
    shift: true,
    ctrl: false,
    mac_cmd: false,
    command: false,
};

/// `(command, modifiers, key)`; a command may appear twice to have two keys.
const TABLE: &[(&str, Modifiers, Key)] = &[
    ("Go to Beginning", PLAIN, Key::Enter),
    ("Go to Position…", PLAIN, Key::Slash),
    ("Create Marker", ALT, Key::Quote),
    ("Go to Next Marker", ALT, Key::Period),
    ("Go to Previous Marker", ALT, Key::Comma),
    ("Deselect All", SHIFT, Key::D),
    ("Select All", COMMAND, Key::A),
    ("Cut", COMMAND, Key::X),
    ("Copy", COMMAND, Key::C),
    ("Paste", COMMAND, Key::V),
    ("Delete", PLAIN, Key::Delete),
    ("Delete", PLAIN, Key::Backspace),
    ("Split at Playhead", COMMAND, Key::T),
    ("Join", COMMAND, Key::J),
    ("Delete Track", COMMAND, Key::Backspace),
    ("Show Colors", ALT, Key::C),
    ("Show Automation", PLAIN, Key::A),
    ("Show Piano Roll", PLAIN, Key::P),
    ("Zoom In", COMMAND, Key::ArrowRight),
    ("Zoom Out", COMMAND, Key::ArrowLeft),
    ("Record", PLAIN, Key::R),
    ("Logic-style Key Commands…", ALT, Key::K),
    ("transport.play_stop", PLAIN, Key::Space),
    ("transport.rewind_bar", PLAIN, Key::Comma),
    ("transport.forward_bar", PLAIN, Key::Period),
    ("transport.fast_rewind", SHIFT, Key::Comma),
    ("transport.fast_forward", SHIFT, Key::Period),
    ("transport.cycle", PLAIN, Key::C),
    ("transport.metronome", PLAIN, Key::K),
    ("transport.count_in", SHIFT, Key::K),
    ("transport.locators_by_selection", PLAIN, Key::U),
    ("track.mute", PLAIN, Key::M),
    ("track.solo", PLAIN, Key::S),
    ("track.next", PLAIN, Key::ArrowDown),
    ("track.previous", PLAIN, Key::ArrowUp),
    ("region.repeat", COMMAND, Key::R),
    ("region.mute", SHIFT, Key::M),
    ("region.loop", PLAIN, Key::L),
    ("region.transpose_up", ALT, Key::ArrowUp),
    ("region.transpose_down", ALT, Key::ArrowDown),
    ("region.octave_up", ALT_SHIFT, Key::ArrowUp),
    ("region.octave_down", ALT_SHIFT, Key::ArrowDown),
    ("region.nudge_left", ALT, Key::ArrowLeft),
    ("region.nudge_right", ALT, Key::ArrowRight),
    ("region.next", PLAIN, Key::ArrowRight),
    ("region.previous", PLAIN, Key::ArrowLeft),
    ("tool.pointer", PLAIN, Key::Escape),
    ("view.snap", COMMAND, Key::G),
    ("view.taller", COMMAND, Key::ArrowDown),
    ("view.shorter", COMMAND, Key::ArrowUp),
    ("piano.select_all", COMMAND, Key::A),
    ("piano.delete", PLAIN, Key::Delete),
    ("piano.delete", PLAIN, Key::Backspace),
    ("piano.quantize", PLAIN, Key::Q),
    ("piano.up", PLAIN, Key::ArrowUp),
    ("piano.down", PLAIN, Key::ArrowDown),
    ("piano.octave_up", SHIFT, Key::ArrowUp),
    ("piano.octave_down", SHIFT, Key::ArrowDown),
    ("piano.left", PLAIN, Key::ArrowLeft),
    ("piano.right", PLAIN, Key::ArrowRight),
    ("piano.pointer", PLAIN, Key::Escape),
    ("piano.pencil", PLAIN, Key::P),
    ("piano.brush", PLAIN, Key::B),
    ("piano.velocity", PLAIN, Key::V),
];

/// The keys command `c` has until the user changes them.
pub fn keys_of(c: &Command) -> Vec<KeyboardShortcut> {
    let mut keys: Vec<KeyboardShortcut> = TABLE
        .iter()
        .filter(|(id, ..)| *id == c.id)
        .map(|&(_, m, k)| KeyboardShortcut::new(m, k))
        .collect();
    if matches!(c.action, Action::Menu) {
        let mut add = |k: Option<KeyboardShortcut>| {
            if let Some(k) = k.filter(|k| !keys.contains(k)) {
                keys.push(k);
            }
        };
        add(crate::menus::shortcut(c.id));
        add(crate::menu_features::of(c.id).and_then(|f| (f.shortcut)(c.id)));
        // Ctrl+Y is Redo too on Windows and Linux.
        if c.id == "Redo" && !cfg!(target_os = "macos") {
            add(Some(KeyboardShortcut::new(COMMAND, Key::Y)));
        }
        // Cmd/Ctrl + = also comes as Plus on keyboards where = needs no Shift.
        if c.id == "Bigger Interface" {
            add(Some(KeyboardShortcut::new(COMMAND, Key::Plus)));
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_names_commands_that_exist() {
        for (id, ..) in TABLE {
            assert!(super::super::command::find(id).is_some(), "{id}");
        }
    }
}

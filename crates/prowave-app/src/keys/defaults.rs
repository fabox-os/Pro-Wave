//! The keys Pro Wave starts with: Logic's default key commands where this app has the command.
use super::command::{Action, Command};
use egui::{Key, KeyboardShortcut, Modifiers};

const PLAIN: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const COMMAND: Modifiers = Modifiers::COMMAND;
const ALT_SHIFT: Modifiers = Modifiers { shift: true, ..ALT };
const ALT_CMD: Modifiers = Modifiers {
    alt: true,
    ..COMMAND
};
const SHIFT_CMD: Modifiers = Modifiers {
    shift: true,
    ..COMMAND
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
    ("Delete Marker", ALT, Key::Delete),
    ("Delete Marker", ALT, Key::Backspace),
    ("Paste Replace", SHIFT_CMD, Key::V),
    ("Select Equal Regions", SHIFT, Key::E),
    ("Select Similar Regions", SHIFT, Key::S),
    ("Select Same Colored Regions", SHIFT, Key::C),
    ("New External MIDI Track", ALT_CMD, Key::X),
    ("Step Sequencer", COMMAND, Key::Num3),
    ("Piano Roll", COMMAND, Key::Num4),
    ("Score Editor", COMMAND, Key::Num5),
    ("Audio Editor", COMMAND, Key::Num6),
    ("Rename Track", SHIFT, Key::Enter),
    ("Create Track Stack…", SHIFT_CMD, Key::D),
    ("Release Track Stack", SHIFT_CMD, Key::U),
    ("Delete Take", ALT_SHIFT, Key::Delete),
    ("Delete Take", ALT_SHIFT, Key::Backspace),
    ("Configure Track Header…", ALT, Key::T),
    ("Show Tempo Track", SHIFT_CMD, Key::T),
    ("Show Chord Track", SHIFT_CMD, Key::C),
    ("Show Marker Track", SHIFT_CMD, Key::K),
    ("Show Arrangement Track", SHIFT_CMD, Key::A),
    ("Show Movie Track", SHIFT_CMD, Key::O),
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
    ("piano.octave_up", ALT_SHIFT, Key::ArrowUp),
    ("piano.octave_down", ALT_SHIFT, Key::ArrowDown),
    ("piano.left", PLAIN, Key::ArrowLeft),
    ("piano.right", PLAIN, Key::ArrowRight),
    ("piano.pointer", PLAIN, Key::Escape),
    ("piano.pencil", PLAIN, Key::P),
    ("piano.brush", PLAIN, Key::B),
    ("piano.velocity", PLAIN, Key::V),
];

/// Logic's keys that use Control, which only a Mac has apart from Command.
const MAC_TABLE: &[(&str, Modifiers, Key)] = &[
    ("Record Enable", Modifiers::CTRL, Key::R),
    ("region.normalize", CTRL_ALT, Key::G),
    ("region.reverse", CTRL_SHIFT, Key::R),
    ("region.loop", Modifiers::CTRL, Key::L),
    ("region.mute", Modifiers::CTRL, Key::M),
    ("Show Project Notes", CTRL_SHIFT, Key::P),
    ("Show Toolbar", CTRL_ALT_CMD, Key::T),
    ("Enter Full Screen", CTRL_CMD, Key::F),
    ("Automation Quick Access…", CTRL_ALT_CMD, Key::A),
    (
        "Create 1 Automation Point at Region Borders",
        CTRL_SHIFT_CMD,
        Key::Num1,
    ),
    (
        "Create 2 Automation Points at Region Borders",
        CTRL_SHIFT_CMD,
        Key::Num2,
    ),
    (
        "Convert Visible Region Automation to Track Automation",
        CTRL_CMD,
        Key::ArrowUp,
    ),
    (
        "Convert Visible Track Automation to Region Automation",
        CTRL_CMD,
        Key::ArrowDown,
    ),
    (
        "Convert All Region Automation to Track Automation",
        CTRL_SHIFT_CMD,
        Key::ArrowUp,
    ),
    (
        "Convert All Track Automation to Region Automation",
        CTRL_SHIFT_CMD,
        Key::ArrowDown,
    ),
];

const CTRL_ALT: Modifiers = Modifiers {
    alt: true,
    ..Modifiers::CTRL
};
const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::CTRL
};
const CTRL_CMD: Modifiers = Modifiers {
    ctrl: true,
    ..COMMAND
};
const CTRL_ALT_CMD: Modifiers = Modifiers {
    alt: true,
    ..CTRL_CMD
};
const CTRL_SHIFT_CMD: Modifiers = Modifiers {
    shift: true,
    ..CTRL_CMD
};

/// The keys command `c` has until the user changes them.
pub fn keys_of(c: &Command) -> Vec<KeyboardShortcut> {
    keys_on(c, cfg!(target_os = "macos"))
}

/// [`keys_of`] on a Mac or elsewhere.
pub fn keys_on(c: &Command, mac: bool) -> Vec<KeyboardShortcut> {
    let mac_table = if mac { MAC_TABLE } else { &[] };
    let mut keys: Vec<KeyboardShortcut> = TABLE
        .iter()
        .chain(mac_table)
        .filter(|(id, ..)| *id == c.id)
        .map(|&(_, m, k)| KeyboardShortcut::new(m, k))
        .chain(
            c.keys
                .iter()
                .flatten()
                .filter(|d| mac || !d.mac_only)
                .map(|d| KeyboardShortcut::new(d.modifiers, d.key)),
        )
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
        if c.id == "Redo" && !mac {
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
        for (id, ..) in TABLE.iter().chain(MAC_TABLE) {
            assert!(super::super::command::find(id).is_some(), "{id}");
        }
    }
}

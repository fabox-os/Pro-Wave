//! Built-in presets for national keyboard layouts. A shortcut names the character a key types
//! (the key's position, when egui has no name for that character), so letters and most signs
//! follow the layout on their own. What is left is set here.
use super::command::{commands, find, Command};
use super::defaults;
use super::keymap::Keymap;
use egui::{Key, KeyboardShortcut, Modifiers};

pub const AZERTY: &str = "French (AZERTY)";
pub const QWERTZ: &str = "German (QWERTZ)";

const SHIFT: Modifiers = Modifiers::SHIFT;
const NONE: Modifiers = Modifiers::NONE;

/// The step input keys that play by their place on the keyboard: command, modifiers, key.
const AZERTY_STEP: [(&str, Modifiers, Key); 10] = [
    ("step.c", NONE, Key::Q),
    ("step.c_sharp", NONE, Key::Z),
    ("step.octave_down", NONE, Key::W),
    ("step.octave_down_2", SHIFT, Key::W),
    ("step.quantize", NONE, Key::A),
    ("step.mf", NONE, Key::Comma),
    ("step.f_velocity", NONE, Key::Semicolon),
    ("step.ff", NONE, Key::Colon),
    ("step.fff", NONE, Key::Exclamationmark),
    ("window.marker_track_only", SHIFT, Key::Num4),
];

const QWERTZ_STEP: [(&str, Modifiers, Key); 3] = [
    ("step.g_sharp", NONE, Key::Z),
    ("step.octave_down", NONE, Key::Y),
    ("step.octave_down_2", SHIFT, Key::Y),
];

fn place(map: &mut Keymap, keys: &[(&str, Modifiers, Key)]) {
    for &(id, modifiers, key) in keys {
        if let Some(c) = find(id) {
            map.set(c, &[KeyboardShortcut::new(modifiers, key)]);
        }
    }
}

/// The French layout: what the digit row and the sign keys give without Shift.
pub(super) fn azerty(map: &mut Keymap) {
    place(map, &AZERTY_STEP);
    for c in commands() {
        for k in map.keys(c) {
            let shifted = k.modifiers | SHIFT;
            let (modifiers, key) = match k.logical_key {
                // The 4, 6 and 8 keys type ' - and ! (on a PC or on a Mac).
                Key::Num4 => (k.modifiers, Key::Quote),
                Key::Num6 => (k.modifiers, Key::Minus),
                Key::Num8 => (k.modifiers, Key::Exclamationmark),
                // The period and the slash are only typed with Shift.
                Key::Period => (shifted, Key::Period),
                Key::Slash => (shifted, Key::Slash),
                _ => continue,
            };
            if !k.modifiers.shift {
                add_if_free(map, c, KeyboardShortcut::new(modifiers, key));
            }
        }
    }
}

/// The German layout: Y and Z trade places.
pub(super) fn qwertz(map: &mut Keymap) {
    place(map, &QWERTZ_STEP);
}

/// Gives `c` one more key, unless another command that runs where `c` does has it.
fn add_if_free(map: &mut Keymap, c: &Command, key: KeyboardShortcut) {
    let taken = !map.users(&key, c).is_empty() || defaults::keys_of(c).contains(&key);
    if !taken {
        let mut keys = map.keys(c);
        keys.push(key);
        map.set(c, &keys);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(name: &str, id: &str) -> Vec<KeyboardShortcut> {
        let map = Keymap::builtin(name).expect(name);
        map.keys(find(id).expect(id))
    }

    #[test]
    fn the_french_preset_reaches_the_digits_without_shift() {
        let four = keys(AZERTY, "screenset.recall_4");
        assert!(
            four.contains(&KeyboardShortcut::new(NONE, Key::Quote)),
            "{four:?}"
        );
        let six = keys(AZERTY, "screenset.recall_6");
        assert!(
            six.contains(&KeyboardShortcut::new(NONE, Key::Minus)),
            "{six:?}"
        );
        assert_eq!(
            keys(AZERTY, "step.c"),
            [KeyboardShortcut::new(NONE, Key::Q)]
        );
        assert_eq!(
            keys(QWERTZ, "step.g_sharp"),
            [KeyboardShortcut::new(NONE, Key::Z)]
        );
    }

    #[test]
    fn every_key_the_layouts_set_names_a_command() {
        for (id, _, _) in AZERTY_STEP.iter().chain(&QWERTZ_STEP) {
            assert!(find(id).is_some(), "{id}");
        }
    }
}

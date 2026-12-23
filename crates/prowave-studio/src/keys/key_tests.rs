//! Users' key commands files hold the names below, written before `Key` was Pro Wave's own.
use super::command::commands;
use super::keymap::{self, Keymap};
use super::Key;
use std::collections::{BTreeMap, BTreeSet};

const OLD_NAMES: &str = "\
    Down Left Right Up Escape Tab Backspace Enter Insert Delete Home End PageUp PageDown Copy Cut \
    Paste Space Colon Comma Minus Period Plus Equals Semicolon OpenBracket CloseBracket \
    OpenCurlyBracket CloseCurlyBracket Backtick Backslash Slash Pipe Questionmark Exclamationmark \
    Quote 0 1 2 3 4 5 6 7 8 9 A B C D E F G H I J K L M N O P Q R S T U V W X Y Z F1 F2 F3 F4 F5 F6 \
    F7 F8 F9 F10 F11 F12 F13 F14 F15 F16 F17 F18 F19 F20 F21 F22 F23 F24 F25 F26 F27 F28 F29 F30 F31 \
    F32 F33 F34 F35 BrowserBack BrowserForward BrowserRefresh BrowserSearch BrowserHome \
    BrowserFavorites BrowserStop MediaPlayPause MediaTrackNext MediaTrackPrevious MediaStop \
    AudioVolumeMute AudioVolumeDown AudioVolumeUp LaunchMail LaunchApp1 LaunchApp2 ShiftLeft \
    ShiftRight ControlLeft ControlRight AltLeft AltRight SuperLeft SuperRight IntlBackslash CapsLock \
    NumLock ScrollLock PrintScreen Pause Menu Fn Eject Help Power Sleep Clear";

#[test]
fn every_old_name_is_still_a_key_of_that_name() {
    let old: BTreeSet<&str> = OLD_NAMES.split_whitespace().collect();
    let now: BTreeSet<&str> = Key::ALL.iter().map(|k| k.name()).collect();
    assert_eq!(old, now);
    assert_eq!(old.len(), 145);
    for name in old {
        assert_eq!(Key::from_name(name).map(Key::name), Some(name));
    }
}

#[test]
fn every_old_name_loads_with_any_modifiers_and_is_written_the_same() {
    for name in OLD_NAMES.split_whitespace() {
        for held in 0..16 {
            let modifiers: String = ["Ctrl+", "Alt+", "Shift+", "Cmd+"]
                .iter()
                .enumerate()
                .filter(|(i, _)| held & (1 << i) != 0)
                .map(|(_, m)| *m)
                .collect();
            let text = format!("{modifiers}{name}");
            let written = keymap::from_text(&text).map(|s| keymap::to_text(&s));
            assert_eq!(written, Some(text));
        }
    }
}

#[test]
fn a_file_with_every_old_name_is_saved_back_byte_for_byte() {
    let names: Vec<String> = OLD_NAMES
        .split_whitespace()
        .map(|n| format!("Ctrl+Alt+Shift+Cmd+{n}"))
        .collect();
    let changes: BTreeMap<String, Vec<String>> = commands()
        .iter()
        .zip(names.chunks(keymap::MAX_KEYS))
        .map(|(c, keys)| (c.id.to_string(), keys.to_vec()))
        .collect();
    assert_eq!(changes.values().flatten().count(), names.len());
    let old = Keymap {
        preset: "Mine".into(),
        changes,
    };
    let dir = tempfile::tempdir().expect("dir");
    let (first, second) = (dir.path().join("old.json"), dir.path().join("new.json"));
    old.write(&first).expect("write");
    let read = Keymap::read(&first).expect("read");
    assert_eq!(read, old);
    for c in commands().iter().filter(|c| old.changes.contains_key(c.id)) {
        let texts: Vec<String> = read.keys(c).iter().map(keymap::to_text).collect();
        assert_eq!(texts, old.changes[c.id], "{}", c.id);
    }
    read.write(&second).expect("write");
    assert_eq!(
        std::fs::read(first).expect("old"),
        std::fs::read(second).expect("new")
    );
}

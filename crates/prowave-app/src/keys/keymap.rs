//! The keys in use: the defaults and the user's changes, their presets and conflicts, and the
//! file they are kept in (`<config folder>/key-commands.json`, presets in `key-presets/`).
use super::command::{commands, find, Command};
use super::defaults;
use super::layouts;
use egui::{Key, KeyboardShortcut, Modifiers};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

/// A key commands file larger than this is not read.
const MAX_BYTES: u64 = 1 << 20;
/// A command has at most this many keys.
pub const MAX_KEYS: usize = 4;

/// The built-in preset with Logic's keys.
pub const DEFAULT_PRESET: &str = "Default";
/// The built-in preset with no key that is a lone letter or digit.
pub const NO_SINGLE_KEYS: &str = "No Single-Letter Keys";

/// The keys that differ from the defaults.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Keymap {
    #[serde(default)]
    pub preset: String,
    /// Command id to its keys, written as `Cmd+Shift+T`. An empty list: no key.
    #[serde(default)]
    pub changes: BTreeMap<String, Vec<String>>,
}

/// The modifiers of a shortcut in one form: a Mac's Command key is `command`.
pub fn normal(m: Modifiers) -> Modifiers {
    Modifiers {
        alt: m.alt,
        ctrl: m.ctrl,
        shift: m.shift,
        mac_cmd: false,
        command: m.command || m.mac_cmd,
    }
}

/// The modifiers of a key press. Outside macOS the Control key also says Command, and is that.
pub fn pressed(m: Modifiers) -> Modifiers {
    Modifiers {
        ctrl: m.ctrl && (m.mac_cmd || !m.command),
        ..normal(m)
    }
}

/// `s` as written in the settings file.
pub fn to_text(s: &KeyboardShortcut) -> String {
    let m = normal(s.modifiers);
    let mut out = String::new();
    for (on, name) in [
        (m.ctrl, "Ctrl+"),
        (m.alt, "Alt+"),
        (m.shift, "Shift+"),
        (m.command, "Cmd+"),
    ] {
        if on {
            out.push_str(name);
        }
    }
    out.push_str(s.logical_key.name());
    out
}

/// The shortcut written as `text`, if it is one.
pub fn from_text(text: &str) -> Option<KeyboardShortcut> {
    let mut parts: Vec<&str> = text.split('+').collect();
    let key = Key::from_name(parts.pop()?)?;
    let mut m = Modifiers::NONE;
    for p in parts {
        match p {
            "Ctrl" => m.ctrl = true,
            "Alt" => m.alt = true,
            "Shift" => m.shift = true,
            "Cmd" => m.command = true,
            _ => return None,
        }
    }
    Some(KeyboardShortcut::new(m, key))
}

/// Whether pressing `key` with `modifiers` is `s`. Every modifier must match, except Shift on
/// the characters some keyboards only type with it.
pub fn matches(s: &KeyboardShortcut, key: Key, modifiers: Modifiers) -> bool {
    let (want, got) = (normal(s.modifiers), pressed(modifiers));
    let shifted_character = matches!(
        key,
        Key::Plus | Key::Questionmark | Key::Colon | Key::Pipe | Key::Exclamationmark
    );
    s.logical_key == key
        && want.command == got.command
        && want.ctrl == got.ctrl
        && want.alt == got.alt
        && (want.shift == got.shift || shifted_character)
}

/// Whether a key press with no Command or Control types something: what the preset without
/// single keys removes, and what Musical Typing plays.
pub fn is_typing_key(s: &KeyboardShortcut) -> bool {
    let m = normal(s.modifiers);
    let name = s.logical_key.name();
    let character = name.len() == 1 && name.chars().all(|c| c.is_ascii_alphanumeric())
        || matches!(s.logical_key, Key::Semicolon | Key::Quote | Key::Tab);
    !m.command && !m.ctrl && !m.alt && character
}

impl Keymap {
    /// The keys of command `c`.
    pub fn keys(&self, c: &Command) -> Vec<KeyboardShortcut> {
        match self.changes.get(c.id) {
            Some(texts) => texts.iter().filter_map(|t| from_text(t)).collect(),
            None => defaults::keys_of(c),
        }
    }

    /// Gives `c` these keys.
    pub fn set(&mut self, c: &Command, keys: &[KeyboardShortcut]) {
        let texts: Vec<String> = keys.iter().take(MAX_KEYS).map(to_text).collect();
        let default: Vec<String> = defaults::keys_of(c).iter().map(to_text).collect();
        if texts == default {
            self.changes.remove(c.id);
        } else {
            self.changes.insert(c.id.to_string(), texts);
        }
    }

    pub fn reset(&mut self, c: &Command) {
        self.changes.remove(c.id);
    }

    pub fn is_changed(&self, c: &Command) -> bool {
        self.changes.contains_key(c.id)
    }

    /// The other commands that would also run on `key`, where `c` runs.
    pub fn users(&self, key: &KeyboardShortcut, c: &Command) -> Vec<&'static Command> {
        let text = to_text(key);
        commands()
            .iter()
            .filter(|o| o.id != c.id && o.scope.overlaps(c.scope))
            .filter(|o| self.keys(o).iter().any(|k| to_text(k) == text))
            .collect()
    }

    /// Every pair of commands that share a key where both run.
    pub fn conflicts(&self) -> Vec<(&'static Command, &'static Command, String)> {
        let mut by_key: BTreeMap<String, Vec<&'static Command>> = BTreeMap::new();
        for c in commands() {
            for k in self.keys(c) {
                by_key.entry(to_text(&k)).or_default().push(c);
            }
        }
        let mut out = Vec::new();
        for (key, list) in by_key {
            for (i, a) in list.iter().enumerate() {
                for b in &list[i + 1..] {
                    if a.id != b.id && a.scope.overlaps(b.scope) {
                        out.push((*a, *b, key.clone()));
                    }
                }
            }
        }
        out
    }

    /// Takes `key` away from the commands that would run on it where `c` runs, then adds it to
    /// `c` (`add`) or makes it `c`'s only key.
    pub fn assign(&mut self, c: &Command, key: KeyboardShortcut, add: bool) {
        let text = to_text(&key);
        for other in self.users(&key, c) {
            let kept: Vec<_> = self
                .keys(other)
                .into_iter()
                .filter(|k| to_text(k) != text)
                .collect();
            self.set(other, &kept);
        }
        let mut keys = if add { self.keys(c) } else { Vec::new() };
        if !keys.iter().any(|k| to_text(k) == text) {
            keys.push(key);
        }
        self.set(c, &keys);
    }

    /// Drops what names no command and keys that cannot be read, and caps the keys.
    fn sanitize(&mut self) {
        self.changes.retain(|id, _| find(id).is_some());
        for keys in self.changes.values_mut() {
            keys.retain(|t| from_text(t).is_some());
            keys.truncate(MAX_KEYS);
        }
        self.preset = self.preset.chars().take(100).collect();
    }

    /// A built-in preset.
    pub fn builtin(name: &str) -> Option<Self> {
        let mut map = Self {
            preset: name.to_string(),
            changes: BTreeMap::new(),
        };
        match name {
            DEFAULT_PRESET => Some(map),
            NO_SINGLE_KEYS => {
                for c in commands() {
                    let keys = defaults::keys_of(c);
                    let kept: Vec<_> = keys.iter().copied().filter(|k| !is_typing_key(k)).collect();
                    if kept.len() != keys.len() {
                        map.set(c, &kept);
                    }
                }
                Some(map)
            }
            layouts::AZERTY => {
                layouts::azerty(&mut map);
                Some(map)
            }
            layouts::QWERTZ => {
                layouts::qwertz(&mut map);
                Some(map)
            }
            _ => None,
        }
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("file too large".into());
        }
        let mut map: Keymap = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        map.sanitize();
        Ok(map)
    }

    pub fn write(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }
}

/// Where the settings and presets go, if there is a config folder.
pub fn default_dir() -> Option<PathBuf> {
    crate::recent_files::config_dir()
}

pub fn settings_file(dir: &Path) -> PathBuf {
    dir.join("key-commands.json")
}

pub fn preset_file(dir: &Path, name: &str) -> PathBuf {
    dir.join("key-presets").join(format!("{name}.json"))
}

/// The names of the user's presets in `dir`.
pub fn user_presets(dir: &Path) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(dir.join("key-presets")) else {
        return Vec::new();
    };
    let mut names: Vec<String> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| Some(p.file_stem()?.to_str()?.to_string()))
        .take(200)
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

thread_local! {
    // The interface runs on one thread; tests each have their own.
    static CURRENT: RefCell<Keymap> = RefCell::new(Keymap::default());
}

/// Runs `f` on the keymap in use.
pub fn with<R>(f: impl FnOnce(&Keymap) -> R) -> R {
    CURRENT.with_borrow(|m| f(m))
}

/// Puts `map` in use (and does not save it).
pub fn set_current(map: Keymap) {
    CURRENT.set(map);
}

/// Reads the saved key commands, when the app starts.
pub fn load_saved() {
    if let Some(dir) = default_dir() {
        match Keymap::read(&settings_file(&dir)) {
            Ok(map) => set_current(map),
            Err(e) if settings_file(&dir).exists() => {
                tracing::warn!(error = %e, "key commands not read");
            }
            Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_written_and_read_back() {
        for c in commands() {
            for k in defaults::keys_of(c) {
                let back = from_text(&to_text(&k)).expect(c.id);
                assert_eq!(to_text(&back), to_text(&k), "{}", c.id);
            }
        }
        assert_eq!(from_text("Cmd+Nope"), None);
        assert_eq!(from_text("Super+A"), None);
        assert_eq!(from_text(""), None);
    }

    #[test]
    fn the_default_and_built_in_presets_have_no_conflicts() {
        for name in [
            DEFAULT_PRESET,
            NO_SINGLE_KEYS,
            layouts::AZERTY,
            layouts::QWERTZ,
        ] {
            let map = Keymap::builtin(name).expect(name);
            let conflicts: Vec<String> = map
                .conflicts()
                .iter()
                .map(|(a, b, k)| format!("{} / {}: {k}", a.id, b.id))
                .collect();
            assert!(conflicts.is_empty(), "{name}: {conflicts:?}");
        }
        let safe = Keymap::builtin(NO_SINGLE_KEYS).expect("preset");
        for c in commands() {
            assert!(!safe.keys(c).iter().any(is_typing_key), "{}", c.id);
        }
    }

    #[test]
    fn modifiers_must_match_except_shift_on_shifted_characters() {
        let d = from_text("D").expect("d");
        assert!(matches(&d, Key::D, Modifiers::NONE));
        assert!(!matches(&d, Key::D, Modifiers::SHIFT));
        let cmd = from_text("Cmd+T").expect("t");
        // Control pressed on Linux and Windows also says Command.
        let ctrl = Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::NONE
        };
        assert!(matches(&cmd, Key::T, ctrl));
        assert!(!matches(&cmd, Key::T, Modifiers::NONE));
        let plus = from_text("Cmd+Plus").expect("plus");
        assert!(matches(&plus, Key::Plus, ctrl | Modifiers::SHIFT));
    }

    #[test]
    fn assigning_a_used_key_takes_it_from_the_other_command() {
        let mut map = Keymap::default();
        let join = find("Join").expect("join");
        let split = find("Split at Playhead").expect("split");
        let key = from_text("Cmd+T").expect("t");
        assert_eq!(map.users(&key, join)[0].id, "Split at Playhead");
        map.assign(join, key, false);
        assert!(map.keys(split).is_empty());
        assert_eq!(map.keys(join), [key]);
        assert!(map.conflicts().is_empty());
        map.reset(split);
        assert_eq!(map.conflicts().len(), 1);
        map.reset(join);
        assert!(map.changes.is_empty());
    }

    #[test]
    fn a_saved_keymap_reads_back_and_unknown_things_are_dropped() {
        let dir = tempfile::tempdir().expect("dir");
        let file = settings_file(dir.path());
        let mut map = Keymap::builtin(NO_SINGLE_KEYS).expect("preset");
        map.set(
            find("Join").expect("join"),
            &[from_text("Alt+J").expect("j")],
        );
        map.write(&file).expect("write");
        assert_eq!(Keymap::read(&file).expect("read"), map);
        std::fs::write(
            &file,
            r#"{"preset":"x","changes":{"No Such Command":["A"],"Join":["??","Cmd+J"]}}"#,
        )
        .expect("write");
        let read = Keymap::read(&file).expect("read");
        assert_eq!(read.changes.len(), 1);
        assert_eq!(read.changes["Join"], ["Cmd+J"]);
        std::fs::write(&file, b"not json").expect("write");
        assert!(Keymap::read(&file).is_err());
    }
}

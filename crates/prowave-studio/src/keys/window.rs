use super::cmds::memory::Memory;
use super::command::{commands, Command};
pub use super::command::find;
use super::dispatch::Press;
use super::keymap;
use super::keymap::Keymap;
use super::keymap::DEFAULT_PRESET;
use super::keymap::NO_SINGLE_KEYS;
use super::layouts::AZERTY;
use super::layouts::QWERTZ;
use super::{Key, Modifiers, Shortcut};
use crate::i18n::{tr, trf};
use std::path::{Path, PathBuf};

pub const BUILTINS: [&str; 4] = [DEFAULT_PRESET, NO_SINGLE_KEYS, AZERTY, QWERTZ];

/// The name a command is listed under, with the submenu a menu entry is in.
pub fn name_of(c: &Command) -> String {
    match c.submenu {
        Some(parent) => format!("{} › {}", tr(parent), c.name()),
        None => c.name(),
    }
}

/// The keys of a command, each as `key_text` prints it.
pub fn keys_text(map: &Keymap, c: &Command, key_text: &dyn Fn(Shortcut) -> String) -> String {
    let keys: Vec<String> = map.keys(c).iter().map(|k| key_text(*k)).collect();
    keys.join(", ")
}

/// The sections and, in each, the commands whose name, section or key holds `needle`.
pub fn listed(
    map: &Keymap,
    needle: &str,
    key_text: &dyn Fn(Shortcut) -> String,
) -> Vec<(&'static str, Vec<&'static Command>)> {
    // The menus, then the other sections in the order their commands are made.
    let groups = crate::menus::MENUS
        .iter()
        .map(|(title, _)| *title)
        .chain(commands().iter().map(|c| c.group));
    let needle = needle.trim().to_lowercase();
    let mut out: Vec<(&'static str, Vec<&'static Command>)> = Vec::new();
    for group in groups {
        if out.iter().any(|(g, _)| *g == group) {
            continue;
        }
        let found: Vec<&'static Command> = commands()
            .iter()
            .filter(|c| c.group == group)
            .filter(|c| {
                needle.is_empty()
                    || name_of(c).to_lowercase().contains(&needle)
                    || tr(group).to_lowercase().contains(&needle)
                    || keys_text(map, c, key_text)
                        .to_lowercase()
                        .contains(&needle)
                    || map
                        .keys(c)
                        .iter()
                        .any(|k| keymap::to_text(k).to_lowercase() == needle)
            })
            .collect();
        if !found.is_empty() {
            out.push((group, found));
        }
    }
    out
}

/// "{} commands, {} with a key".
pub fn count_text(map: &Keymap) -> String {
    let with_key = commands()
        .iter()
        .filter(|c| !map.keys(c).is_empty())
        .count();
    trf(
        "{} commands, {} with a key",
        &[&commands().len(), &with_key],
    )
}

/// A preset as its pop-up names it.
pub fn preset_label(name: &str) -> String {
    if BUILTINS.contains(&name) {
        match name {
            DEFAULT_PRESET => tr("Default"),
            NO_SINGLE_KEYS => tr("No Single-Letter Keys"),
            AZERTY => tr("French (AZERTY)"),
            _ => tr("German (QWERTZ)"),
        }
        .to_string()
    } else if name.is_empty() {
        tr("Default").to_string()
    } else {
        name.to_string()
    }
}

/// The question of a key other commands have.
pub fn used_by_text(
    map: &Keymap,
    c: &Command,
    key: &Shortcut,
    key_text: &dyn Fn(Shortcut) -> String,
) -> String {
    let others: Vec<String> = map.users(key, c).iter().map(|o| name_of(o)).collect();
    trf("{} is used by {}.", &[&key_text(*key), &others.join(", ")])
}

/// The heading of the conflicts there are and a line for each of the first eight.
pub fn conflict_lines(map: &Keymap, key_text: &dyn Fn(Shortcut) -> String) -> Vec<String> {
    let found = map.conflicts();
    if found.is_empty() {
        return Vec::new();
    }
    let head = trf("Conflicts: {}", &[&found.len()]);
    let lines = found.iter().take(8).map(|(a, b, key)| {
        let shown = keymap::from_text(key).map_or_else(|| key.clone(), key_text);
        format!("{shown}: {} / {}", name_of(a), name_of(b))
    });
    std::iter::once(head).chain(lines).collect()
}

#[derive(Default)]
pub struct WindowState {
    pub open: bool,
    pub search: String,
    /// The command waiting for a key, and whether the key is added to those it has.
    pub learning: Option<(&'static str, bool)>,
    /// A key other commands have: the command, the key, and whether to add it.
    pub pending: Option<(&'static str, Shortcut, bool)>,
    pub preset_name: String,
    pub message: Option<String>,
    /// Where settings and presets are kept, instead of the config folder (tests).
    pub dir: Option<PathBuf>,
    pub memory: Memory,
}

impl WindowState {
    pub fn is_learning(&self) -> bool {
        self.learning.is_some()
    }

    /// Whether a command waits for its key: the interface then gives this tick's keys to
    /// [`WindowState::capture`] and to nothing else. A closed window stops waiting.
    pub fn is_capturing(&mut self) -> bool {
        if !self.open {
            self.learning = None;
        }
        self.learning.is_some()
    }

    /// Gives the waiting command the first key that went down (Escape alone cancels). A tick
    /// without one leaves it waiting.
    pub fn capture(&mut self, pressed: &[Press]) {
        let Some((id, add)) = self.learning else {
            return;
        };
        let Some(press) = pressed.iter().find(|p| !p.repeat) else {
            return;
        };
        self.learning = None;
        let modifiers = keymap::pressed(press.modifiers);
        if press.key == Key::Escape && modifiers == Modifiers::NONE {
            return;
        }
        self.learn(id, Shortcut::new(modifiers, press.key), add);
    }

    /// Waits for the next key for command `id`, as its Learn button does.
    #[cfg(any(test, feature = "test-support"))]
    pub fn learn_next(&mut self, id: &str) {
        self.learning = find(id).map(|c| (c.id, false));
    }

    /// Learn: waits for the command's key, or stops waiting.
    pub fn toggle_learn(&mut self, id: &'static str) {
        let waiting = self.learning.is_some_and(|(of, _)| of == id);
        self.learning = (!waiting).then_some((id, false));
        self.pending = None;
    }

    /// "+": waits for another key for the command.
    pub fn learn_another(&mut self, id: &'static str) {
        self.learning = Some((id, true));
        self.pending = None;
    }

    /// Replace: takes the key asked about from the commands that have it.
    pub fn replace_pending(&mut self) {
        if let Some((id, key, add)) = self.pending.take() {
            if let Some(c) = find(id) {
                self.edit(|m| m.assign(c, key, add));
            }
        }
    }

    /// The presets the user saved.
    pub fn user_presets(&self) -> Vec<String> {
        self.dir()
            .as_deref()
            .map(keymap::user_presets)
            .unwrap_or_default()
    }

    /// Puts the preset `name` in use.
    pub fn choose_preset(&mut self, name: &str) {
        let dir = self.dir();
        let loaded = Keymap::builtin(name).map(Ok).or_else(|| {
            dir.as_deref()
                .map(|d| Keymap::read(&keymap::preset_file(d, name)))
        });
        match loaded {
            Some(Ok(mut loaded)) => {
                loaded.preset = name.to_string();
                self.apply(loaded);
            }
            Some(Err(e)) => self.message = Some(trf("Cannot open the preset: {}", &[&e])),
            None => {}
        }
    }

    /// The name Save as Preset would use, if the one typed can be a preset's.
    pub fn savable_name(&self) -> Option<String> {
        crate::prompts::valid_name(&self.preset_name).filter(|n| !BUILTINS.contains(&n.as_str()))
    }

    /// Save as Preset.
    pub fn save_preset(&mut self) {
        let (Some(name), Some(dir)) = (self.savable_name(), self.dir()) else {
            return;
        };
        let mut saved = keymap::with(Keymap::clone);
        saved.preset.clone_from(&name);
        match saved.write(&keymap::preset_file(&dir, &name)) {
            Ok(()) => self.apply(saved),
            Err(e) => self.message = Some(trf("Cannot save the key commands: {}", &[&e])),
        }
    }

    /// Delete Preset: the one in use, which keeps its keys.
    pub fn delete_preset(&mut self) {
        let Some(dir) = self.dir() else {
            return;
        };
        let mut kept = keymap::with(Keymap::clone);
        let file = keymap::preset_file(&dir, &kept.preset);
        if let Err(e) = std::fs::remove_file(file) {
            self.message = Some(trf("Cannot delete the preset: {}", &[&e.to_string()]));
        } else {
            kept.preset = String::new();
            self.apply(kept);
        }
    }

    /// Import…: puts the keys of `path` in use.
    pub fn import(&mut self, path: &Path) {
        match Keymap::read(path) {
            Ok(map) => self.apply(map),
            Err(e) => self.message = Some(trf("Cannot open the preset: {}", &[&e])),
        }
    }

    /// Export…: writes the keys in use to `path`.
    pub fn export(&mut self, path: &Path) {
        if let Err(e) = keymap::with(Keymap::clone).write(path) {
            self.message = Some(trf("Cannot save the key commands: {}", &[&e]));
        }
    }

    pub fn dir(&self) -> Option<PathBuf> {
        self.dir.clone().or_else(keymap::default_dir)
    }

    /// Puts `map` in use and saves it.
    pub fn apply(&mut self, map: Keymap) {
        if let Some(dir) = self.dir() {
            if let Err(e) = map.write(&keymap::settings_file(&dir)) {
                self.message = Some(trf("Cannot save the key commands: {}", &[&e]));
            }
        }
        keymap::set_current(map);
    }

    pub fn edit(&mut self, change: impl FnOnce(&mut Keymap)) {
        let mut map = keymap::with(Keymap::clone);
        change(&mut map);
        self.apply(map);
    }

    /// Gives the command the key pressed, asking first when another command has it.
    pub fn learn(&mut self, id: &'static str, key: Shortcut, add: bool) {
        let Some(c) = find(id) else { return };
        if keymap::with(|m| m.users(&key, c)).is_empty() {
            self.edit(|m| m.assign(c, key, add));
        } else {
            self.pending = Some((id, key, add));
        }
    }
}

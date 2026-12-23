use super::cmds::memory::Memory;
pub use super::command::find;
use super::dispatch::Press;
use super::keymap;
use super::keymap::Keymap;
use super::keymap::DEFAULT_PRESET;
use super::keymap::NO_SINGLE_KEYS;
use super::layouts::AZERTY;
use super::layouts::QWERTZ;
use super::{Key, Modifiers, Shortcut};
use crate::i18n::trf;
use std::path::PathBuf;

pub const BUILTINS: [&str; 4] = [DEFAULT_PRESET, NO_SINGLE_KEYS, AZERTY, QWERTZ];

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

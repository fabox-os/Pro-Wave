//! What a plug-in window's header does with an effect's settings, as Logic's: Compare with the
//! settings it opened on, the window's own Undo and Redo, Copy and Paste, and the factory
//! presets.

use crate::model::Insert;
use crate::space_designer_ui::{mastering_preset, preset_params, MASTERING_PRESETS};
use prowave_engine::plumbline::{apply_preset_mixer, preset_of_mixer, PRESETS};
use prowave_engine::{sd, FxKind, IR_NAMES, MAX_FX_PARAMS};

/// Undo steps a window keeps.
const LIMIT: usize = 50;

/// The settings of a built-in effect: what a preset, Compare or Paste replaces.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    pub params: [f32; MAX_FX_PARAMS],
    pub bank: Option<crate::fx_banks::BankId>,
}

impl Settings {
    pub fn of(insert: &Insert) -> Self {
        Self {
            params: insert.params,
            bank: insert.bank,
        }
    }

    /// `insert` with these settings, kept in their ranges.
    pub fn on(self, insert: Insert) -> Insert {
        Insert {
            params: insert.kind.clamp_params(self.params),
            bank: self.bank,
            ..insert
        }
    }
}

/// The settings Copy keeps, of one kind of effect: Paste is offered to the same kind only.
pub type Clipboard = Option<(FxKind, Settings)>;

/// What a window remembers of its effect's settings.
#[derive(Clone, Default, Debug)]
pub struct SettingsHistory {
    /// Settings when the window opened (what Compare goes back to).
    original: Option<Settings>,
    /// Compare is on: the settings that were being edited wait here.
    stashed: Option<Settings>,
    undo: Vec<Settings>,
    redo: Vec<Settings>,
}

impl SettingsHistory {
    /// The window shows `settings` for the first time.
    pub fn opened(&mut self, settings: Settings) {
        self.original.get_or_insert(settings);
    }

    pub fn comparing(&self) -> bool {
        self.stashed.is_some()
    }

    /// Compare: the settings to show instead of `current`, which are the ones the window
    /// opened on, or after a second press the ones that were being edited.
    pub fn compare(&mut self, current: Settings) -> Settings {
        match self.stashed.take() {
            Some(back) => back,
            None => {
                self.stashed = Some(current);
                self.original.unwrap_or(current)
            }
        }
    }

    /// A gesture ended and took `before` to `after`.
    pub fn record(&mut self, before: Settings, after: Settings) {
        if before == after {
            return;
        }
        if self.undo.last() != Some(&before) {
            self.undo.push(before);
            if self.undo.len() > LIMIT {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The settings before `current`, if any.
    pub fn undo(&mut self, current: Settings) -> Option<Settings> {
        let before = self.undo.pop()?;
        self.redo.push(current);
        Some(before)
    }

    /// The settings the last Undo took back from, if any.
    pub fn redo(&mut self, current: Settings) -> Option<Settings> {
        let after = self.redo.pop()?;
        self.undo.push(current);
        Some(after)
    }
}

/// The names of the factory presets of `kind`.
pub fn factory_presets(kind: FxKind) -> Vec<&'static str> {
    match kind {
        FxKind::Reverb => IR_NAMES.iter().chain(&MASTERING_PRESETS).copied().collect(),
        FxKind::Plumbline => PRESETS.iter().map(|p| p.name).collect(),
        _ => Vec::new(),
    }
}

/// `insert` with factory preset `index` of its kind.
pub fn factory_preset(insert: Insert, index: usize) -> Insert {
    let mut params = insert.params;
    match insert.kind {
        FxKind::Reverb if index < IR_NAMES.len() => params = preset_params(&params, index),
        FxKind::Reverb if index - IR_NAMES.len() < MASTERING_PRESETS.len() => {
            params = mastering_preset(index - IR_NAMES.len());
        }
        FxKind::Plumbline => {
            if let Some(preset) = PRESETS.get(index) {
                apply_preset_mixer(preset, &mut params);
            }
        }
        _ => {}
    }
    Insert {
        params: insert.kind.clamp_params(params),
        ..insert
    }
}

/// The factory preset the settings of `insert` are those of, if any.
pub fn preset_of(insert: &Insert) -> Option<usize> {
    match insert.kind {
        FxKind::Reverb => {
            let mastering =
                (0..MASTERING_PRESETS.len()).find(|&i| mastering_preset(i) == insert.params);
            if let Some(i) = mastering {
                return Some(IR_NAMES.len() + i);
            }
            let index = insert.params[sd::IR_INDEX].round().max(0.0) as usize;
            let sampled = insert.params[sd::IR_TYPE].round() == 0.0;
            (sampled && preset_params(&insert.params, index) == insert.params).then_some(index)
        }
        FxKind::Plumbline => {
            let current = preset_of_mixer(&insert.params)?;
            PRESETS.iter().position(|p| p.name == current.name)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(first: f32) -> Settings {
        let mut s = Settings::of(&Insert::new(FxKind::Compressor));
        s.params[0] = first;
        s
    }

    #[test]
    fn compare_goes_to_the_settings_the_window_opened_on_and_back() {
        let mut h = SettingsHistory::default();
        h.opened(settings(-18.0));
        h.opened(settings(-1.0));
        assert_eq!(h.compare(settings(-30.0)), settings(-18.0));
        assert!(h.comparing());
        assert_eq!(h.compare(settings(-18.0)), settings(-30.0));
        assert!(!h.comparing());
    }

    #[test]
    fn a_gesture_is_one_step_of_the_window_s_undo() {
        let mut h = SettingsHistory::default();
        h.record(settings(1.0), settings(1.0));
        assert!(!h.can_undo());
        h.record(settings(1.0), settings(2.0));
        assert_eq!(h.undo(settings(2.0)), Some(settings(1.0)));
        assert!(h.can_redo());
        assert_eq!(h.redo(settings(1.0)), Some(settings(2.0)));
        h.undo(settings(2.0));
        h.record(settings(1.0), settings(3.0));
        assert!(!h.can_redo(), "a new edit drops what was undone");
    }

    #[test]
    fn a_factory_preset_is_known_again() {
        for kind in [FxKind::Reverb, FxKind::Plumbline] {
            let names = factory_presets(kind);
            assert!(!names.is_empty());
            for index in 0..names.len() {
                let set = factory_preset(Insert::new(kind), index);
                assert_eq!(
                    preset_of(&set),
                    Some(index),
                    "{} {}",
                    kind.name(),
                    names[index]
                );
            }
        }
        assert!(factory_presets(FxKind::Gate).is_empty());
    }
}

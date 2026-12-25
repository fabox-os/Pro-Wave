//! The settings of a hosted plug-in's window (Logic: the header's Settings menu, its arrows and
//! Save As): the plug-in's saved settings, to pick, step through, keep and delete.

use crate::hosted_plugins::{settings, Instance, PluginInfo};
use crate::i18n::trf;
use std::path::Path;

/// How long a folder's listing is used before it is read again, in seconds.
const RELIST: f64 = 2.0;

/// What the settings menu remembers for one plug-in.
#[derive(Clone, Default, Debug)]
pub struct SettingsRow {
    /// The setting last picked or saved.
    pub current: Option<String>,
    /// The name being typed, while Save As is open.
    pub naming: Option<String>,
    pub error: Option<String>,
    pub names: Vec<String>,
    /// When `names` were read (`None`: read them now).
    listed: Option<f64>,
}

/// What a use of the menu asks for.
#[derive(Debug, Clone)]
pub enum Ask {
    Load(String),
    Save(String),
    Delete(String),
    Reset,
}

impl SettingsRow {
    /// Reads the names in `folder` when the listing is old, at `now` seconds.
    pub fn refresh(&mut self, folder: &Path, now: f64) {
        if self.listed.is_none_or(|at| now - at > RELIST) {
            self.names = settings::list(folder);
            self.listed = Some(now);
        }
    }

    /// Where Logic's arrows go: the setting before and after the current one, going round.
    pub fn neighbours(&self) -> (usize, usize) {
        let count = self.names.len();
        let at = self
            .current
            .as_ref()
            .and_then(|c| self.names.iter().position(|n| n == c));
        let before = at.unwrap_or(count).checked_sub(1);
        let before = before.unwrap_or(count.saturating_sub(1));
        let after = at.map_or(0, |i| (i + 1) % count.max(1));
        (before, after)
    }

    /// Does what was asked with the settings in `folder`.
    pub fn carry_out(&mut self, ask: Ask, folder: &Path, instance: &Instance, info: &PluginInfo) {
        self.error = None;
        match ask {
            Ask::Load(name) => {
                let loaded = settings::load(folder, &name, info)
                    .is_some_and(|state| instance.load_state(&state));
                if loaded {
                    self.current = Some(name);
                } else {
                    self.error = Some(trf("Could not load the setting “{}”.", &[&name]));
                    self.listed = None;
                }
            }
            Ask::Save(name) => {
                let saved = match instance.save_state() {
                    Some(state) => settings::save(folder, &name, info, &state).map_err(|e| {
                        tracing::warn!("plug-in setting {name}: {e}");
                    }),
                    None => Err(()),
                };
                match saved {
                    Ok(name) => {
                        self.current = Some(name);
                        self.naming = None;
                    }
                    Err(()) => {
                        self.error = Some(trf("Could not save the setting “{}”.", &[&name]));
                    }
                }
                self.listed = None;
            }
            Ask::Delete(name) => {
                if let Err(e) = settings::delete(folder, &name) {
                    tracing::warn!("plug-in setting {name}: {e}");
                }
                self.current = None;
                self.listed = None;
            }
            Ask::Reset => {
                for (i, param) in instance.params().iter().enumerate() {
                    instance.set_param(i, param.default);
                }
                self.current = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrows_go_round_the_settings() {
        let mut row = SettingsRow {
            names: ["a", "b", "c"].map(String::from).to_vec(),
            ..SettingsRow::default()
        };
        assert_eq!(row.neighbours(), (2, 0));
        row.current = Some("c".into());
        assert_eq!(row.neighbours(), (1, 0));
        row.current = Some("a".into());
        assert_eq!(row.neighbours(), (2, 1));
    }
}

//! Your own MIDI Transform presets, kept in `transform_presets.json` in the settings folder.
use crate::transform::Transform;
use serde::{Deserialize, Serialize};

/// Limits on the file, which anyone could have edited.
const MOST_BYTES: u64 = 64 * 1024;
pub(crate) const MOST_PRESETS: usize = 64;
pub(crate) const MOST_NAME: usize = 40;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnPreset {
    pub name: String,
    pub t: Transform,
}

#[derive(Default)]
pub struct OwnPresets {
    pub list: Vec<OwnPreset>,
    loaded: bool,
}

fn file() -> Option<std::path::PathBuf> {
    crate::recent_files::config_dir().map(|d| d.join("transform_presets.json"))
}

fn from_text(text: &str) -> Vec<OwnPreset> {
    let mut list: Vec<OwnPreset> = serde_json::from_str(text).unwrap_or_default();
    list.truncate(MOST_PRESETS);
    for p in &mut list {
        p.name = p.name.chars().take(MOST_NAME).collect();
    }
    list
}

fn read() -> Option<String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(file()?)
        .ok()?
        .take(MOST_BYTES)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

impl OwnPresets {
    /// Reads the file the first time it is asked for.
    pub fn load(&mut self) {
        // Tests must not see the user's settings.
        if !std::mem::replace(&mut self.loaded, true) && !cfg!(test) {
            self.list = read().map_or_else(Vec::new, |t| from_text(&t));
        }
    }

    /// Keeps `t` under `name`, replacing the preset that has it. Returns false when there is no
    /// name or no room.
    pub fn save(&mut self, name: &str, t: Transform) -> bool {
        let name: String = name.trim().chars().take(MOST_NAME).collect();
        if name.is_empty() {
            return false;
        }
        match self.list.iter().position(|p| p.name == name) {
            Some(i) => self.list[i].t = t,
            None if self.list.len() < MOST_PRESETS => self.list.push(OwnPreset { name, t }),
            None => return false,
        }
        self.write();
        true
    }

    pub fn delete(&mut self, index: usize) {
        if index < self.list.len() {
            self.list.remove(index);
            self.write();
        }
    }

    fn write(&self) {
        if cfg!(test) {
            return;
        }
        let Some(f) = file() else { return };
        let written = serde_json::to_string_pretty(&self.list)
            .map_err(std::io::Error::other)
            .and_then(|text| {
                f.parent().map_or(Ok(()), std::fs::create_dir_all)?;
                std::fs::write(&f, text)
            });
        if let Err(e) = written {
            tracing::warn!("cannot save the presets to {}: {e}", f.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transform::{PitchOp, Preset};

    #[test]
    fn presets_are_saved_replaced_deleted_and_read_back() {
        let mut own = OwnPresets::default();
        own.load();
        let t = Preset::Legato.transform();
        assert!(!own.save("  ", t));
        assert!(own.save("Mine", t));
        let up = Transform {
            pitch_op: PitchOp::Add(5),
            ..Transform::default()
        };
        assert!(own.save(" Mine ", up));
        assert_eq!(own.list.len(), 1);
        assert_eq!(own.list[0].t, up);
        let text = serde_json::to_string(&own.list).unwrap_or_default();
        assert_eq!(from_text(&text), own.list);
        assert!(from_text("not a preset file").is_empty());
        own.delete(0);
        own.delete(3);
        assert!(own.list.is_empty());
    }
}

//! Local, user-controlled hosted plug-in library blacklist and scanner quarantine.
//!
//! A CLAP/VST3 library can contain more than one effect (or instrument). Skipping the native
//! code at scan time requires blocking the entire library, not just one class. Audio Units are
//! listed without loading their code, so those use their component ID. Bundled DSP is never
//! eligible. No project file can change these local preferences.
use super::{Format, PluginInfo};
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const MAX_FILE: u64 = 4 * 1024 * 1024;
const MAX_ENTRIES: usize = 8192;
const MAX_FAILURES: u8 = 3;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Key {
    Clap(PathBuf),
    Vst3(PathBuf),
    AudioUnit(String),
}

impl Key {
    pub(crate) fn library(format: Format, path: &Path) -> Option<Self> {
        let ext = match format {
            Format::Clap => "clap",
            Format::Vst3 => "vst3",
            _ => return None,
        };
        if path.as_os_str().is_empty() {
            return None;
        }
        // A picker can return the .vst3 bundle or an executable within it. Resolve either to
        // the bundle, and canonicalise symlinks so a different spelling cannot evade the block.
        fn bundle(path: &Path, ext: &str) -> PathBuf {
            path.ancestors()
                .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)))
                .unwrap_or(path)
                .to_path_buf()
        }
        let root = bundle(path, ext);
        let canonical = std::fs::canonicalize(&root).unwrap_or(root);
        let canonical = bundle(&canonical, ext);
        match format {
            Format::Clap => Some(Self::Clap(canonical)),
            Format::Vst3 => Some(Self::Vst3(canonical)),
            _ => None,
        }
    }

    pub(crate) fn of(info: &PluginInfo) -> Option<Self> {
        match info.format {
            Format::AudioUnit if !info.id.is_empty() => Some(Self::AudioUnit(info.id.clone())),
            _ => Self::library(info.format, &info.path),
        }
    }

    pub(crate) fn format(&self) -> Format {
        match self {
            Self::Clap(_) => Format::Clap,
            Self::Vst3(_) => Format::Vst3,
            Self::AudioUnit(_) => Format::AudioUnit,
        }
    }

    pub(crate) fn display_name(&self) -> String {
        match self {
            Self::Clap(p) | Self::Vst3(p) => p
                .file_name()
                .unwrap_or(p.as_os_str())
                .to_string_lossy()
                .into_owned(),
            Self::AudioUnit(id) => id.clone(),
        }
    }

    pub(crate) fn description(&self) -> String {
        match self {
            Self::Clap(p) => format!("CLAP · {}", p.display()),
            Self::Vst3(p) => format!("VST3 · {}", p.display()),
            Self::AudioUnit(id) => format!("Audio Unit · {id}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub(crate) key: Key,
    pub(crate) name: String,
    pub(crate) manual: bool,
    pub(crate) failures: u8,
}

impl Entry {
    pub(crate) fn blocked(&self) -> bool {
        self.manual || self.failures >= MAX_FAILURES
    }
}

#[derive(Default)]
pub(crate) struct Store {
    entries: Vec<Entry>,
    file: Option<PathBuf>,
}

impl Store {
    pub(crate) fn load(file: Option<PathBuf>) -> Self {
        let entries = file.as_deref().map_or_else(Vec::new, |path| {
            let Ok(file) = std::fs::File::open(path) else {
                return Vec::new();
            };
            let mut data = Vec::new();
            if file.take(MAX_FILE + 1).read_to_end(&mut data).is_err()
                || data.len() as u64 > MAX_FILE
            {
                tracing::warn!(file = %path.display(), "could not read plug-in blacklist");
                return Vec::new();
            }
            serde_json::from_slice::<Vec<Entry>>(&data).unwrap_or_else(|error| {
                tracing::warn!(file = %path.display(), %error, "could not parse plug-in blacklist");
                Vec::new()
            })
        });
        Self {
            entries: entries.into_iter().take(MAX_ENTRIES).collect(),
            file,
        }
    }

    fn find(&self, key: &Key) -> Option<&Entry> {
        self.entries.iter().find(|e| &e.key == key)
    }

    pub(crate) fn blocked(&self, key: &Key) -> bool {
        self.find(key).is_some_and(Entry::blocked)
    }

    pub(crate) fn blocked_info(&self, info: &PluginInfo) -> bool {
        !self.entries.is_empty() && Key::of(info).is_some_and(|k| self.blocked(&k))
    }

    pub(crate) fn failures(&self, key: &Key) -> u8 {
        self.find(key).map_or(0, |e| e.failures)
    }

    pub(crate) fn problem_entries(&self) -> &[Entry] {
        &self.entries
    }

    pub(crate) fn blocked_entries(&self) -> Vec<Entry> {
        self.entries
            .iter()
            .filter(|e| e.blocked())
            .cloned()
            .collect()
    }

    fn save(&self, entries: &[Entry]) -> io::Result<()> {
        if entries.len() > MAX_ENTRIES {
            return Err(io::Error::other("plug-in blacklist is full"));
        }
        let Some(file) = &self.file else {
            return Ok(()); // In-memory test store, never writes the user's preferences.
        };
        let parent = file
            .parent()
            .ok_or_else(|| io::Error::other("no config directory"))?;
        std::fs::create_dir_all(parent)?;
        let data = serde_json::to_vec_pretty(entries).map_err(io::Error::other)?;
        if data.len() as u64 > MAX_FILE {
            return Err(io::Error::other("plug-in blacklist is too large"));
        }
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        temp.write_all(&data)?;
        temp.as_file().sync_all()?;
        temp.persist(file).map_err(|e| e.error)?;
        Ok(())
    }

    /// Disable the library, or re-enable it explicitly (which also clears its quarantine).
    /// A failed preference save leaves the user's previous choice intact.
    pub(crate) fn set(&mut self, key: Key, name: String, disable: bool) -> io::Result<bool> {
        let before = self.blocked(&key);
        let mut next = self.entries.clone();
        if disable {
            if let Some(entry) = next.iter_mut().find(|e| e.key == key) {
                entry.manual = true;
                entry.name = name;
            } else {
                next.push(Entry {
                    key,
                    name,
                    manual: true,
                    failures: 0,
                });
            }
        } else {
            next.retain(|e| e.key != key);
        }
        self.save(&next)?;
        self.entries = next;
        Ok(before != disable)
    }

    /// A successful scan clears its failure count. Three failed scans quarantine the library.
    /// Returns whether eligibility changed, even if the preference store cannot be written.
    pub(crate) fn scanned(&mut self, key: Key, success: bool) -> bool {
        let before = self.blocked(&key);
        if before {
            return false; // A user could have disabled the library while its scan was in flight.
        }
        let mut next = self.entries.clone();
        if success {
            next.retain(|e| e.key != key);
        } else if let Some(entry) = next.iter_mut().find(|e| e.key == key) {
            entry.failures = entry.failures.saturating_add(1);
        } else if next.len() < MAX_ENTRIES {
            next.push(Entry {
                name: key.description(),
                key: key.clone(),
                manual: false,
                failures: 1,
            });
        }
        if next != self.entries {
            if let Err(error) = self.save(&next) {
                tracing::warn!(%error, "could not persist plug-in scan quarantine");
            }
            self.entries = next;
        }
        before != self.blocked(&key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_blacklist_round_trips_and_releases_quarantine() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config").join("plugin-blocks.json");
        let key = Key::Vst3(dir.path().join("Synth.vst3"));
        let mut store = Store::load(Some(file.clone()));
        assert!(!store.scanned(key.clone(), false));
        assert!(!store.scanned(key.clone(), false));
        assert!(store.scanned(key.clone(), false));
        assert!(store.blocked(&key));
        let mut store = Store::load(Some(file.clone()));
        assert!(store.blocked(&key));
        assert!(store.set(key.clone(), "Synth".into(), false).unwrap());
        assert!(!store.blocked(&key));
        assert!(store.set(key.clone(), "Synth".into(), true).unwrap());
        assert!(Store::load(Some(file.clone())).blocked(&key));
        assert!(
            !store.scanned(key.clone(), true),
            "rescans do not silently undo manual blocks"
        );
        assert!(store.blocked(&key));
        assert!(store.set(key.clone(), "Synth".into(), false).unwrap());
        assert!(!Store::load(Some(file)).blocked(&key));
    }

    #[test]
    fn instruments_inside_a_blocked_bundle_and_symlink_alias_share_one_key() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = dir.path().join("Test.vst3");
        let binary = bundle.join("Contents").join("test.so");
        std::fs::create_dir_all(binary.parent().unwrap()).unwrap();
        std::fs::write(&binary, b"").unwrap();
        let key = Key::library(Format::Vst3, &bundle).unwrap();
        assert_eq!(Key::library(Format::Vst3, &binary), Some(key.clone()));
        #[cfg(unix)]
        {
            let alias = dir.path().join("Alias.vst3");
            std::os::unix::fs::symlink(&bundle, &alias).unwrap();
            assert_eq!(Key::library(Format::Vst3, &alias), Some(key.clone()));
        }
        assert_ne!(Key::library(Format::Clap, &bundle), Some(key));
        for info in prowave_plugin_host::bundled_effects() {
            assert!(Key::of(&info).is_none());
        }
    }

    #[test]
    fn a_failed_manual_save_does_not_change_live_preference() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("not-a-dir");
        std::fs::write(&parent, b"file").unwrap();
        let mut store = Store::load(Some(parent.join("plugin-blocks.json")));
        let key = Key::AudioUnit("test".into());
        assert!(store.set(key.clone(), "Test".into(), true).is_err());
        assert!(!store.blocked(&key));
    }
}

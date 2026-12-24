//! The Loop Browser: every loop of the folder and the folders inside it, with its tags. The
//! search and the Instrument and Genre menus narrow the list. Green loops are software
//! instrument loops (they carry their notes), blue ones audio.
use super::scan::LoopEntry;
use super::scan::Scan;
use crate::apple_loops::LoopTags;
use crate::i18n::trf;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::TryRecvError;

/// The most loops taken from a walk at a time, so that a large library does not stall a frame.
const PER_FRAME: usize = 2_000;
/// The longest path read from the file that remembers the folder.
const MAX_PATH_BYTES: u64 = 8_192;

#[derive(Default)]
pub struct LoopsPane {
    pub dir: Option<PathBuf>,
    /// The folder `found` is of.
    pub scanned: Option<PathBuf>,
    pub scan: Option<Scan>,
    pub found: Vec<LoopEntry>,
    pub search: String,
    /// The category and genre chosen; empty: all of them.
    pub instrument: String,
    pub genre: String,
    /// Where the chosen folder is remembered, instead of the config folder (tests).
    pub folder_file: Option<PathBuf>,
}

impl LoopsPane {
    /// Reads the folder again the next time the pane is shown.
    pub fn reset(&mut self) {
        self.dir = None;
        self.scanned = None;
        self.scan = None;
        self.found.clear();
    }

    /// Takes what the walk of the folder has found so far, starting one for a folder that was
    /// not walked. Says whether there is more to come.
    pub fn collect(&mut self) -> bool {
        let dir = match &self.dir {
            Some(dir) => dir.clone(),
            None => {
                let dir = self.start_dir();
                self.dir = Some(dir.clone());
                dir
            }
        };
        if self.scanned.as_ref() != Some(&dir) {
            self.found.clear();
            self.scan = Scan::start(dir.clone());
            self.scanned = Some(dir);
        }
        let Some(scan) = &self.scan else { return false };
        for _ in 0..PER_FRAME {
            match scan.results.try_recv() {
                Ok(entry) => self.found.push(entry),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.scan = None;
                    return false;
                }
            }
        }
        true
    }

    fn remembered_in(&self) -> Option<PathBuf> {
        self.folder_file
            .clone()
            .or_else(|| crate::recent_files::config_dir().map(|d| d.join("loop-folder")))
    }

    /// The remembered folder, else Pro Wave's loops.
    fn start_dir(&self) -> PathBuf {
        use std::io::Read;
        self.remembered_in()
            .and_then(|f| {
                let mut text = String::new();
                std::fs::File::open(f)
                    .and_then(|f| f.take(MAX_PATH_BYTES).read_to_string(&mut text))
                    .ok()?;
                Some(PathBuf::from(text.trim()))
            })
            .filter(|d| d.is_dir())
            .or_else(crate::loops::factory_folder)
            .or_else(super::home)
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// Choose Folder…: lists `folder` from now on, also in later runs.
    pub fn choose(&mut self, folder: PathBuf) {
        if let Some(file) = self.remembered_in() {
            remember(&file, &folder);
        }
        self.dir = Some(folder);
    }

    pub fn shows(&self, entry: &LoopEntry) -> bool {
        let tags = entry.tags.as_ref();
        entry_matches(&entry.name, tags, &self.search)
            && (self.instrument.is_empty() || tags.is_some_and(|t| t.category == self.instrument))
            && (self.genre.is_empty() || tags.is_some_and(|t| t.genre == self.genre))
    }

    /// The categories or genres the loops found have.
    pub fn choices(&self, of: impl Fn(&LoopTags) -> &str) -> BTreeSet<String> {
        self.found
            .iter()
            .filter_map(|e| e.tags.as_ref())
            .map(|t| of(t).to_string())
            .filter(|v| !v.is_empty())
            .collect()
    }
}

fn remember(file: &Path, folder: &Path) {
    let saved = file
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(file, folder.to_string_lossy().as_bytes()));
    if let Err(e) = saved {
        tracing::warn!("could not save the loop folder: {e}");
    }
}

/// The second line of a loop: tempo, key, category and beat count.
pub fn line(tags: &LoopTags) -> String {
    let mut text = tags.summary();
    if let Some(beats) = tags.beats {
        if !text.is_empty() {
            text.push_str(" · ");
        }
        text.push_str(&trf("{} beats", &[&beats]));
    }
    text
}

/// Whether a file shows for `search`: its name, or any of its Apple Loops tags, matches.
pub fn entry_matches(name: &str, tags: Option<&LoopTags>, search: &str) -> bool {
    let needle = search.trim().to_lowercase();
    name.to_lowercase().contains(&needle) || tags.is_some_and(|t| t.matches(&needle))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn tags(category: &str, genre: &str) -> Option<LoopTags> {
        Some(LoopTags {
            category: category.into(),
            genre: genre.into(),
            key: "G".into(),
            beats: Some(8),
            ..LoopTags::default()
        })
    }

    fn entry(name: &str, tags: Option<LoopTags>) -> LoopEntry {
        LoopEntry {
            path: PathBuf::from(name),
            name: name.into(),
            tags,
        }
    }

    #[test]
    fn a_file_shows_for_a_search_that_matches_its_name_or_its_tags() {
        let tags = tags("Bass", "Funk");
        assert!(entry_matches("Funky.caf", tags.as_ref(), "funk"));
        assert!(entry_matches("Funky.caf", tags.as_ref(), " BASS "));
        assert!(!entry_matches("Funky.caf", tags.as_ref(), "drums"));
        assert!(
            !entry_matches("Funky.caf", None, "bass"),
            "no tags, no match"
        );
        assert!(entry_matches("Funky.caf", None, ""));
    }

    #[test]
    fn the_instrument_and_genre_menus_narrow_the_list() {
        let mut v = LoopsPane {
            found: vec![
                entry("a.caf", tags("Bass", "Urban")),
                entry("b.caf", tags("Drums", "Urban")),
                entry("c.wav", None),
            ],
            ..LoopsPane::default()
        };
        let shown = |v: &LoopsPane| v.found.iter().filter(|e| v.shows(e)).count();
        assert_eq!(shown(&v), 3);
        assert_eq!(v.choices(|t| &t.category).len(), 2);
        assert_eq!(v.choices(|t| &t.genre).len(), 1);
        v.genre = "Urban".into();
        assert_eq!(shown(&v), 2);
        v.instrument = "Drums".into();
        assert_eq!(shown(&v), 1);
        assert_eq!(line(&tags("Bass", "").unwrap()), "G · Bass · 8 beats");
    }

    #[test]
    fn a_chosen_folder_is_listed_again_in_a_later_run() {
        let dir = tempfile::tempdir().unwrap();
        let loops = dir.path().join("Loops");
        std::fs::create_dir(&loops).unwrap();
        std::fs::write(loops.join("a.wav"), b"").unwrap();
        let file = dir.path().join("settings/loop-folder");
        let mut v = LoopsPane {
            folder_file: Some(file.clone()),
            ..LoopsPane::default()
        };
        v.choose(loops.clone());
        let mut later = LoopsPane {
            folder_file: Some(file),
            ..LoopsPane::default()
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while later.collect() {
            assert!(std::time::Instant::now() < deadline, "not scanned");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(later.dir.as_deref(), Some(loops.as_path()));
        assert_eq!(later.found.len(), 1);
    }
}

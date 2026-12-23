//! The Loop Browser: every loop of the folder and the folders inside it, with its tags. The
//! search and the Instrument and Genre menus narrow the list. Green loops are software
//! instrument loops (they carry their notes), blue ones audio.
use super::scan::LoopEntry;
use super::scan::Scan;
use crate::apple_loops::LoopTags;
use std::collections::BTreeSet;
use std::path::PathBuf;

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
}

impl LoopsPane {
    /// Reads the folder again the next time the pane is shown.
    pub fn reset(&mut self) {
        self.dir = None;
        self.scanned = None;
        self.scan = None;
        self.found.clear();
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

/// Whether a file shows for `search`: its name, or any of its Apple Loops tags, matches.
pub fn entry_matches(name: &str, tags: Option<&LoopTags>, search: &str) -> bool {
    let needle = search.trim().to_lowercase();
    name.to_lowercase().contains(&needle) || tags.is_some_and(|t| t.matches(&needle))
}

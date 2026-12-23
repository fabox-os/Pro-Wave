//! All Files (Logic: the All Files browser): walks the disk like the Finder. It lists folders,
//! audio, MIDI files, movies, patches and projects, sorted by name, date, size or kind. A
//! click prelistens audio, a double-click opens a folder or adds a file, and files can be
//! dragged onto the Tracks area.
use super::scan::Entry;
use super::scan::Sort;
use std::path::PathBuf;

/// Folders kept for Back.
const MAX_HISTORY: usize = 100;

#[derive(Default)]
pub struct FilesPane {
    pub dir: Option<PathBuf>,
    /// The folder and order `entries` are of.
    pub listed: Option<(PathBuf, Sort)>,
    pub entries: Vec<Entry>,
    pub history: Vec<PathBuf>,
    pub search: String,
    pub sort: Sort,
}

impl FilesPane {
    /// Reads the folder again the next time the pane is shown.
    pub fn reset(&mut self) {
        self.listed = None;
    }

    pub fn go(&mut self, to: PathBuf) {
        if let Some(from) = self.dir.replace(to) {
            if self.history.len() >= MAX_HISTORY {
                self.history.remove(0);
            }
            self.history.push(from);
        }
        self.search.clear();
    }

    pub fn back(&mut self) {
        if let Some(to) = self.history.pop() {
            self.dir = Some(to);
            self.search.clear();
        }
    }
}

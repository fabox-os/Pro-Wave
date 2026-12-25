//! All Files (Logic: the All Files browser): walks the disk like the Finder. It lists folders,
//! audio, MIDI files, movies, patches and projects, sorted by name, date, size or kind. A
//! click prelistens audio, a double-click opens a folder or adds a file, and files can be
//! dragged onto the Tracks area.
use super::scan::{self, Entry, Sort};
use super::{home, other_kind, Other};
use crate::i18n::tr;
use crate::ViewState;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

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
    /// A folder being listed on a thread, for an interface that must not wait for it.
    pub reading: Option<(PathBuf, Receiver<Vec<Entry>>)>,
}

impl FilesPane {
    /// Reads the folder again the next time the pane is shown.
    pub fn reset(&mut self) {
        self.listed = None;
        self.reading = None;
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

    /// The folder on show: the home folder to start.
    pub fn folder(&mut self) -> PathBuf {
        self.dir
            .get_or_insert_with(|| home().unwrap_or_else(|| PathBuf::from(".")))
            .clone()
    }

    /// Sorts what is listed again when the order was changed.
    fn follow_sort(&mut self) {
        if let Some((_, sort)) = self.listed.as_mut() {
            if *sort != self.sort {
                *sort = self.sort;
                scan::order(&mut self.entries, self.sort);
            }
        }
    }

    fn take(&mut self, dir: PathBuf, entries: Vec<Entry>) {
        self.entries = entries;
        scan::order(&mut self.entries, self.sort);
        self.listed = Some((dir, self.sort));
    }

    /// Lists the folder on show, if it is not listed yet.
    pub fn refresh(&mut self) {
        let dir = self.folder();
        if self.listed.as_ref().is_none_or(|(d, _)| *d != dir) {
            let entries = scan::list(&dir, wanted);
            self.take(dir, entries);
        } else {
            self.follow_sort();
        }
    }

    /// [`FilesPane::refresh`] without waiting: the folder is read on a thread, and `done` is
    /// called there when it has been. Says whether a folder is still being read.
    pub fn refresh_in_background(&mut self, done: impl FnOnce() + Send + 'static) -> bool {
        let dir = self.folder();
        if let Some((of, rx)) = &self.reading {
            match rx.try_recv() {
                Ok(entries) => {
                    let of = of.clone();
                    self.reading = None;
                    self.take(of, entries);
                }
                Err(TryRecvError::Empty) if *of == dir => return true,
                Err(_) => self.reading = None,
            }
        }
        if self.listed.as_ref().is_some_and(|(d, _)| *d == dir) {
            self.follow_sort();
            return false;
        }
        // What was listed is of another folder.
        self.entries.clear();
        self.listed = None;
        let (tx, rx) = mpsc::channel();
        let of = dir.clone();
        let spawned = crate::host::Builder::new()
            .name("prowave-files".into())
            .spawn(move || {
                // The pane may have gone on to another folder.
                let _ = tx.send(scan::list(&of, wanted));
                done();
            });
        match spawned {
            Ok(_) => self.reading = Some((dir, rx)),
            Err(e) => {
                tracing::warn!("cannot list a folder: {e}");
                self.take(dir, Vec::new());
            }
        }
        self.reading.is_some()
    }

    /// The entries the search lets through, as places in `entries`.
    pub fn shown(&self) -> Vec<usize> {
        let needle = self.search.trim().to_lowercase();
        (0..self.entries.len())
            .filter(|&i| self.entries[i].name.to_lowercase().contains(&needle))
            .collect()
    }
}

/// Whether All Files lists a file of this name.
pub fn wanted(path: &Path) -> bool {
    crate::import::is_audio_path(path)
        || crate::midi_file::is_midi_path(path)
        || other_kind(path).is_some()
}

/// What kind of file, as the list says it.
pub fn kind(e: &Entry) -> &'static str {
    if e.folder {
        tr("Folder")
    } else if crate::midi_file::is_midi_path(&e.path) {
        tr("MIDI")
    } else {
        match other_kind(&e.path) {
            Some(Other::Movie) => tr("Movie"),
            Some(Other::Patch) => tr("Patch"),
            Some(Other::Project) => tr("Project"),
            None => tr("Audio"),
        }
    }
}

/// A size as the Finder writes it (1 KB = 1000 bytes).
pub fn size_text(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{} KB", bytes / 1_000),
        1_000_000..1_000_000_000 => format!("{:.1} MB", bytes as f64 / 1e6),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

pub fn sort_name(sort: Sort) -> &'static str {
    match sort {
        Sort::Name => tr("Name"),
        Sort::Date => tr("Date Modified"),
        Sort::Size => tr("Size"),
        Sort::Kind => tr("Kind"),
    }
}

/// Whether a click on `e` plays it.
pub fn is_sound(e: &Entry) -> bool {
    !e.folder && crate::import::is_audio_path(&e.path) && other_kind(&e.path).is_none()
}

/// A click on a row: a folder opens, a sound is played or stopped. Returns whether the folder
/// on show changed.
pub fn clicked(s: &mut ViewState, e: &Entry) -> bool {
    if e.folder {
        s.browser.files.go(e.path.clone());
        return true;
    }
    if is_sound(e) {
        s.browser.preview.toggle(&e.path);
    }
    false
}

/// A double click on a file: it is added to the song. An Apple Loop is matched to the project,
/// as from the Loop Browser.
pub fn double_clicked(s: &mut ViewState, e: &Entry) {
    if e.folder {
        return;
    }
    if is_sound(e) && crate::apple_loops::read_file(&e.path).is_some() {
        s.loop_pick = Some(e.path.clone());
    } else {
        s.browser.preview.stop();
        s.open_paths.push(e.path.clone());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn all_files_lists_what_can_be_added_and_says_its_kind() {
        let dir = tempfile::tempdir().unwrap();
        for f in ["b.wav", "song.mid", "notes.txt", "clip.mov", ".hidden.wav"] {
            std::fs::write(dir.path().join(f), b"1234").unwrap();
        }
        std::fs::create_dir(dir.path().join("Drums")).unwrap();
        let mut entries = scan::list(dir.path(), wanted);
        scan::order(&mut entries, Sort::Name);
        let kinds: Vec<_> = entries.iter().map(|e| (e.name.as_str(), kind(e))).collect();
        assert_eq!(
            kinds,
            [
                ("Drums", "Folder"),
                ("b.wav", "Audio"),
                ("clip.mov", "Movie"),
                ("song.mid", "MIDI"),
            ]
        );
        assert_eq!(entries[1].size, 4);
    }

    #[test]
    fn back_returns_to_the_folder_before() {
        let mut v = FilesPane::default();
        v.go(PathBuf::from("/a"));
        v.go(PathBuf::from("/a/b"));
        v.go(PathBuf::from("/c"));
        v.back();
        assert_eq!(v.dir.as_deref(), Some(Path::new("/a/b")));
        v.back();
        v.back();
        assert_eq!(v.dir.as_deref(), Some(Path::new("/a")));
    }

    #[test]
    fn sizes_read_like_the_finder() {
        assert_eq!(size_text(999), "999 B");
        assert_eq!(size_text(12_300), "12 KB");
        assert_eq!(size_text(4_500_000), "4.5 MB");
        assert_eq!(size_text(2_000_000_000), "2.0 GB");
    }

    /// Waits for the folder being read in the background.
    fn settle(v: &mut FilesPane) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while v.refresh_in_background(|| {}) {
            assert!(std::time::Instant::now() < deadline, "not listed");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn a_folder_read_on_a_thread_replaces_the_one_left() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Drums")).unwrap();
        std::fs::write(dir.path().join("a.wav"), b"").unwrap();
        std::fs::write(dir.path().join("Drums/kick.wav"), b"").unwrap();
        let mut v = FilesPane {
            dir: Some(dir.path().to_path_buf()),
            ..FilesPane::default()
        };
        settle(&mut v);
        let names = |v: &FilesPane| {
            v.shown()
                .iter()
                .map(|&i| v.entries[i].name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&v), ["Drums", "a.wav"]);
        v.search = "A.W".into();
        assert_eq!(names(&v), ["a.wav"]);
        // Gone on before it was read: what arrives is of the folder asked for last.
        v.go(dir.path().join("Drums"));
        v.refresh_in_background(|| {});
        v.back();
        v.go(dir.path().join("Drums"));
        settle(&mut v);
        assert_eq!(names(&v), ["kick.wav"]);
        // A folder that cannot be read lists nothing.
        v.go(dir.path().join("gone"));
        settle(&mut v);
        assert!(v.entries.is_empty() && v.listed.is_some());
    }

    #[test]
    fn a_click_opens_a_folder_and_a_double_click_adds_a_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Drums")).unwrap();
        std::fs::write(dir.path().join("a.wav"), b"").unwrap();
        std::fs::write(dir.path().join("b.mid"), b"").unwrap();
        let mut s = ViewState::new();
        s.browser.files.dir = Some(dir.path().to_path_buf());
        s.browser.files.refresh();
        let [folder, sound, midi] = [0, 1, 2].map(|i| s.browser.files.entries[i].clone());
        assert!(!clicked(&mut s, &sound));
        assert!(s.browser.preview.is_on(&sound.path));
        double_clicked(&mut s, &sound);
        assert!(s.browser.preview.playing().is_none());
        assert_eq!(s.open_paths, std::slice::from_ref(&sound.path));
        assert!(!clicked(&mut s, &midi), "nothing to play");
        assert!(clicked(&mut s, &folder));
        assert_eq!(s.browser.files.dir.as_deref(), Some(folder.path.as_path()));
        assert!(s.browser.preview.playing().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_named_as_a_sound_is_not_listed() {
        let dir = tempfile::tempdir().unwrap();
        // A link to a device stands for what is no regular file.
        std::os::unix::fs::symlink("/dev/null", dir.path().join("trap.wav")).unwrap();
        std::fs::write(dir.path().join("real.wav"), b"").unwrap();
        let names: Vec<String> = scan::list(dir.path(), wanted)
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(names, ["real.wav"]);
    }
}

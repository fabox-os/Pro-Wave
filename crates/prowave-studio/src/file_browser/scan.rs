//! What the browsers list: the loops of a folder and the folders inside it, read with their
//! tags on a thread, and the entries of one folder for All Files.
use crate::apple_loops;
use crate::apple_loops::LoopTags;
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::SystemTime;

/// A folder of All Files with more entries than this shows only these.
pub const MAX_ENTRIES: usize = 5_000;
/// The most loops the Loop Browser lists.
pub const MAX_LOOPS: usize = 20_000;
/// The most folders looked into, and how deep.
const MAX_FOLDERS: usize = 5_000;
const MAX_DEPTH: usize = 8;

/// One loop of the Loop Browser.
#[derive(Clone, Debug)]
pub struct LoopEntry {
    pub path: PathBuf,
    pub name: String,
    pub tags: Option<LoopTags>,
}

/// A walk of a folder of loops on a thread.
pub struct Scan {
    pub results: Receiver<LoopEntry>,
    /// Set when the walk is no longer wanted, so the thread stops early.
    cancel: Arc<AtomicBool>,
}

impl Scan {
    pub fn start(dir: PathBuf) -> Option<Self> {
        let (tx, results) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        crate::host::Builder::new()
            .name("loop-tags".into())
            .spawn(move || walk(&dir, &stop, |entry| tx.send(entry).is_ok()))
            .ok()?;
        Some(Self { results, cancel })
    }
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// The audio files under `dir` (hidden ones left out), folder by folder, given to `found`
/// until it says to stop.
fn walk(dir: &Path, cancel: &AtomicBool, mut found: impl FnMut(LoopEntry) -> bool) {
    let mut folders = vec![(dir.to_path_buf(), 0)];
    let (mut walked, mut listed) = (0, 0);
    while let Some((folder, depth)) = folders.pop() {
        walked += 1;
        if walked > MAX_FOLDERS || cancel.load(Ordering::Relaxed) {
            return;
        }
        let Ok(read) = std::fs::read_dir(&folder) else {
            continue;
        };
        let mut entries: Vec<_> = read
            .flatten()
            .take(MAX_ENTRIES)
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
            .filter(|(name, _)| !name.starts_with('.'))
            .collect();
        entries.sort_by_key(|(name, _)| name.to_lowercase());
        let mut inside = Vec::new();
        for (name, path) in entries {
            if path.is_dir() {
                if depth < MAX_DEPTH {
                    inside.push((path, depth + 1));
                }
                continue;
            }
            // Not a FIFO or a device named as a sound: reading one could never end.
            if !crate::import::is_audio_path(&path) || !path.is_file() {
                continue;
            }
            let tags = apple_loops::read_file(&path);
            listed += 1;
            if listed > MAX_LOOPS
                || cancel.load(Ordering::Relaxed)
                || !found(LoopEntry { path, name, tags })
            {
                return;
            }
        }
        folders.extend(inside.into_iter().rev());
    }
}

/// One line of All Files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub folder: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// The order of All Files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Name,
    /// The newest first.
    Date,
    /// The largest first.
    Size,
    Kind,
}

impl Sort {
    pub const ALL: [Sort; 4] = [Sort::Name, Sort::Date, Sort::Size, Sort::Kind];
}

/// Folders first, then as `sort` says, then by name.
pub fn order(entries: &mut [Entry], sort: Sort) {
    let ext = |e: &Entry| {
        e.path
            .extension()
            .map(|x| x.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    };
    entries.sort_by(|a, b| {
        b.folder
            .cmp(&a.folder)
            .then_with(|| match sort {
                Sort::Name => std::cmp::Ordering::Equal,
                Sort::Date => b.modified.cmp(&a.modified),
                Sort::Size => b.size.cmp(&a.size),
                Sort::Kind => ext(a).cmp(&ext(b)),
            })
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

/// The folders and the files of `dir` that `wanted` says, hidden entries left out. A folder
/// that cannot be read lists nothing.
pub fn list(dir: &Path, wanted: impl Fn(&Path) -> bool) -> Vec<Entry> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    read.flatten()
        .take(MAX_ENTRIES)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            let meta = std::fs::metadata(&path).ok()?;
            let folder = meta.is_dir();
            // Not a FIFO or a device named as a sound: reading one could never end.
            let listed = folder || meta.is_file() && wanted(&path);
            (!name.starts_with('.') && listed).then(|| Entry {
                path,
                name,
                folder,
                size: if folder { 0 } else { meta.len() },
                modified: meta.modified().ok(),
            })
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn loops_are_found_in_the_folders_inside_too() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("Hip Hop").join("Drums");
        std::fs::create_dir_all(&sub).unwrap();
        for f in ["z.caf", "notes.txt", ".hidden.wav"] {
            std::fs::write(dir.path().join(f), b"").unwrap();
        }
        std::fs::write(sub.join("a.wav"), b"").unwrap();
        let mut names = Vec::new();
        walk(dir.path(), &AtomicBool::new(false), |e| {
            names.push(e.name);
            true
        });
        assert_eq!(names, ["z.caf", "a.wav"]);
        // A cancelled walk, and one the receiver has given up on, stop.
        let mut seen = 0;
        walk(dir.path(), &AtomicBool::new(true), |_| {
            seen += 1;
            true
        });
        walk(dir.path(), &AtomicBool::new(false), |_| {
            seen += 1;
            false
        });
        assert_eq!(seen, 1);
    }

    #[test]
    fn folders_come_first_and_each_order_is_kept() {
        let entry = |name: &str, folder: bool, size: u64, secs: u64| Entry {
            path: PathBuf::from(name),
            name: name.into(),
            folder,
            size,
            modified: Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs)),
        };
        let mut all = vec![
            entry("b.wav", false, 10, 3),
            entry("Drums", true, 0, 1),
            entry("a.mid", false, 30, 2),
            entry("c.aif", false, 20, 9),
        ];
        let names = |all: &mut Vec<Entry>, sort| {
            order(all, sort);
            all.iter().map(|e| e.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(
            names(&mut all, Sort::Name),
            ["Drums", "a.mid", "b.wav", "c.aif"]
        );
        assert_eq!(
            names(&mut all, Sort::Date),
            ["Drums", "c.aif", "b.wav", "a.mid"]
        );
        assert_eq!(
            names(&mut all, Sort::Size),
            ["Drums", "a.mid", "c.aif", "b.wav"]
        );
        assert_eq!(
            names(&mut all, Sort::Kind),
            ["Drums", "c.aif", "a.mid", "b.wav"]
        );
    }

    #[test]
    fn a_missing_folder_lists_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(list(&dir.path().join("gone"), |_| true).is_empty());
    }
}

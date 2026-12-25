//! Reads a folder of drum samples for the Drum Shelf: every audio file in it, however deep, with
//! the kind its name and folders say it is (see `shelf_sort.rs`), in the order people sort
//! names. Nothing in the folder is changed. Runs on a background thread.
use crate::shelf_sort::natural_cmp;
use crate::shelf_sort::sort_path;
use crate::shelf_sort::SoundKind;
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

/// Folders deeper than this are not read.
const MAX_DEPTH: usize = 8;
/// A folder with more audio files than this is read only as far as this.
pub const MAX_SAMPLES: usize = 6000;

/// One sample of a kit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfSample {
    pub path: PathBuf,
    pub kind: SoundKind,
}

impl ShelfSample {
    /// The name shown: the path from the folder that was opened.
    pub fn shown(&self, root: &Path) -> String {
        self.path
            .strip_prefix(root)
            .unwrap_or(&self.path)
            .to_string_lossy()
            .replace('\\', "/")
    }
}

/// What reading a folder found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub samples: Vec<ShelfSample>,
    /// The folder held more audio than [`MAX_SAMPLES`].
    pub cut: bool,
}

/// The kit's samples as paths for the sorter: the folder's own name first, so a folder called
/// "Kicks" names what is in it.
fn sorted_name(root: &Path, path: &Path) -> String {
    let base = root.parent().unwrap_or(root);
    path.strip_prefix(base)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Reads `root` and what is under it until `stop` is set. Hidden files and folders (a name
/// that starts with a dot) and loops are listed too; the caller decides what to show.
pub fn read_folder(root: &Path, stop: &AtomicBool) -> Listing {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    let mut cut = false;
    let mut pending: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = pending.pop() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if !hidden && depth < MAX_DEPTH {
                    pending.push((path, depth + 1));
                }
            } else if kind.is_file() && !hidden && crate::import::is_audio_path(&path) {
                if found.len() >= MAX_SAMPLES {
                    cut = true;
                    continue;
                }
                found.push((sorted_name(root, &path), path));
            }
        }
    }
    found.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    Listing {
        samples: found
            .into_iter()
            .map(|(name, path)| ShelfSample {
                kind: sort_path(&name),
                path,
            })
            .collect(),
        cut,
    }
}

/// How many samples of each kind, in the order of [`SoundKind::ALL`], for the kinds there are.
pub fn counts(samples: &[ShelfSample]) -> Vec<(SoundKind, usize)> {
    SoundKind::ALL
        .into_iter()
        .filter_map(|k| {
            let n = samples.iter().filter(|s| s.kind == k).count();
            (n > 0).then_some((k, n))
        })
        .collect()
}

/// The pads a kit goes on: the sample (an index into `samples`) of each of the sixteen.
pub fn pads(samples: &[ShelfSample]) -> [Option<usize>; crate::shelf_sort::PADS] {
    let kinds: Vec<SoundKind> = samples.iter().map(|s| s.kind).collect();
    crate::shelf_sort::assign_pads(&kinds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(dir: &Path, rel: &str) {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"x").unwrap();
    }

    #[test]
    fn a_folder_is_read_with_each_samples_kind_in_natural_order() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("My Kit");
        for f in [
            "Kicks/Kick 10.wav",
            "Kicks/Kick 2.wav",
            "Snares/Snare 1.flac",
            "Hats/Closed Hat.wav",
            "Hats/Open Hat.wav",
            "Loops/Beat 120bpm.wav",
            "notes.txt",
            ".hidden/Kick 9.wav",
        ] {
            touch(&root, f);
        }
        let listing = read_folder(&root, &AtomicBool::new(false));
        let names: Vec<String> = listing.samples.iter().map(|s| s.shown(&root)).collect();
        assert_eq!(
            names,
            [
                "Hats/Closed Hat.wav",
                "Hats/Open Hat.wav",
                "Kicks/Kick 2.wav",
                "Kicks/Kick 10.wav",
                "Loops/Beat 120bpm.wav",
                "Snares/Snare 1.flac"
            ]
        );
        let kinds: Vec<SoundKind> = listing.samples.iter().map(|s| s.kind).collect();
        assert_eq!(
            kinds,
            [
                SoundKind::ClosedHat,
                SoundKind::OpenHat,
                SoundKind::Kick,
                SoundKind::Kick,
                SoundKind::Loop,
                SoundKind::Snare
            ]
        );
        assert!(!listing.cut);
        let by_kind = counts(&listing.samples);
        assert_eq!(by_kind[0], (SoundKind::Kick, 2));
        // The kit goes on the pads: kick, snare, closed hat, open hat; never the loop.
        let p = pads(&listing.samples);
        assert_eq!(p[0].map(|i| listing.samples[i].kind), Some(SoundKind::Kick));
        assert_eq!(
            p[2].map(|i| listing.samples[i].kind),
            Some(SoundKind::Snare)
        );
        assert!(p
            .iter()
            .flatten()
            .all(|i| listing.samples[*i].kind != SoundKind::Loop));
    }

    #[test]
    fn a_folder_that_is_not_there_or_a_stop_reads_nothing() {
        let none = read_folder(Path::new("/nowhere/at/all"), &AtomicBool::new(false));
        assert!(none.samples.is_empty());
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "Kick.wav");
        let stopped = read_folder(dir.path(), &AtomicBool::new(true));
        assert!(stopped.samples.is_empty());
    }
}

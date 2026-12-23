//! The Onyx Drum Vault (Window > Onyx Drum Vault; the Drum Shelf in the code): a folder of drum samples, sorted by what each one is
//! (kick, snare, hats, toms...), and a button that puts the kit on the sixteen pads of the
//! Drum Machine of the selected track.
//!
//! The folder is read on a background thread (`shelf_kit.rs`). The window shows how many samples
//! of each kind there are (a click on a kind lists only those), every sample with its kind, and
//! the sixteen pads as the kit would fill them, before anything is changed.
use crate::shelf_kit::read_folder;
use crate::shelf_kit::Listing;
use crate::shelf_sort::SoundKind;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc::channel;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

/// A folder being read.
pub struct Reading {
    pub rx: Receiver<Listing>,
    stop: Arc<AtomicBool>,
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The window's state.
#[derive(Default)]
pub struct Shelf {
    pub open: bool,
    pub folder: Option<PathBuf>,
    pub listing: Listing,
    pub reading: Option<Reading>,
    /// List only samples of this kind.
    pub filter: Option<SoundKind>,
    /// A folder panel to open on the next frame.
    pub pick: bool,
    /// What the last load did.
    pub note: Option<String>,
    /// The length of each sample listed, once read (`None`: it could not be).
    pub lengths: std::collections::HashMap<PathBuf, Option<f64>>,
}

impl Shelf {
    /// Starts reading `folder`.
    pub fn read(&mut self, folder: PathBuf) {
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (root, flag) = (folder.clone(), stop.clone());
        let spawned = std::thread::Builder::new()
            .name("prowave-shelf".into())
            .spawn(move || {
                let _ = tx.send(read_folder(&root, &flag));
            });
        if spawned.is_ok() {
            self.folder = Some(folder);
            self.listing = Listing::default();
            self.filter = None;
            self.note = None;
            self.lengths.clear();
            self.reading = Some(Reading { rx, stop });
        }
    }
}

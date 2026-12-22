//! A stand-in for `rfd::FileDialog` in a browser, which has no file dialog that answers at once.
//! Every dialog answers "nothing chosen" and notes that it was asked for, so the app can say so
//! instead of doing nothing (see [`take_asked`]).
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

static ASKED: AtomicBool = AtomicBool::new(false);

/// Whether a file dialog was asked for since the last call.
pub fn take_asked() -> bool {
    ASKED.swap(false, Ordering::Relaxed)
}

/// A file dialog that cannot be shown.
#[derive(Default)]
pub struct FileDialog;

impl FileDialog {
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    #[must_use]
    pub fn add_filter<T: AsRef<str>>(self, _name: impl Into<String>, _extensions: &[T]) -> Self {
        self
    }

    #[must_use]
    pub fn set_file_name(self, _name: impl Into<String>) -> Self {
        self
    }

    #[must_use]
    pub fn set_title(self, _title: impl Into<String>) -> Self {
        self
    }

    #[must_use]
    pub fn set_directory<P: AsRef<std::path::Path>>(self, _path: P) -> Self {
        self
    }

    #[must_use]
    pub fn set_can_create_directories(self, _can: bool) -> Self {
        self
    }

    fn asked<T>() -> Option<T> {
        ASKED.store(true, Ordering::Relaxed);
        None
    }

    pub fn pick_file(self) -> Option<PathBuf> {
        Self::asked()
    }

    pub fn pick_files(self) -> Option<Vec<PathBuf>> {
        Self::asked()
    }

    pub fn pick_folder(self) -> Option<PathBuf> {
        Self::asked()
    }

    pub fn pick_folders(self) -> Option<Vec<PathBuf>> {
        Self::asked()
    }

    pub fn save_file(self) -> Option<PathBuf> {
        Self::asked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dialog_chooses_nothing_and_says_it_was_asked_once() {
        assert!(FileDialog::new()
            .add_filter("Audio", &["wav"])
            .pick_file()
            .is_none());
        assert!(take_asked());
        assert!(!take_asked());
    }
}

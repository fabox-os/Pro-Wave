//! Media held in memory, by path: where there is no file system (a browser), the host puts a
//! file's bytes here and [`crate::AudioFile`] and streamed regions read them as they would read
//! the file. Nothing puts anything here on a desktop.
//!
//! The disk streaming code reads this, never the audio thread.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

static FILES: Mutex<Option<HashMap<PathBuf, Arc<[u8]>>>> = Mutex::new(None);

fn files() -> MutexGuard<'static, Option<HashMap<PathBuf, Arc<[u8]>>>> {
    FILES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Makes `bytes` readable as the file `path`, replacing what was there.
pub fn insert(path: impl Into<PathBuf>, bytes: impl Into<Arc<[u8]>>) {
    files()
        .get_or_insert_with(HashMap::new)
        .insert(path.into(), bytes.into());
}

/// The bytes of `path`, if it is held in memory.
pub fn get(path: &Path) -> Option<Arc<[u8]>> {
    files().as_ref()?.get(path).cloned()
}

/// Forgets `path`.
pub fn remove(path: &Path) {
    if let Some(files) = files().as_mut() {
        files.remove(path);
    }
}

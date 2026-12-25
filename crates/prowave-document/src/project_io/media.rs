//! Where a session keeps the media of a project while it is open.
use super::*;

/// Root of all extracted project media.
pub fn media_root() -> PathBuf {
    crate::host::temp_dir().join("prowave-media")
}

/// Where this session's audio recordings go until the project is saved.
pub fn recordings_dir() -> PathBuf {
    session_media_dir().join("recordings")
}

/// Where File > Bounce > Regions in Place… writes its audio until the project is saved.
pub fn bounces_dir() -> PathBuf {
    session_media_dir().join("bounces")
}

/// This process's media folder (`<temp>/prowave-media/<pid>`), removed on exit.
pub fn session_media_dir() -> PathBuf {
    media_root().join(crate::host::process_id().to_string())
}

/// Folder the media of an opened project is extracted to (unique per open).
pub fn media_dir_for(path: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("project");
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    session_media_dir().join(format!("{stem}-{n}"))
}

/// On exit (after the engine has closed its files): delete the media this session extracted.
pub fn remove_session_media() {
    let dir = session_media_dir();
    if dir.exists() {
        if let Err(e) = std::fs::remove_dir_all(&dir) {
            tracing::warn!("cannot remove {}: {e}", dir.display());
        }
    }
}

/// On launch: delete media left by sessions that crashed more than `max_age` ago, except the
/// folders in `keep` (the audio of recovery copies, see `tidemark`).
pub fn remove_stale_media(max_age: std::time::Duration, keep: &[PathBuf]) {
    let Ok(entries) = std::fs::read_dir(media_root()) else {
        return;
    };
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > max_age);
        if old && e.path() != session_media_dir() && !keep.contains(&e.path()) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

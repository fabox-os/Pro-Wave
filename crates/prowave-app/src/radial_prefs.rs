//! Whether right-clicks in the Tracks area and the Piano Roll open the radial menu
//! (`radial_menu`) or the classic menu. Kept in `context-menu.txt` so the next start opens
//! menus the same way; the classic menu is the default, and both menus carry entries to
//! switch to the other.
use std::path::{Path, PathBuf};

/// The saved choice, or the classic menu when nothing is saved (or the file cannot be read).
pub(crate) fn load() -> bool {
    file().is_some_and(|f| f.parent().is_some_and(load_from))
}

/// Saves the choice, best effort. Tests run menu entries; they must not change settings.
pub(crate) fn save(radial: bool) {
    if cfg!(test) {
        return;
    }
    let Some(file) = file() else { return };
    if let Some(dir) = file.parent() {
        save_to(dir, radial);
    }
}

/// Reads the choice from `dir`, the config folder used by [`save_to`].
pub(crate) fn load_from(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("context-menu.txt"))
        .map(|text| text.trim() == "mode=radial")
        .unwrap_or(false)
}

/// Writes `radial` to `context-menu.txt` in `dir`, best effort.
pub(crate) fn save_to(dir: &Path, radial: bool) {
    let text = if radial {
        "mode=radial\n"
    } else {
        "mode=classic\n"
    };
    let result = std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(dir.join("context-menu.txt"), text));
    if let Err(e) = result {
        tracing::warn!("could not save the context menu choice: {e}");
    }
}

/// `<config folder>/prowave/context-menu.txt`.
fn file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join("context-menu.txt"))
}

#[cfg(test)]
mod tests {
    use super::{load_from, save_to};

    #[test]
    fn the_choice_round_trips_and_defaults_to_classic() {
        let dir = std::env::temp_dir().join(format!(
            "prowave-context-menu-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = std::fs::create_dir_all(&dir);
        assert!(!load_from(&dir), "nothing saved: the classic menu");
        save_to(&dir, true);
        assert!(load_from(&dir));
        save_to(&dir, false);
        assert!(!load_from(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

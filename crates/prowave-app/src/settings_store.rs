//! The small settings files (language, interface size, key commands…). On the desktop they are
//! files in the config folder. A browser has no file system, so there the same paths are keys
//! of the page's local storage, which keeps them across reloads.
use std::io;
use std::path::{Path, PathBuf};

/// The folder of the settings, if there is one.
pub(crate) fn dir() -> Option<PathBuf> {
    #[cfg(target_arch = "wasm32")]
    return Some(PathBuf::from("/settings"));
    #[cfg(not(target_arch = "wasm32"))]
    crate::recent_files::config_dir()
}

/// Where the setting `name` is kept.
pub(crate) fn file(name: &str) -> Option<PathBuf> {
    Some(dir()?.join(name))
}

/// The text of a setting of at most `most` bytes. A file from disk is not trusted: a longer
/// one is refused.
pub(crate) fn read(path: &Path, most: u64) -> io::Result<String> {
    let text = read_text(path, most)?;
    if text.len() as u64 > most {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file too large",
        ));
    }
    Ok(text)
}

#[cfg(not(target_arch = "wasm32"))]
fn read_text(path: &Path, most: u64) -> io::Result<String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(most.saturating_add(1))
        .read_to_end(&mut bytes)?;
    String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(target_arch = "wasm32")]
fn read_text(path: &Path, _most: u64) -> io::Result<String> {
    prowave_wasm::host::setting_read(&path.to_string_lossy())
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}

/// Replaces a setting. On the desktop the old file stays until the new one is whole.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut aside = path.as_os_str().to_owned();
    aside.push(".new");
    std::fs::write(&aside, text)?;
    std::fs::rename(&aside, path)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn write(path: &Path, text: &str) -> io::Result<()> {
    prowave_wasm::host::setting_write(&path.to_string_lossy(), text)
        .map_err(|e| io::Error::other(format!("{e:?}")))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_comes_back_and_a_long_one_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new-folder").join("language.txt");
        assert!(read(&path, 16).is_err());
        write(&path, "fr\n").unwrap();
        write(&path, "de\n").unwrap();
        assert_eq!(read(&path, 16).unwrap(), "de\n");
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        write(&path, &"x".repeat(17)).unwrap();
        assert!(read(&path, 16).is_err());
    }
}

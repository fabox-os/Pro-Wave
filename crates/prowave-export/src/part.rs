//! Writing a file under a temporary name and renaming it into place.
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

/// Runs `write` on a new file next to `path`, then renames it to `path`. The temporary file is
/// removed when anything fails.
pub(crate) fn write_then_rename(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>,
) -> io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    let part = path.with_file_name(name);
    let result = File::create(&part).and_then(|file| {
        let mut out = BufWriter::new(file);
        write(&mut out)?;
        out.flush()?;
        std::fs::rename(&part, path)
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

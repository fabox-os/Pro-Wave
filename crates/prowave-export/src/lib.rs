//! What leaves Pro Wave as files: the level stage of a bounce (Normalize), the reduction to
//! 16 or 24 bits (dither), the PCM containers (WAVE, AIFF, CAF), the ADM Broadcast Wave file of
//! an object-based mix (ITU-R BS.2076) and the AAF file of an arrangement.
//!
//! Nothing here runs on the audio thread. Writers write next to the file's final name first and
//! rename, so a failed export never leaves half a file under that name.

pub mod aaf;
pub mod adm;
pub mod aiff;
pub mod caf;
pub mod dither;
pub mod level;
mod part;
pub mod pcm;
pub mod wav;

pub use dither::Dither;
pub use level::Normalize;
pub use pcm::{Audio, Container, Resolution};

use std::path::{Path, PathBuf};

/// How an audio file is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Format {
    pub container: Container,
    pub resolution: Resolution,
    /// Applies to 16 and 24 bits only.
    pub dither: Dither,
}

/// Writes `audio` to `path`.
pub fn write(path: &Path, audio: &Audio, format: Format) -> std::io::Result<()> {
    match format.container {
        Container::Wave => wav::write(path, audio, format.resolution, format.dither, &[]),
        Container::Aiff => aiff::write(path, audio, format.resolution, format.dither),
        Container::Caf => caf::write(path, audio, format.resolution, format.dither),
    }
}

/// The bytes of the file [`write`] makes, for where there is no file system (a browser).
pub fn to_bytes(audio: &Audio, format: Format) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    match format.container {
        Container::Wave => wav::write_to(
            &mut out,
            audio,
            format.resolution,
            format.dither,
            &[],
            wav::RIFF_LIMIT,
        )?,
        Container::Aiff => aiff::write_to(&mut out, audio, format.resolution, format.dither)?,
        Container::Caf => caf::write_to(&mut out, audio, format.resolution, format.dither)?,
    }
    Ok(out)
}

/// The names of the two files of a split stereo export: `Name.L.wav` and `Name.R.wav`, as Logic
/// names them.
pub fn split_paths(path: &Path) -> [PathBuf; 2] {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = path
        .extension()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    ["L", "R"].map(|side| path.with_file_name(format!("{stem}.{side}.{extension}")))
}

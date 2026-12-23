//! Projects without a file system: a `.prowave` archive made from, and read into, media held
//! in memory. The bytes are the desktop's file format.
use crate::model::Project;
use crate::waker::Waker;
use prowave_engine::memfs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// The archive of a project.
pub(crate) fn pack(p: &Project) -> Result<Vec<u8>, String> {
    let (doc, media) = crate::project_io::to_doc(p);
    prowave_project::to_bytes(&doc, &media, memfs::get).map_err(|e| e.to_string())
}

/// Whether a file picked or dropped into the page can be brought into a project.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn can_import(path: &Path) -> bool {
    crate::import::is_audio_path(path)
        || crate::midi_file::is_midi_path(path)
        || crate::score_import::is_supported_path(path)
        || crate::rex_import::is_supported_path(path)
}

/// A folder in memory that no other import or open uses.
pub(crate) fn fresh_folder(kind: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    Path::new("/web").join(kind).join(n.to_string())
}

/// The project of an archive, named `name`, and warnings about media that could not be read.
pub(crate) fn unpack(
    bytes: &[u8],
    name: &str,
    waker: &Waker,
) -> Result<(Project, Vec<String>), String> {
    let (doc, media) = prowave_project::from_bytes(bytes).map_err(|e| e.to_string())?;
    let folder = fresh_folder("projects");
    for (path, data) in media {
        memfs::insert(folder.join(path), data);
    }
    let (mut p, warnings) = crate::project_io::from_doc(&doc, &folder, waker);
    p.name = name.to_string();
    Ok((p, warnings))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_project_with_audio_survives_the_browser_storage() {
        let waker = Waker::default();
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("take.wav");
        prowave_engine::write_wav(&wav, &[0.25; 9600], 48_000).unwrap();
        let held = fresh_folder("imports").join("take.wav");
        memfs::insert(held.clone(), std::fs::read(&wav).unwrap());
        let mut p = Project::demo();
        p.tempo = 97.0;
        crate::import::import_audio(&mut p, &held, &waker).unwrap();
        let bytes = pack(&p).unwrap();

        let (back, warnings) = unpack(&bytes, "Stored", &waker).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((back.name.as_str(), back.tempo), ("Stored", 97.0));
        assert_eq!(back.tracks.len(), p.tracks.len());
        let audio = back.tracks.last().unwrap().regions[0]
            .audio
            .as_ref()
            .unwrap();
        assert_eq!(audio.file.frames, 4800);
        // Its audio is held anew, so the first copy can go.
        memfs::remove(&held);
        assert!(prowave_engine::AudioFile::open(&audio.file.path).is_ok());
        assert!(unpack(b"junk", "x", &waker).is_err());
    }
}

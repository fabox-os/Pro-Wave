//! A project file as bytes, for a host without a file system: the browser keeps the same
//! `.prowave` archive in its own storage (OPFS) and downloads it unchanged.
use crate::{read_zip, write_zip, MediaFile, ProjectDoc, ProjectError, MAX_JSON_BYTES};
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::Arc;

/// The most audio a project held in memory may carry.
pub const MAX_MEMORY_MEDIA_BYTES: u64 = 1 << 30;

/// The media of an archive read with [`from_bytes`]: each `media/…` path and its bytes.
pub type MemoryMedia = Vec<(String, Vec<u8>)>;

/// The `.prowave` archive of a project; `read` gives the bytes of each media file's source.
pub fn to_bytes(
    doc: &ProjectDoc,
    media: &[MediaFile],
    read: impl Fn(&Path) -> Option<Arc<[u8]>>,
) -> Result<Vec<u8>, ProjectError> {
    let out = write_zip(Cursor::new(Vec::new()), doc, media, &|source| {
        let bytes = read(source).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("{}: not held in memory", source.display()),
            )
        })?;
        Ok(Box::new(Cursor::new(bytes)))
    })?;
    Ok(out.into_inner())
}

/// Reads an archive held in memory. The same limits apply as when reading a file, and media
/// outside `media/` or with a path that climbs out of it is ignored.
pub fn from_bytes(bytes: &[u8]) -> Result<(ProjectDoc, MemoryMedia), ProjectError> {
    from_bytes_with_limit(bytes, MAX_MEMORY_MEDIA_BYTES)
}

fn from_bytes_with_limit(
    bytes: &[u8],
    max_media: u64,
) -> Result<(ProjectDoc, MemoryMedia), ProjectError> {
    let mut media = MemoryMedia::new();
    let doc = read_zip(
        Cursor::new(bytes),
        MAX_JSON_BYTES,
        max_media,
        |rel, entry, limit| {
            // Archive paths use `/`.
            let name: Vec<_> = rel.iter().map(|p| p.to_string_lossy()).collect();
            let mut data = Vec::new();
            entry.take(limit).read_to_end(&mut data)?;
            let len = data.len() as u64;
            media.push((name.join("/"), data));
            Ok(len)
        },
    )?;
    Ok((doc, media))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn doc() -> ProjectDoc {
        ProjectDoc {
            name: "In memory".into(),
            tempo: 101.0,
            ..Default::default()
        }
    }

    fn media(source: &str) -> MediaFile {
        MediaFile {
            zip_path: "media/0_take.wav".into(),
            source: source.into(),
        }
    }

    #[test]
    fn a_project_and_its_audio_go_to_bytes_and_back_and_match_the_file_format() {
        let audio: Arc<[u8]> = Arc::from(&b"RIFF audio"[..]);
        let bytes = to_bytes(&doc(), &[media("/web/take.wav")], |_| Some(audio.clone())).unwrap();
        let (read, files) = from_bytes(&bytes).unwrap();
        assert_eq!((read.name.as_str(), read.tempo), ("In memory", 101.0));
        assert_eq!(files, [("media/0_take.wav".to_string(), audio.to_vec())]);
        // The desktop opens the same bytes as a file.
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.prowave");
        std::fs::write(&file, &bytes).unwrap();
        let loaded = crate::load(&file, &dir.path().join("out")).unwrap();
        assert_eq!(loaded.name, "In memory");
        assert_eq!(
            std::fs::read(dir.path().join("out/media/0_take.wav")).unwrap(),
            audio.to_vec()
        );
    }

    #[test]
    fn missing_media_too_much_of_it_and_junk_are_errors() {
        assert!(to_bytes(&doc(), &[media("/gone.wav")], |_| None).is_err());
        let audio: Arc<[u8]> = Arc::from(vec![0u8; 100]);
        let bytes = to_bytes(&doc(), &[media("/x.wav")], |_| Some(audio.clone())).unwrap();
        assert!(matches!(
            from_bytes_with_limit(&bytes, 99),
            Err(ProjectError::TooLarge(99))
        ));
        assert!(from_bytes_with_limit(&bytes, 100).is_ok());
        assert!(from_bytes(b"not a project").is_err());
        assert!(from_bytes(&bytes[..bytes.len() / 2]).is_err());
    }
}

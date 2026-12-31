//! Explicit, bounded embedded audio extraction. ZIP member names are never filesystem paths.
use super::{warn, Result, Warnings};
use crate::{MediaFile, ProjectDoc, MAX_MEDIA_BYTES};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs::{File, OpenOptions},
    io::{Read, Seek},
    path::{Path, PathBuf},
};
use symphonia::core::{
    codecs::DecoderOptions, formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions,
    probe::Hint,
};
use zip::ZipArchive;

const MAX_MEMBER: u64 = 4 << 30;
const MAX_MEDIA_FILES: usize = 4096;

#[derive(Clone, Copy, Debug)]
pub(super) struct Info {
    pub rate: u32,
    pub channels: usize,
    pub frames: u64,
}
impl Info {
    pub fn seconds(self) -> f64 {
        self.frames as f64 / f64::from(self.rate)
    }
}
fn known_audio(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|s| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "wav"
                | "wave"
                | "aiff"
                | "aif"
                | "aifc"
                | "flac"
                | "caf"
                | "ogg"
                | "mp3"
                | "m4a"
                | "mp4"
                | "aac"
        )
    })
}
/// Probe container and supported codec (no decoding or executing arbitrary bundled data).
fn info(path: &Path) -> Result<Info> {
    if !known_audio(path) {
        return Err("unsupported audio extension".into());
    }
    let file = File::open(path).map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("not a regular audio file".into());
    }
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let format = symphonia::default::get_probe()
        .format(
            &hint,
            MediaSourceStream::new(Box::new(file), Default::default()),
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| e.to_string())?
        .format;
    let params = &format.default_track().ok_or("no audio track")?.codec_params;
    symphonia::default::get_codecs()
        .make(params, &DecoderOptions::default())
        .map_err(|e| e.to_string())?;
    let rate = params
        .sample_rate
        .filter(|r| (1..=192_000).contains(r))
        .ok_or("unsupported audio sample rate")?;
    let channels = params
        .channels
        .map(|c| c.count())
        .filter(|c| (1..=64).contains(c))
        .ok_or("unsupported audio channel count")?;
    let frames = params
        .n_frames
        .filter(|f| *f > 0 && *f <= (MAX_MEMBER * 8))
        .ok_or("unknown or excessive audio duration")?;
    Ok(Info {
        rate,
        channels,
        frames,
    })
}

pub(super) fn safe_name(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 4096
        && !path.contains(['\\', ':', '\0'])
        && path
            .split('/')
            .all(|c| !c.is_empty() && c != "." && c != "..")
}
#[derive(Clone, Debug)]
pub(super) struct Asset {
    pub archive_path: String,
    pub info: Info,
}

pub(super) struct Reader<'a, R: Read + Seek> {
    pub zip: &'a mut ZipArchive<R>,
    pub dir: &'a Path,
    cached: HashMap<String, Option<Asset>>,
    budget: u64,
}
impl<'a, R: Read + Seek> Reader<'a, R> {
    pub fn new(zip: &'a mut ZipArchive<R>, dir: &'a Path) -> Self {
        Self {
            zip,
            dir,
            cached: HashMap::new(),
            budget: MAX_MEDIA_BYTES,
        }
    }
    pub fn get(&mut self, name: &str, w: &mut Warnings) -> Result<Option<Asset>> {
        if !safe_name(name) || !known_audio(Path::new(name)) {
            warn(
                w,
                "Unsafe or unsupported embedded audio paths were skipped.",
            );
            return Ok(None);
        }
        if let Some(asset) = self.cached.get(name) {
            return Ok(asset.clone());
        }
        if self.cached.len() >= MAX_MEDIA_FILES {
            return Err("too many embedded audio files".into());
        }
        let index = self.cached.len();
        let asset = self.extract(name, index, w)?;
        self.cached.insert(name.to_owned(), asset.clone());
        Ok(asset)
    }
    fn extract(&mut self, name: &str, index: usize, w: &mut Warnings) -> Result<Option<Asset>> {
        let Ok(mut entry) = self.zip.by_name(name) else {
            warn(
                w,
                "Some embedded audio files were missing from the archive.",
            );
            return Ok(None);
        };
        if !entry.is_file() || entry.encrypted() || entry.enclosed_name().is_none() {
            warn(
                w,
                "Non-file or encrypted audio archive members were skipped.",
            );
            return Ok(None);
        }
        let size = entry.size();
        if size > self.budget || size > MAX_MEMBER {
            return Err("embedded audio exceeds size limit".into());
        }
        let archive_path = crate::media_path(index, Path::new(name));
        let output = self.dir.join(&archive_path);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&output)
            .map_err(|e| e.to_string())?;
        let copied = std::io::copy(&mut (&mut entry).take(size + 1), &mut file)
            .map_err(|e| e.to_string())?;
        drop(file);
        if copied != size {
            return Err("embedded audio size does not match ZIP directory".into());
        }
        self.budget -= copied;
        match info(&output) {
            Ok(info) => Ok(Some(Asset { archive_path, info })),
            Err(_) => {
                let _ = std::fs::remove_file(output);
                warn(w, "Unsupported audio codec or unknown file duration; some embedded audio was skipped.");
                Ok(None)
            }
        }
    }
}

pub(super) struct ExportEntry {
    pub source: PathBuf,
    pub asset: Asset,
    pub size: u64,
}
pub(super) struct Writer<'a> {
    sources: HashMap<&'a str, &'a Path>,
    pub entries: BTreeMap<String, ExportEntry>,
    unavailable: BTreeSet<String>,
    budget: u64,
}
impl<'a> Writer<'a> {
    pub fn new(media: &'a [MediaFile]) -> Self {
        Self {
            sources: media
                .iter()
                .filter(|m| crate::is_media_path(&m.zip_path))
                .map(|m| (m.zip_path.as_str(), m.source.as_path()))
                .collect(),
            entries: BTreeMap::new(),
            unavailable: BTreeSet::new(),
            budget: MAX_MEDIA_BYTES,
        }
    }
    pub fn get(&mut self, native_path: &str, w: &mut Warnings) -> Result<Option<Asset>> {
        if let Some(e) = self.entries.get(native_path) {
            return Ok(Some(e.asset.clone()));
        }
        if self.unavailable.contains(native_path) {
            return Ok(None);
        }
        let Some(source) = self.sources.get(native_path).copied() else {
            warn(
                w,
                "Audio media is unavailable; audio regions referencing it were not exported.",
            );
            self.unavailable.insert(native_path.to_owned());
            return Ok(None);
        };
        let metadata = match std::fs::metadata(source) {
            Ok(m) if m.is_file() => m,
            _ => {
                warn(
                    w,
                    "Audio media is unavailable; audio regions referencing it were not exported.",
                );
                self.unavailable.insert(native_path.to_owned());
                return Ok(None);
            }
        };
        let size = metadata.len();
        if self.entries.len() >= MAX_MEDIA_FILES || size > self.budget || size > MAX_MEMBER {
            return Err("audio export exceeds media limit".into());
        }
        let info = match info(source) {
            Ok(info) => info,
            Err(_) => {
                warn(w, "Unsupported audio codec or unknown file duration; some audio was not exported.");
                self.unavailable.insert(native_path.to_owned());
                return Ok(None);
            }
        };
        let generated = crate::media_path(self.entries.len(), source);
        let archive_path = format!(
            "audio/{}",
            generated.strip_prefix("media/").unwrap_or(&generated)
        );
        let asset = Asset { archive_path, info };
        self.entries.insert(
            native_path.to_owned(),
            ExportEntry {
                source: source.to_path_buf(),
                asset: asset.clone(),
                size,
            },
        );
        self.budget -= size;
        Ok(Some(asset))
    }
}

/// Conversion stages native audio in an isolated temporary directory and only passes referenced
/// media to the destination writer. Never follow project-document paths outside that directory.
pub(super) fn native_media(doc: &ProjectDoc, dir: &Path) -> Vec<MediaFile> {
    let paths = doc
        .tracks
        .iter()
        .flat_map(|t| t.regions.iter())
        .filter_map(|r| r.audio.as_deref())
        .filter(|p| crate::is_media_path(p))
        .collect::<BTreeSet<_>>();
    paths
        .into_iter()
        .map(|p| MediaFile {
            zip_path: p.to_owned(),
            source: dir.join(p),
        })
        .collect()
}

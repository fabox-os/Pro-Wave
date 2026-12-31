//! Reading Logic Pro `.logicx` project bundles: the bundle layout, the metadata plists and the
//! ProjectData envelope.
//!
//! A `.logicx` is a macOS bundle (a directory) that Logic can save as a package or inside a
//! plain project folder. It holds one or more alternatives under `Alternatives/NNN/`; each has
//! a `MetaData.plist` with the tempo, key, time signature, sample rate and channel count, and
//! the undocumented `ProjectData` binary. `Resources/ProjectInformation.plist` names the active
//! alternative and the Logic version. This reader resolves both save shapes, follows the active
//! alternative, and reads the two plists.
//!
//! `ProjectData` is a chunk-based binary with mixed endianness and no index. [`read`] checks its
//! signature and size and reports them. [`read_full`] also decodes the channel strips, the
//! plug-ins (Audio Units with their state, stock plug-ins, the Sampler's instrument file) and
//! the MIDI and audio regions, where the reader can decode them. The layouts are described in
//! `LOGICX-FORMAT-SPEC.md`, under "What the real file shows".
//!
//! A project is untrusted input: both plists and `ProjectData` are capped before they are read,
//! and every file is canonicalised and must stay inside the bundle, so a symlink in a downloaded
//! project cannot point the reader at another file. `ProjectData` is read through a byte cap,
//! and every scan bounds-checks each read, so a corrupt file gives an [`Error`], never a panic.
#![deny(clippy::unwrap_used, clippy::expect_used)]

mod bundle;
mod embedded;
mod model;
mod project_data;

pub use bundle::{
    copy, set_metadata, verify, BundleError, Changes, CopyReport, SetReport, VerifyReport,
    MAX_FILES, TEMPO_RANGE,
};

pub use embedded::{Embedded, FileRef, JsonDocument};
pub use model::{
    AudioRegion, FullProject, MidiNote, MidiRegion, PluginFormat, PluginSlot, Track, TrackKind,
};

use plist::{Dictionary, Value};
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The largest plist the reader accepts (8 MiB). Logic's own are kilobytes.
pub const MAX_PLIST_BYTES: usize = 8 * 1024 * 1024;

/// The largest `ProjectData` the reader accepts (64 MiB). Real projects are 1-50 MB.
pub const MAX_PROJECT_DATA_BYTES: usize = 64 * 1024 * 1024;

/// The first four bytes of a Logic `ProjectData` file.
const PROJECT_DATA_MAGIC: [u8; 4] = [0x23, 0x47, 0xC0, 0xAB];

/// Logic's tempo when the plist does not name one.
const DEFAULT_TEMPO: f64 = 120.0;

/// What a `.logicx` bundle says about its project.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    /// The bundle name without the `.logicx` extension.
    pub name: String,
    /// Quarter notes per minute (120 when `MetaData.plist` does not say).
    pub tempo: f64,
    /// The key signature as Logic writes it (for example `C Major`), when present.
    pub key_signature: Option<String>,
    /// The time signature as Logic writes it (for example `4/4`), when present.
    pub time_signature: Option<String>,
    /// Sample rate in Hz, when present.
    pub sample_rate: Option<f64>,
    /// Output channel count, when present.
    pub channels: Option<u32>,
    /// The active alternative's number (`Alternatives/NNN`).
    pub alternative: u32,
    /// The Logic version that wrote the project, when present.
    pub logic_version: Option<String>,
    /// The size of the active alternative's `ProjectData` file.
    pub project_data_bytes: u64,
}

/// Why a project could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The path is not a `.logicx` bundle, nor a folder holding exactly one.
    NotABundle,
    /// A file the layout requires is absent.
    Missing { path: String },
    /// A file is larger than the reader accepts.
    TooLarge { path: String, limit: usize },
    /// A plist could not be parsed, or is not a dictionary.
    Plist { path: String, message: String },
    /// `ProjectData` does not begin with Logic's signature.
    BadProjectData,
    /// `ProjectData` is shorter than its own root header says: the file was cut short.
    Truncated {
        path: String,
        expected: u64,
        actual: u64,
    },
    /// A file the layout names resolves outside the bundle (through a symlink).
    OutsideBundle { path: String },
    /// The file system returned an error.
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotABundle => f.write_str("the path is not a Logic project bundle"),
            Self::Missing { path } => write!(f, "missing {path}"),
            Self::TooLarge { path, limit } => write!(f, "{path} is larger than {limit} bytes"),
            Self::Plist { path, message } => write!(f, "{path}: {message}"),
            Self::BadProjectData => f.write_str("ProjectData does not have Logic's signature"),
            Self::Truncated {
                path,
                expected,
                actual,
            } => write!(
                f,
                "{path} is truncated: it holds {actual} bytes where its header declares {expected}"
            ),
            Self::OutsideBundle { path } => write!(f, "{path} resolves outside the bundle"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Reads a Logic project from a `.logicx` package, or from a plain folder holding one.
pub fn read(path: &Path) -> Result<Project, Error> {
    let bundle = locate_bundle(path)?;
    let name = bundle
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("Untitled")
        .to_string();
    let (alternative, logic_version) = project_information(&bundle)?;
    let alternative_dir = bundle
        .join("Alternatives")
        .join(format!("{alternative:03}"));
    let metadata = metadata_for(&bundle, &alternative_dir)?;
    let project_data_bytes = check_project_data(&bundle, &alternative_dir.join("ProjectData"))?;
    Ok(Project {
        name,
        tempo: metadata_tempo(&metadata).unwrap_or(DEFAULT_TEMPO),
        key_signature: metadata_key(&metadata),
        time_signature: metadata_time_signature(&metadata),
        sample_rate: number(&metadata, "sampleRate"),
        channels: integer(&metadata, "channelCount"),
        alternative,
        logic_version,
        project_data_bytes,
    })
}

/// Reads a Logic project and decodes its channel strips, plug-ins and regions, from the active
/// alternative's `ProjectData`. The metadata in [`FullProject::info`] is what [`read`] returns.
///
/// Errors when the bundle does not read, or when `ProjectData` is truncated or not a Logic
/// file. A strip or plug-in the scanners do not recognise is left out, not an error.
pub fn read_full(path: &Path) -> Result<FullProject, Error> {
    let info = read(path)?;
    let bundle = locate_bundle(path)?;
    let alternative_dir = bundle
        .join("Alternatives")
        .join(format!("{:03}", info.alternative));
    let project_data = alternative_dir.join("ProjectData");
    let bytes = read_project_data(&bundle, &project_data)?;
    let metadata = metadata_for(&bundle, &alternative_dir)?;
    let mut audio_files = string_list(&metadata, "AudioFiles");
    if audio_files.is_empty() {
        if let Ok(media) = bundle.join("Media").canonicalize() {
            if bundle
                .canonicalize()
                .is_ok_and(|root| media.starts_with(root))
            {
                audio_files = local_audio_files(&media);
            }
        }
    }
    decode_project_data(
        info,
        &bytes,
        &audio_files,
        &project_data.display().to_string(),
    )
}

/// Decodes a compatible ProjectData payload already extracted from a user-provided
/// GarageBand archive. Unknown headers are rejected rather than guessed. The
/// caller supplies only verified project metadata and audio-file ordering.
pub fn read_embedded_project_data(
    mut info: Project,
    bytes: &[u8],
    audio_files: &[String],
) -> Result<FullProject, Error> {
    let source = format!("{}: embedded ProjectData", info.name);
    info.project_data_bytes = bytes.len() as u64;
    decode_project_data(info, bytes, audio_files, &source)
}

fn decode_project_data(
    info: Project,
    bytes: &[u8],
    audio_files: &[String],
    source: &str,
) -> Result<FullProject, Error> {
    if bytes.len() > MAX_PROJECT_DATA_BYTES {
        return Err(Error::TooLarge {
            path: source.to_string(),
            limit: MAX_PROJECT_DATA_BYTES,
        });
    }
    let assembly = project_data::assemble(bytes, source, audio_files)?;
    let referenced_files = embedded::scan(bytes)
        .paths()
        .into_iter()
        .map(str::to_string)
        .collect();
    Ok(FullProject {
        info,
        referenced_files,
        song_tempo: assembly.song_tempo,
        tracks: assembly.tracks,
        unassigned_plugins: assembly.unassigned,
        audio_regions: assembly.audio_regions,
        audio_files: assembly.audio_files,
        ticks_per_quarter: TICKS_PER_QUARTER,
    })
}

/// What the active alternative's `ProjectData` holds in plain sight: its binary plists, its JSON
/// documents and the files it refers to (see [`Embedded`]). Errors as [`read_full`] does when the
/// bundle or `ProjectData` cannot be read.
pub fn read_embedded(path: &Path) -> Result<Embedded, Error> {
    let info = read(path)?;
    let bundle = locate_bundle(path)?;
    let data = bundle
        .join("Alternatives")
        .join(format!("{:03}", info.alternative))
        .join("ProjectData");
    Ok(embedded::scan(&read_project_data(&bundle, &data)?))
}

/// The ticks per quarter note of every tick value. See [`FullProject::ticks_per_quarter`].
const TICKS_PER_QUARTER: u32 = 960;

/// Actual playable media paths below the already selected bundle Media directory. No links or
/// paths outside this directory are followed. This is a conservative name list, not an
/// arrangement: it may only be used to match a record's exact, unique file name.
pub fn local_audio_files(media: &Path) -> Vec<String> {
    let Ok(root) = media.canonicalize() else {
        return Vec::new();
    };
    if !root.is_dir() {
        return Vec::new();
    }
    let mut paths = Vec::new();
    let mut dirs = vec![root.clone()];
    let mut visited = 0;
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > MAX_FILES {
                paths.clear();
                return paths;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                dirs.push(entry.path());
                continue;
            }
            let path = entry.path();
            if !kind.is_file()
                || !path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    matches!(
                        e.to_ascii_lowercase().as_str(),
                        "wav"
                            | "wave"
                            | "aif"
                            | "aiff"
                            | "aifc"
                            | "caf"
                            | "flac"
                            | "mp3"
                            | "m4a"
                            | "aac"
                            | "ogg"
                    )
                })
            {
                continue;
            }
            if let Ok(rel) = path.strip_prefix(&root) {
                paths.push(
                    rel.iter()
                        .map(|p| p.to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
    }
    paths.sort_unstable();
    paths
}

/// The strings of an array in a plist (such as `AudioFiles`), in order; other entries are
/// skipped.
fn string_list(dictionary: &Dictionary, key: &str) -> Vec<String> {
    match lookup(dictionary, key) {
        Some(Value::Array(values)) => values
            .iter()
            .filter_map(|value| match value {
                Value::String(text) => Some(text.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Reads `ProjectData` whole, after the envelope checks and within the size cap.
fn read_project_data(bundle: &Path, path: &Path) -> Result<Vec<u8>, Error> {
    let shown = path.display().to_string();
    check_project_data(bundle, path)?;
    let file = std::fs::File::open(path).map_err(|e| Error::Io(format!("{shown}: {e}")))?;
    let mut bytes = Vec::new();
    // Reading one byte past the cap shows the file grew after its size was checked.
    file.take(MAX_PROJECT_DATA_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::Io(format!("{shown}: {e}")))?;
    if bytes.len() > MAX_PROJECT_DATA_BYTES {
        return Err(Error::TooLarge {
            path: shown,
            limit: MAX_PROJECT_DATA_BYTES,
        });
    }
    Ok(bytes)
}

/// The bundle directory: either the path itself, or the single `.logicx` inside a folder.
fn locate_bundle(path: &Path) -> Result<PathBuf, Error> {
    fn has_alternatives(path: &Path) -> bool {
        path.join("Alternatives").is_dir()
    }
    if !path.is_dir() {
        return Err(Error::NotABundle);
    }
    if has_alternatives(path) {
        return Ok(path.to_path_buf());
    }
    let entries =
        std::fs::read_dir(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    let mut found = None;
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
        let candidate = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir())
            && candidate
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("logicx"))
            && has_alternatives(&candidate)
        {
            if found.is_some() {
                // More than one bundle: the folder does not name one project.
                return Err(Error::NotABundle);
            }
            found = Some(candidate);
        }
    }
    found.ok_or(Error::NotABundle)
}

/// The tempo of a `MetaData.plist`: `BeatsPerMinute` as Logic writes it, or `tempo`.
fn metadata_tempo(metadata: &Dictionary) -> Option<f64> {
    number(metadata, "BeatsPerMinute")
        .or_else(|| number(metadata, "tempo"))
        .filter(|tempo| tempo.is_finite() && *tempo > 0.0)
}

/// The key of a `MetaData.plist` as "C Major": `SongKey` and `SongGenderKey` as Logic writes
/// them, or `keySignature`.
fn metadata_key(metadata: &Dictionary) -> Option<String> {
    if let Some(key) = string(metadata, "SongKey") {
        let mode = string(metadata, "SongGenderKey").unwrap_or_default();
        let mut mode = mode.trim().to_string();
        if let Some(first) = mode.get(..1) {
            mode = first.to_uppercase() + &mode[1..];
        }
        return Some(format!("{} {}", key.trim(), mode).trim().to_string());
    }
    string(metadata, "keySignature")
}

/// The time signature of a `MetaData.plist` as "4/4": `SongSignatureNumerator` and
/// `SongSignatureDenominator` as Logic writes them, or `timeSignature`.
fn metadata_time_signature(metadata: &Dictionary) -> Option<String> {
    match (
        integer(metadata, "SongSignatureNumerator"),
        integer(metadata, "SongSignatureDenominator"),
    ) {
        (Some(n), Some(d)) if n > 0 && d > 0 => Some(format!("{n}/{d}")),
        _ => string(metadata, "timeSignature"),
    }
}

/// The active alternative and the Logic version, from `Resources/ProjectInformation.plist`.
fn project_information(bundle: &Path) -> Result<(u32, Option<String>), Error> {
    let path = bundle.join("Resources/ProjectInformation.plist");
    let info = if path.exists() {
        Some(read_plist(bundle, &path)?)
    } else {
        None
    };
    // Without an explicit active alternative, prefer 000, then the first numbered folder
    // holding valid project data. Never silently switch away from an explicitly selected one.
    let chosen = info
        .as_ref()
        .and_then(|d| integer(d, "activeAlternative"))
        .or_else(|| default_alternative(bundle))
        .unwrap_or(0);
    let version = info
        .as_ref()
        .and_then(|d| string(d, "logicVersion").or_else(|| string(d, "LastSavedFrom")));
    Ok((chosen, version))
}
fn default_alternative(bundle: &Path) -> Option<u32> {
    let root = bundle.canonicalize().ok()?;
    let alternatives = root.join("Alternatives").canonicalize().ok()?;
    if !alternatives.starts_with(&root) {
        return None;
    }
    std::fs::read_dir(alternatives)
        .ok()?
        .take(MAX_FILES)
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            let index = name.parse::<u32>().ok()?;
            if name != format!("{index:03}") {
                return None;
            }
            let data = entry.path().join("ProjectData");
            (data.is_file() && data.canonicalize().is_ok_and(|p| p.starts_with(&root)))
                .then_some(index)
        })
        .min()
}

fn metadata_for(bundle: &Path, alternative: &Path) -> Result<Dictionary, Error> {
    let path = alternative.join("MetaData.plist");
    if !path.exists() && bundle.join("MetaData.plist").exists() {
        read_plist(bundle, &bundle.join("MetaData.plist"))
    } else {
        read_plist(bundle, &path)
    }
}

/// Reads a plist inside the bundle, with the size cap applied before the file is read.
fn read_plist(bundle: &Path, path: &Path) -> Result<Dictionary, Error> {
    let shown = path.display().to_string();
    if !path.exists() {
        return Err(Error::Missing { path: shown });
    }
    ensure_inside(bundle, path)?;
    let metadata = std::fs::metadata(path).map_err(|e| Error::Io(format!("{shown}: {e}")))?;
    if metadata.len() > MAX_PLIST_BYTES as u64 {
        return Err(Error::TooLarge {
            path: shown,
            limit: MAX_PLIST_BYTES,
        });
    }
    let bytes = std::fs::read(path).map_err(|e| Error::Io(format!("{shown}: {e}")))?;
    let value: Value = plist::from_bytes(&bytes).map_err(|e| Error::Plist {
        path: shown.clone(),
        message: e.to_string(),
    })?;
    match value {
        Value::Dictionary(dictionary) => Ok(dictionary),
        _ => Err(Error::Plist {
            path: shown,
            message: "the plist is not a dictionary".to_string(),
        }),
    }
}

/// Checks the `ProjectData` envelope: inside the bundle, within the cap, and with the magic.
fn check_project_data(bundle: &Path, path: &Path) -> Result<u64, Error> {
    let shown = path.display().to_string();
    if !path.exists() {
        return Err(Error::Missing { path: shown });
    }
    ensure_inside(bundle, path)?;
    let metadata = std::fs::metadata(path).map_err(|e| Error::Io(format!("{shown}: {e}")))?;
    if metadata.len() > MAX_PROJECT_DATA_BYTES as u64 {
        return Err(Error::TooLarge {
            path: shown,
            limit: MAX_PROJECT_DATA_BYTES,
        });
    }
    if metadata.len() < PROJECT_DATA_MAGIC.len() as u64 {
        return Err(Error::BadProjectData);
    }
    let mut magic = [0u8; PROJECT_DATA_MAGIC.len()];
    let mut file = std::fs::File::open(path).map_err(|e| Error::Io(format!("{shown}: {e}")))?;
    file.read_exact(&mut magic)
        .map_err(|e| Error::Io(format!("{shown}: {e}")))?;
    if magic != PROJECT_DATA_MAGIC {
        return Err(Error::BadProjectData);
    }
    Ok(metadata.len())
}

/// Canonicalises both paths and requires the file to stay inside the bundle.
fn ensure_inside(bundle: &Path, path: &Path) -> Result<(), Error> {
    let root = std::fs::canonicalize(bundle)
        .map_err(|e| Error::Io(format!("{}: {e}", bundle.display())))?;
    let target =
        std::fs::canonicalize(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    if !target.starts_with(&root) {
        return Err(Error::OutsideBundle {
            path: path.display().to_string(),
        });
    }
    Ok(())
}

/// A plist value by key, ignoring case (Apple's keys are not consistent between versions).
fn lookup<'a>(dictionary: &'a Dictionary, key: &str) -> Option<&'a Value> {
    dictionary
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, value)| value)
}

/// A number that Logic may store as a real, an integer or a string.
fn number(dictionary: &Dictionary, key: &str) -> Option<f64> {
    match lookup(dictionary, key)? {
        Value::Real(value) => Some(*value),
        Value::Integer(value) => value
            .as_signed()
            .map(|value| value as f64)
            .or_else(|| value.as_unsigned().map(|value| value as f64)),
        Value::String(value) => value.trim().parse().ok(),
        _ => None,
    }
}

fn integer(dictionary: &Dictionary, key: &str) -> Option<u32> {
    let value = number(dictionary, key)?;
    (0.0..=u32::MAX as f64)
        .contains(&value)
        .then_some(value.round() as u32)
}

fn string(dictionary: &Dictionary, key: &str) -> Option<String> {
    match lookup(dictionary, key)? {
        Value::String(value) => Some(value.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_accept_reals_integers_and_strings() {
        let mut dictionary = Dictionary::new();
        dictionary.insert("a".into(), Value::Real(96.5));
        dictionary.insert("b".into(), Value::Integer(44_100i64.into()));
        dictionary.insert("c".into(), Value::String("48000".into()));
        dictionary.insert("d".into(), Value::String("not a number".into()));
        assert_eq!(number(&dictionary, "a"), Some(96.5));
        assert_eq!(number(&dictionary, "b"), Some(44_100.0));
        assert_eq!(number(&dictionary, "c"), Some(48_000.0));
        assert_eq!(number(&dictionary, "d"), None);
        assert_eq!(integer(&dictionary, "B"), Some(44_100));
    }

    #[test]
    fn keys_are_matched_without_case() {
        let mut dictionary = Dictionary::new();
        dictionary.insert("Template".into(), Value::String("Song".into()));
        assert_eq!(string(&dictionary, "template").as_deref(), Some("Song"));
    }
}

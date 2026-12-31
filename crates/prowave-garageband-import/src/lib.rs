//! GarageBand `.band` projects, read-only: what is inside one, before any import.
//!
//! A `.band` is a bundle (a folder) on macOS and a zip on iPad and iPhone. Two families exist
//! (see `GARAGEBAND-FORMAT-SPEC.md` in the repository): GarageBand 10.x, whose arrangement is
//! the binary `Alternatives/<n>/ProjectData` with the same chunk format as Logic Pro, and the
//! older and iOS form, whose arrangement is an NSKeyedArchiver archive inside an XML
//! `projectData`.
//!
//! This crate only looks: [`detect`] names the family, [`summary`] reads `MetaData.plist`
//! (tempo, time signature, sample rate) and lists the audio files. It never decodes media,
//! never writes anything, and treats the bundle as untrusted input.
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::io::Read;
use std::path::{Path, PathBuf};

/// The most `MetaData.plist` accepted, in bytes.
const MAX_PLIST_BYTES: u64 = 4 * 1024 * 1024;
/// The bound on a legacy XML or binary archive, including its base64 wrapper.
const MAX_LEGACY_BYTES: u64 = 32 * 1024 * 1024;
/// The most entries (files and folders) a bundle may hold.
const MAX_ENTRIES: usize = 200_000;
/// The most bytes a zip may claim to unpack to (32 GiB).
const MAX_UNPACKED_BYTES: u64 = 32 * 1024 * 1024 * 1024;

/// Which family a project belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// GarageBand 10.x: the arrangement is a binary `ProjectData` (Logic's chunk format).
    GarageBand10,
    /// GarageBand 6 and earlier, and GarageBand for iOS: an XML `projectData` archive.
    Legacy,
}

/// A GarageBand project found on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bundle {
    /// A `.band` folder (the macOS form).
    Folder { root: PathBuf, family: Family },
    /// A `.band` zip (the iPad and iPhone export).
    Zip { path: PathBuf, family: Family },
}

impl Bundle {
    /// Which family the project belongs to.
    pub fn family(&self) -> Family {
        match self {
            Bundle::Folder { family, .. } | Bundle::Zip { family, .. } => *family,
        }
    }
}

/// What is inside a project: its name, its tempo and time signature, its media, and anything
/// the reader could not use.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// The project's name: the bundle's file name without `.band`.
    pub name: String,
    pub family: Family,
    /// Beats per minute, when `MetaData.plist` says it.
    pub tempo: Option<f64>,
    /// The time signature, when `MetaData.plist` says it.
    pub signature: Option<(u8, u8)>,
    /// The project's sample rate, when `MetaData.plist` says it.
    pub sample_rate: Option<u32>,
    /// Explicit major/minor key name, when the metadata supplies it.
    pub key_signature: Option<String>,
    /// The audio files, sorted by path.
    pub media: Vec<MediaFile>,
    /// Things worth telling the user (missing metadata, entries that were skipped).
    pub warnings: Vec<String>,
}

/// One audio file of the bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaFile {
    /// Path below the bundle root, with `/` separators.
    pub path: String,
    pub bytes: u64,
}

/// Finds out what `path` is: a `.band` folder or zip, and which family it belongs to.
pub fn detect(path: &Path) -> Result<Bundle, String> {
    if path.is_dir() {
        let family = folder_family(path)?;
        return Ok(Bundle::Folder {
            root: path.to_path_buf(),
            family,
        });
    }
    if !path.is_file() {
        return Err(format!("{}: no such file or folder", path.display()));
    }
    let family = zip_family(path)?;
    Ok(Bundle::Zip {
        path: path.to_path_buf(),
        family,
    })
}

/// Reads what a project says about itself (see [`Summary`]). Never decodes media.
pub fn summary(bundle: &Bundle) -> Result<Summary, String> {
    match bundle {
        Bundle::Folder { root, family } => folder_summary(root, *family),
        Bundle::Zip { path, family } => zip_summary(path, *family),
    }
}

// --- Folders (the macOS form) -------------------------------------------------------------

fn folder_family(root: &Path) -> Result<Family, String> {
    if alternatives(root).is_some() {
        return Ok(Family::GarageBand10);
    }
    if std::fs::symlink_metadata(root.join("projectData"))
        .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
    {
        return Ok(Family::Legacy);
    }
    Err(format!(
        "{}: not a GarageBand project (no ProjectData or projectData)",
        root.display()
    ))
}

/// The first `Alternatives/<n>/ProjectData` folder of a GarageBand 10 bundle.
fn alternatives(root: &Path) -> Option<PathBuf> {
    let root = root.canonicalize().ok()?;
    let alternatives = root.join("Alternatives").canonicalize().ok()?;
    if !alternatives.starts_with(&root) {
        return None;
    }
    let information = root.join("Resources/ProjectInformation.plist");
    let selected = information
        .canonicalize()
        .ok()
        .filter(|p| p.starts_with(&root))
        .and_then(|path| {
            let meta = std::fs::metadata(&path).ok()?;
            if !meta.is_file() || meta.len() > MAX_PLIST_BYTES {
                return None;
            }
            let value = plist::Value::from_file(path).ok()?;
            let n = entry(value.as_dictionary()?, "activeAlternative").and_then(number)?;
            (n.is_finite() && n.fract() == 0.0 && (0.0..=u32::MAX as f64).contains(&n))
                .then_some(n as u32)
        });
    let mut candidates = Vec::new();
    for entry in std::fs::read_dir(alternatives)
        .ok()?
        .take(MAX_ENTRIES)
        .flatten()
    {
        let Some(n) = entry
            .file_name()
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
        else {
            continue;
        };
        if entry.file_name().to_string_lossy() != format!("{n:03}")
            || !entry.file_type().is_ok_and(|t| t.is_dir())
        {
            continue;
        }
        let dir = entry.path();
        let data = dir.join("ProjectData");
        if data.is_file() && data.canonicalize().is_ok_and(|p| p.starts_with(&root)) {
            candidates.push((n, dir));
        }
    }
    if let Some(selected) = selected {
        candidates
            .into_iter()
            .find(|(n, _)| *n == selected)
            .map(|(_, d)| d)
    } else {
        candidates
            .into_iter()
            .min_by_key(|(n, _)| *n)
            .map(|(_, d)| d)
    }
}

/// A known compatible modern ProjectData envelope, even when its optional metadata plist is
/// missing. The common Logic reader validates the framing before mapping any track.
pub fn modern_project_data(root: &Path) -> Result<Option<Vec<u8>>, String> {
    let Some(dir) = alternatives(root) else {
        return Ok(None);
    };
    let base = root.canonicalize().map_err(|e| e.to_string())?;
    let file = dir
        .join("ProjectData")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !file.starts_with(&base) || !file.is_file() {
        return Err("ProjectData is outside the selected bundle".into());
    }
    const LIMIT: u64 = 64 << 20;
    let file = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("ProjectData exceeds size limit".into());
    }
    Ok(bytes
        .starts_with(&[0x23, 0x47, 0xc0, 0xab])
        .then_some(bytes))
}

fn folder_summary(root: &Path, family: Family) -> Result<Summary, String> {
    let mut warnings = Vec::new();
    let (tempo, signature, sample_rate, key_signature) = match family {
        Family::GarageBand10 => match metadata_of_folder(root) {
            Some(value) => metadata(&value),
            None => {
                warnings.push("no MetaData.plist: the tempo is unknown".to_string());
                (None, None, None, None)
            }
        },
        Family::Legacy => {
            warnings.push("the arrangement is an archive Pro Wave cannot read yet".to_string());
            let project_data = root.join("projectData");
            root.canonicalize()
                .ok()
                .and_then(|base| {
                    let file = project_data.canonicalize().ok()?;
                    if !file.starts_with(base) {
                        return None;
                    }
                    legacy_timing(std::fs::File::open(file).ok()?)
                })
                .unwrap_or_default()
        }
    };
    let media = media_of_folder(root, &mut warnings);
    Ok(Summary {
        name: bundle_name(root),
        family,
        tempo,
        signature,
        sample_rate,
        key_signature,
        media,
        warnings,
    })
}

/// `MetaData.plist` of a GarageBand 10 bundle: in its alternative, or at the root.
fn metadata_of_folder(root: &Path) -> Option<plist::Value> {
    let canonical_root = root.canonicalize().ok()?;
    let mut candidates = Vec::new();
    if let Some(dir) = alternatives(root) {
        candidates.push(dir.join("MetaData.plist"));
    }
    candidates.push(root.join("MetaData.plist"));
    for path in candidates {
        let Ok(path) = path.canonicalize() else {
            continue;
        };
        if !path.starts_with(&canonical_root) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if meta.len() > MAX_PLIST_BYTES {
            continue;
        }
        if let Ok(value) = plist::Value::from_file(&path) {
            return Some(value);
        }
    }
    None
}

/// A uniquely named actual Media directory (GarageBand exports also use lowercase media).
/// Enumerate actual directory names to avoid treating the same path under two casings on a
/// case-insensitive filesystem; links and two distinct media roots are never followed.
pub fn media_directory(root: &Path) -> Result<Option<PathBuf>, String> {
    let base = root.canonicalize().map_err(|e| e.to_string())?;
    let mut media = None;
    for (i, entry) in std::fs::read_dir(&base)
        .map_err(|e| e.to_string())?
        .enumerate()
    {
        if i >= MAX_ENTRIES {
            return Err("too many entries in GarageBand project root".into());
        }
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        if name != "Media" && name != "media" {
            continue;
        }
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if !kind.is_dir() || kind.is_symlink() {
            return Err("GarageBand Media is not an ordinary project directory".into());
        }
        let real = entry.path().canonicalize().map_err(|e| e.to_string())?;
        if !real.starts_with(&base) || media.is_some() {
            return Err("ambiguous or external GarageBand Media directory".into());
        }
        media = Some(real);
    }
    Ok(media)
}

/// The files below the project's Media directory, sorted by path.
fn media_of_folder(root: &Path, warnings: &mut Vec<String>) -> Vec<MediaFile> {
    let mut out = Vec::new();
    let Ok(root) = root.canonicalize() else {
        return out;
    };
    let media = match media_directory(&root) {
        Ok(Some(media)) => media,
        Ok(None) => return out,
        Err(e) => {
            warnings.push(e);
            return out;
        }
    };
    let mut stack = vec![media];
    let mut seen = 0usize;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                warnings.push(format!(
                    "more than {MAX_ENTRIES} entries: the rest is ignored"
                ));
                stack.clear();
                break;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_symlink() {
                warnings.push(format!("{}: a link, skipped", relative(&path, &root)));
                continue;
            }
            if kind.is_dir() {
                stack.push(path);
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            out.push(MediaFile {
                path: relative(&path, &root),
                bytes: meta.len(),
            });
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

// --- Zips (the iPad and iPhone export) ----------------------------------------------------

fn zip_family(path: &Path) -> Result<Family, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|_| format!("{}: not a GarageBand zip", path.display()))?;
    Ok(zip_layout(&mut zip)?.family)
}

/// A uniquely identified GarageBand bundle in a ZIP. Prefix ends in "/" or is empty for an
/// exported bundle whose contents are directly at the archive root.
#[derive(Clone, Debug)]
pub struct ZipLayout {
    pub prefix: String,
    pub family: Family,
    alternative: Option<u32>,
}

/// Identify exactly one bundle using only recognized root markers. A wrapper is accepted
/// only when it ends in a .band directory, even if a few export folders enclose it.
/// Never choose one of two projects by file order.
pub fn zip_layout<R: Read + std::io::Seek>(
    zip: &mut zip::ZipArchive<R>,
) -> Result<ZipLayout, String> {
    if zip.len() > MAX_ENTRIES {
        return Err("too many entries in GarageBand archive".into());
    }
    let mut roots =
        std::collections::BTreeMap::<String, (bool, std::collections::BTreeSet<u32>)>::new();
    for i in 0..zip.len() {
        let Ok(file) = zip.by_index(i) else { continue };
        if !file.is_file() || file.is_symlink() || file.encrypted() {
            continue;
        }
        let Ok(name) = file.name() else { continue };
        if !safe_name(&name) {
            continue;
        }
        let parts: Vec<_> = name.split('/').collect();
        if parts.contains(&"__MACOSX") {
            continue;
        }
        let (prefix, alternative) = match parts.as_slice() {
            [prefix @ .., "projectData"] => (prefix, None),
            [prefix @ .., "Alternatives", number, "ProjectData"] => {
                let Ok(n) = number.parse::<u32>() else {
                    continue;
                };
                if *number != format!("{n:03}") {
                    continue;
                }
                (prefix, Some(n))
            }
            _ => continue,
        };
        if prefix.len() > 8
            || (!prefix.is_empty()
                && !prefix
                    .last()
                    .is_some_and(|s| s.to_ascii_lowercase().ends_with(".band")))
        {
            continue;
        }
        let root = if prefix.is_empty() {
            String::new()
        } else {
            format!("{}/", prefix.join("/"))
        };
        let (legacy, alternatives) = roots.entry(root).or_default();
        if let Some(n) = alternative {
            alternatives.insert(n);
        } else {
            *legacy = true;
        }
        if roots.len() > 1 {
            return Err("multiple GarageBand projects in archive; select one project".into());
        }
    }
    if roots.is_empty() {
        return Err("not a GarageBand project (no ProjectData or projectData)".into());
    }
    let (prefix, (legacy, alternatives)) =
        roots.into_iter().next().ok_or("not a GarageBand project")?;
    let alternative = if alternatives.is_empty() {
        None
    } else {
        let key = format!("{prefix}Resources/ProjectInformation.plist");
        let selected = read_zip_plist(zip, &key)
            .and_then(|v| entry(v.as_dictionary()?, "activeAlternative").and_then(number))
            .filter(|n| n.is_finite() && n.fract() == 0.0 && (0.0..=u32::MAX as f64).contains(n))
            .map(|n| n as u32);
        selected
            .or_else(|| alternatives.first().copied())
            .filter(|n| alternatives.contains(n))
    };
    let family = if alternative.is_some() {
        Family::GarageBand10
    } else if legacy && alternatives.is_empty() {
        Family::Legacy
    } else {
        return Err("the selected GarageBand alternative is absent".into());
    };
    Ok(ZipLayout {
        prefix,
        family,
        alternative,
    })
}

fn zip_summary(path: &Path, family: Family) -> Result<Summary, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("{}: {e}", path.display()))?;
    let layout = zip_layout(&mut zip)?;
    if layout.family != family {
        return Err("GarageBand archive layout changed".into());
    }
    let mut warnings = Vec::new();
    let mut media = Vec::new();
    let mut total = 0u64;
    let mut seen = std::collections::HashSet::new();
    let mut media_case = None;
    for i in 0..zip.len() {
        let Ok(file) = zip.by_index(i) else {
            warnings.push(format!("entry {i}: unreadable, skipped"));
            continue;
        };
        if file.is_dir() {
            continue;
        }
        let Ok(name) = file.name() else {
            warnings.push(format!("entry {i}: no name, skipped"));
            continue;
        };
        if !safe_name(&name) || !file.is_file() || file.is_symlink() || file.encrypted() {
            warnings.push(format!("{name}: outside the project or unsafe, skipped"));
            continue;
        }
        total = total.saturating_add(file.size());
        if total > MAX_UNPACKED_BYTES {
            return Err(format!("{}: the zip unpacks to too much", path.display()));
        }
        let Some(rel) = name.strip_prefix(&layout.prefix) else {
            continue;
        };
        if !seen.insert(rel.to_owned()) {
            return Err(format!("duplicate GarageBand archive entry {rel}"));
        }
        if let Some(case) = ["Media/", "media/"]
            .into_iter()
            .find(|case| rel.starts_with(case))
        {
            if media_case.is_some_and(|old| old != case) {
                return Err("ambiguous GarageBand Media directories".into());
            }
            media_case = Some(case);
            media.push(MediaFile {
                path: rel.to_owned(),
                bytes: file.size(),
            });
        }
    }
    media.sort_by(|a, b| a.path.cmp(&b.path));
    let (tempo, signature, sample_rate, key_signature) = match family {
        Family::GarageBand10 => {
            let alternative = layout
                .alternative
                .ok_or("no selected GarageBand alternative")?;
            let key = format!(
                "{}Alternatives/{alternative:03}/MetaData.plist",
                layout.prefix
            );
            let root_key = format!("{}MetaData.plist", layout.prefix);
            match read_zip_plist(&mut zip, &key).or_else(|| read_zip_plist(&mut zip, &root_key)) {
                Some(value) => metadata(&value),
                None => {
                    warnings.push("no MetaData.plist: the tempo is unknown".into());
                    (None, None, None, None)
                }
            }
        }
        Family::Legacy => {
            warnings.push(
                "the arrangement is an archive; only recognized records can be recovered".into(),
            );
            let key = format!("{}projectData", layout.prefix);
            zip.by_name(&key)
                .ok()
                .filter(|e| e.is_file() && !e.is_symlink() && !e.encrypted())
                .and_then(legacy_timing)
                .unwrap_or_default()
        }
    };
    let name = if layout.prefix.is_empty() {
        bundle_name(path)
    } else {
        bundle_name(Path::new(layout.prefix.trim_end_matches('/')))
    };
    Ok(Summary {
        name,
        family,
        tempo,
        signature,
        sample_rate,
        key_signature,
        media,
        warnings,
    })
}

fn read_zip_plist<R: Read + std::io::Seek>(
    zip: &mut zip::ZipArchive<R>,
    name: &str,
) -> Option<plist::Value> {
    let file = zip.by_name(name).ok()?;
    if !file.is_file() || file.is_symlink() || file.encrypted() || file.size() > MAX_PLIST_BYTES {
        return None;
    }
    let declared = file.size();
    let mut bytes = Vec::new();
    file.take(MAX_PLIST_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 != declared {
        return None;
    }
    plist::Value::from_reader(std::io::Cursor::new(bytes)).ok()
}

/// Raw portable ZIP paths, not filesystem-specific normalisation. Reject device/drive
/// separators, traversal, dot segments, empty names and embedded NULs.
pub fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['\\', ':', '\0'])
        && name
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

// --- Shared -------------------------------------------------------------------------------

/// The project name: the bundle's file name without its `.band` (and `.zip`) extensions.
fn bundle_name(path: &Path) -> String {
    let mut name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    for suffix in [".zip", ".band"] {
        if name.to_ascii_lowercase().ends_with(suffix) {
            name.truncate(name.len() - suffix.len());
        }
    }
    if name.is_empty() {
        "GarageBand Project".to_string()
    } else {
        name
    }
}

/// `path` below `root`, with `/` separators.
fn relative(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .iter()
        .map(|part| part.to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Tempo, time signature and sample rate from `MetaData.plist`, as far as it says them.
fn metadata(value: &plist::Value) -> Timing {
    let mut dicts: Vec<&plist::Dictionary> = Vec::new();
    if let Some(root) = value.as_dictionary() {
        dicts.push(root);
        for key in ["Song", "song", "Project", "project"] {
            if let Some(inner) = root.get(key).and_then(plist::Value::as_dictionary) {
                dicts.push(inner);
            }
        }
    }
    let mut tempo = None;
    let mut signature = None;
    let mut sample_rate = None;
    let mut key_signature = None;
    for dict in dicts {
        if tempo.is_none() {
            tempo = entry(dict, "BeatsPerMinute")
                .or_else(|| entry(dict, "tempo"))
                .and_then(number)
                .filter(|bpm| (20.0..=400.0).contains(bpm));
        }
        if signature.is_none() {
            signature = entry(dict, "timeSignature")
                .and_then(time_signature)
                .or_else(|| {
                    let n = entry(dict, "SongSignatureNumerator").and_then(number)?;
                    let d = entry(dict, "SongSignatureDenominator").and_then(number)?;
                    valid_signature(n, d)
                });
        }
        if key_signature.is_none() {
            key_signature = key_from_fields(|k| entry(dict, k));
        }
        if sample_rate.is_none() {
            sample_rate = entry(dict, "sampleRate")
                .and_then(number)
                .filter(|rate| (8_000.0..=384_000.0).contains(rate))
                .map(|rate| rate as u32);
        }
    }
    (tempo, signature, sample_rate, key_signature)
}

fn key_from_fields<'a>(field: impl Fn(&str) -> Option<&'a plist::Value>) -> Option<String> {
    if let Some(key) = field("keySignature").and_then(plist::Value::as_string) {
        return Some(key.trim().to_owned());
    }
    let key = field("SongKey")?.as_string()?.trim();
    let mode = field("SongGenderKey")?.as_string()?.trim();
    (!key.is_empty() && !mode.is_empty()).then(|| format!("{key} {mode}"))
}

/// A key of `dict`, ignoring case (`MetaData.plist` has used both spellings).
fn entry<'a>(dict: &'a plist::Dictionary, key: &str) -> Option<&'a plist::Value> {
    if let Some(value) = dict.get(key) {
        return Some(value);
    }
    dict.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v)
}

/// A number as a real (plists store integers and reals differently).
fn number(value: &plist::Value) -> Option<f64> {
    match value {
        plist::Value::Real(f) => f.is_finite().then_some(*f),
        plist::Value::Integer(i) => i
            .as_signed()
            .map(|n| n as f64)
            .or_else(|| i.as_unsigned().map(|n| n as f64)),
        plist::Value::String(s) => s.trim().parse::<f64>().ok().filter(|n| n.is_finite()),
        _ => None,
    }
}

/// A time signature as `"6/8"` or the array `[6, 8]`.
fn time_signature(value: &plist::Value) -> Option<(u8, u8)> {
    let pair = match value {
        plist::Value::String(text) => {
            let (num, den) = text.split_once('/')?;
            (
                num.trim().parse::<u8>().ok()?,
                den.trim().parse::<u8>().ok()?,
            )
        }
        plist::Value::Array(items) => {
            let num = items.first().and_then(number)?;
            let den = items.get(1).and_then(number)?;
            return valid_signature(num, den);
        }
        _ => return None,
    };
    let (num, den) = pair;
    ((1..=64).contains(&num) && (1..=64).contains(&den) && den.is_power_of_two()).then_some(pair)
}

/// Older iOS GarageBand projects can wrap binary ProjectData in an NS.data field.
/// This location is documented by the Apache-2.0 GBExtractor implementation
/// (https://github.com/bhostetler18/GBExtractorPublic). Only accept a known
/// ProjectData signature; neither unknown bytes nor archived notes are guessed.
pub fn legacy_project_data(root: &Path) -> Result<Option<Vec<u8>>, String> {
    let base = root.canonicalize().map_err(|e| e.to_string())?;
    let path = root
        .join("projectData")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !path.starts_with(&base) {
        return Err("projectData points outside the GarageBand project".into());
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_LEGACY_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_LEGACY_BYTES {
        return Err("GarageBand archive is too large".into());
    }
    if bytes.starts_with(&[0x23, 0x47, 0xc0, 0xab]) {
        return Ok(Some(bytes));
    }
    let Ok(value) = plist::Value::from_reader(std::io::Cursor::new(bytes)) else {
        return Ok(None);
    };
    find_project_data(&value)
}

fn find_project_data(value: &plist::Value) -> Result<Option<Vec<u8>>, String> {
    let mut candidate = None;
    let mut visited = 0;
    let mut wrapper_budget = MAX_LEGACY_BYTES * 2;
    project_data_scan(value, 0, &mut candidate, &mut visited, &mut wrapper_budget)?;
    Ok(candidate)
}

/// The selected legacy plist may hold another binary plist in its base64 Data field, and an
/// NS.data value may be an NSKeyedArchiver object reference. Follow only bounded known wrapper
/// data; unknown proprietary records are never interpreted as an arrangement.
fn project_data_scan(
    value: &plist::Value,
    wrappers: usize,
    candidate: &mut Option<Vec<u8>>,
    visited: &mut usize,
    wrapper_budget: &mut u64,
) -> Result<(), String> {
    if wrappers > 8 {
        return Err("GarageBand wrapper nesting exceeds limit".into());
    }
    let objects = value
        .as_dictionary()
        .filter(|d| d.get("$archiver").and_then(plist::Value::as_string) == Some("NSKeyedArchiver"))
        .and_then(|d| d.get("$objects"))
        .and_then(plist::Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    if objects.len() > MAX_ENTRIES {
        return Err("GarageBand archive is too complex".into());
    }
    let mut stack = vec![(value, 0usize, true)];
    // The top-level object can be a Foundation dictionary, whose logical keys are not
    // literal plist dictionary fields. Resolve only the explicitly named ProjectData/archive
    // payload on the reachable project/song dictionary, never arbitrary object references.
    if let Some(root) = archive_root(value, objects) {
        let project = keyed_field(root, "Project", objects).and_then(plist::Value::as_dictionary);
        let song = keyed_field(root, "Song", objects).and_then(plist::Value::as_dictionary);
        for dictionary in [Some(root), project, song].into_iter().flatten() {
            for key in ["projectData", "archive", "NS.data"] {
                if let Some(payload) = keyed_field(dictionary, key, objects) {
                    stack.push((payload, 0, true));
                }
            }
        }
    }
    while let Some((value, depth, payload)) = stack.pop() {
        *visited += 1;
        if *visited > MAX_ENTRIES || depth > 64 {
            return Err("GarageBand archive is too complex".into());
        }
        if let Some(data) = value.as_data().filter(|_| payload) {
            if data.starts_with(&[0x23, 0x47, 0xc0, 0xab]) {
                if candidate.as_ref().is_some_and(|old| old.as_slice() != data) {
                    return Err("multiple different embedded ProjectData payloads".into());
                }
                if candidate.is_none() {
                    *candidate = Some(data.to_vec());
                }
            } else if data.starts_with(b"bplist00") {
                if data.len() as u64 > *wrapper_budget {
                    return Err("GarageBand wrapper exceeds size limit".into());
                }
                *wrapper_budget -= data.len() as u64;
                if let Ok(embedded) = plist::Value::from_reader(std::io::Cursor::new(data)) {
                    project_data_scan(&embedded, wrappers + 1, candidate, visited, wrapper_budget)?;
                }
            }
        }
        match value {
            plist::Value::Dictionary(d) => {
                if stack.len().saturating_add(d.len()) > MAX_ENTRIES {
                    return Err("GarageBand archive is too complex".into());
                }
                for (key, value) in d {
                    let named = key.eq_ignore_ascii_case("NS.data")
                        || depth == 0
                            && (key.eq_ignore_ascii_case("archive")
                                || key.eq_ignore_ascii_case("projectData"));
                    if named && uid_index(value).is_some() {
                        if let Some(resolved) = deref(value, objects) {
                            stack.push((resolved, depth + 1, true));
                        }
                    } else {
                        stack.push((
                            value,
                            depth + 1,
                            named
                                || depth == 0
                                    && value
                                        .as_data()
                                        .is_some_and(|bytes| bytes.starts_with(b"bplist00")),
                        ));
                    }
                }
            }
            plist::Value::Array(a) => {
                if stack.len().saturating_add(a.len()) > MAX_ENTRIES {
                    return Err("GarageBand archive is too complex".into());
                }
                stack.extend(a.iter().map(|value| (value, depth + 1, false)));
            }
            _ => {}
        }
    }
    Ok(())
}

type Timing = (Option<f64>, Option<(u8, u8)>, Option<u32>, Option<String>);

fn valid_signature(n: f64, d: f64) -> Option<(u8, u8)> {
    if n.fract() != 0.0
        || d.fract() != 0.0
        || !(1.0..=64.0).contains(&n)
        || !(1.0..=64.0).contains(&d)
    {
        return None;
    }
    let (n, d) = (n as u8, d as u8);
    d.is_power_of_two().then_some((n, d))
}

/// The legacy plist can embed an NSKeyedArchiver graph as a base64 Data value.
/// Only read explicitly named project timing fields; unknown track/region layouts
/// are not guessed. References are bounded and cycles cannot cause recursion.
fn legacy_timing(reader: impl Read) -> Option<Timing> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_LEGACY_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_LEGACY_BYTES {
        return None;
    }
    let value = plist::Value::from_reader(std::io::Cursor::new(bytes)).ok()?;
    let mut timing = metadata(&value);
    let embedded = value.as_data().or_else(|| {
        value
            .as_dictionary()?
            .values()
            .filter_map(plist::Value::as_data)
            .find(|data| data.starts_with(b"bplist00"))
    });
    let decoded = embedded.and_then(|data| {
        if data.len() as u64 > MAX_LEGACY_BYTES || !data.starts_with(b"bplist00") {
            return None;
        }
        plist::Value::from_reader(std::io::Cursor::new(data)).ok()
    });
    let archive = decoded.as_ref().unwrap_or(&value);
    let other = keyed_timing(archive).unwrap_or_else(|| metadata(archive));
    timing.0 = timing.0.or(other.0);
    timing.1 = timing.1.or(other.1);
    timing.2 = timing.2.or(other.2);
    timing.3 = timing.3.or(other.3);
    Some(timing)
}

/// Binary keyed archives have a dedicated UID type. When converted to an XML property list
/// the same reference is a one-key dictionary with an integer CF$UID value.
fn uid_index(value: &plist::Value) -> Option<usize> {
    if let Some(uid) = value.as_uid() {
        return usize::try_from(uid.get()).ok();
    }
    let dict = value.as_dictionary()?;
    if dict.len() != 1 {
        return None;
    }
    let plist::Value::Integer(index) = dict.get("CF$UID")? else {
        return None;
    };
    usize::try_from(index.as_unsigned()?).ok()
}

fn deref<'a>(mut value: &'a plist::Value, objects: &'a [plist::Value]) -> Option<&'a plist::Value> {
    for _ in 0..32 {
        let Some(index) = uid_index(value) else {
            return Some(value);
        };
        value = objects.get(index)?;
    }
    None
}

fn archive_root<'a>(
    value: &'a plist::Value,
    objects: &'a [plist::Value],
) -> Option<&'a plist::Dictionary> {
    let archive = value.as_dictionary()?;
    if archive.get("$archiver")?.as_string()? != "NSKeyedArchiver" {
        return None;
    }
    let top = archive.get("$top")?.as_dictionary()?;
    let root = top
        .get("root")
        .or_else(|| (top.len() == 1).then(|| top.values().next()).flatten())?;
    deref(root, objects)?.as_dictionary()
}

/// Foundation dictionaries can store key/value pairs through NS.keys and NS.objects.
fn keyed_field<'a>(
    dict: &'a plist::Dictionary,
    key: &str,
    objects: &'a [plist::Value],
) -> Option<&'a plist::Value> {
    if let Some(value) = entry(dict, key) {
        return deref(value, objects);
    }
    let keys = deref(dict.get("NS.keys")?, objects)?.as_array()?;
    let values = deref(dict.get("NS.objects")?, objects)?.as_array()?;
    for (name, value) in keys.iter().zip(values).take(MAX_ENTRIES) {
        if deref(name, objects)
            .and_then(plist::Value::as_string)
            .is_some_and(|s| s.eq_ignore_ascii_case(key))
        {
            return deref(value, objects);
        }
    }
    None
}

fn keyed_timing(value: &plist::Value) -> Option<Timing> {
    let archive = value.as_dictionary()?;
    if archive.get("$archiver")?.as_string()? != "NSKeyedArchiver" {
        return None;
    }
    let objects = archive.get("$objects")?.as_array()?;
    if objects.len() > MAX_ENTRIES {
        return None;
    }
    let root = archive_root(value, objects)?;
    let mut timing: Timing = (None, None, None, None);
    let song = keyed_field(root, "Song", objects).and_then(plist::Value::as_dictionary);
    let project = keyed_field(root, "Project", objects).and_then(plist::Value::as_dictionary);
    for dictionary in [song, project, Some(root)].into_iter().flatten() {
        let field = |key: &str| keyed_field(dictionary, key, objects);
        if timing.0.is_none() {
            timing.0 = field("BeatsPerMinute")
                .or_else(|| field("tempo"))
                .and_then(number)
                .filter(|bpm| (20.0..=400.0).contains(bpm));
        }
        if timing.1.is_none() {
            timing.1 = field("timeSignature").and_then(time_signature).or_else(|| {
                valid_signature(
                    number(field("SongSignatureNumerator")?)?,
                    number(field("SongSignatureDenominator")?)?,
                )
            });
        }
        if timing.3.is_none() {
            timing.3 = key_from_fields(field);
        }
        if timing.2.is_none() {
            timing.2 = field("sampleRate")
                .and_then(number)
                .filter(|rate| (8_000.0..=384_000.0).contains(rate))
                .map(|rate| rate as u32);
        }
    }
    Some(timing)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::Write;

    /// An XML `MetaData.plist` with the three values the summary reads.
    fn write_metadata(path: &Path, tempo: &str, signature: &str, sample_rate: &str) {
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>tempo</key>{tempo}
<key>timeSignature</key>{signature}
<key>sampleRate</key>{sample_rate}
</dict></plist>"#
        );
        std::fs::write(path, xml).unwrap();
    }

    /// A GarageBand 10 folder named `My Song.band` with one audio file.
    fn garageband_10(dir: &Path) -> PathBuf {
        let band = dir.join("My Song.band");
        let alternative = band.join("Alternatives").join("000");
        std::fs::create_dir_all(&alternative).unwrap();
        std::fs::write(alternative.join("ProjectData"), [0x23, 0x47, 0xC0, 0xAB]).unwrap();
        write_metadata(
            &alternative.join("MetaData.plist"),
            "<real>120.0</real>",
            "<string>6/8</string>",
            "<integer>44100</integer>",
        );
        let media = band.join("Media").join("Audio Files");
        std::fs::create_dir_all(&media).unwrap();
        std::fs::write(media.join("Take 1.wav"), [0u8; 10]).unwrap();
        band
    }

    /// Writes a zip with `entries` (name, bytes).
    fn zip_at(path: &Path, entries: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        for (name, bytes) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    const LEGACY_PROJECT: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>archive</key><data>AAECAwQ=</data></dict></plist>"#;

    #[test]
    fn legacy_outer_binary_plist_unwraps_indirect_ns_data_without_guessing() {
        use plist::{Dictionary, Uid, Value};
        let mut object = Dictionary::new();
        object.insert("NS.data".into(), Value::Uid(Uid::new(2)));
        let mut top = Dictionary::new();
        top.insert("root".into(), Value::Uid(Uid::new(1)));
        let mut payload = vec![0x23, 0x47, 0xc0, 0xab];
        payload.extend([0u8; 20]);
        let mut archive = Dictionary::new();
        archive.insert("$archiver".into(), Value::String("NSKeyedArchiver".into()));
        archive.insert("$top".into(), Value::Dictionary(top));
        archive.insert(
            "$objects".into(),
            Value::Array(vec![
                Value::String("$null".into()),
                Value::Dictionary(object),
                Value::Data(payload.clone()),
            ]),
        );
        let mut binary = Vec::new();
        Value::Dictionary(archive)
            .to_writer_binary(&mut binary)
            .unwrap();
        let mut outer = Dictionary::new();
        outer.insert("archive".into(), Value::Data(binary));
        outer.insert("SongKey".into(), Value::String("D".into()));
        outer.insert("SongGenderKey".into(), Value::String("minor".into()));
        outer.insert("tempo".into(), Value::String("98".into()));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("projectData");
        Value::Dictionary(outer).to_file_xml(&path).unwrap();
        assert_eq!(legacy_project_data(dir.path()).unwrap(), Some(payload));
        let summary = summary(&detect(dir.path()).unwrap()).unwrap();
        assert_eq!(summary.key_signature.as_deref(), Some("D minor"));
        assert_eq!(summary.tempo, Some(98.0));
    }

    #[test]
    fn xml_uid_dictionary_wrappers_resolve_only_bounded_references() {
        use plist::{Dictionary, Value};
        let uid = |n: u64| {
            let mut d = Dictionary::new();
            d.insert("CF$UID".into(), Value::Integer(n.into()));
            Value::Dictionary(d)
        };
        let mut object = Dictionary::new();
        object.insert("NS.keys".into(), Value::Array(vec![uid(2), uid(3)]));
        object.insert("NS.objects".into(), Value::Array(vec![uid(4), uid(5)]));
        let mut top = Dictionary::new();
        top.insert("root".into(), uid(1));
        let data = vec![0x23, 0x47, 0xc0, 0xab, 0, 0, 0, 0];
        let mut archive = Dictionary::new();
        archive.insert("$archiver".into(), Value::String("NSKeyedArchiver".into()));
        archive.insert("$top".into(), Value::Dictionary(top));
        archive.insert(
            "$objects".into(),
            Value::Array(vec![
                Value::String("$null".into()),
                Value::Dictionary(object),
                Value::String("ProjectData".into()),
                Value::String("tempo".into()),
                Value::Data(data.clone()),
                Value::Real(94.0),
            ]),
        );
        let value = Value::Dictionary(archive);
        assert_eq!(find_project_data(&value).unwrap(), Some(data));
        assert_eq!(keyed_timing(&value).unwrap().0, Some(94.0));
        assert!(deref(&uid(99), &[Value::String("x".into())]).is_none());
        assert!(deref(&uid(0), &[uid(0)]).is_none());
    }

    #[test]
    fn keyed_legacy_archive_recovers_explicit_timing_and_handles_cycles() {
        use plist::{Dictionary, Uid, Value};
        let uid = |n| Value::Uid(Uid::new(n));
        let dict = |pairs: Vec<(&str, Value)>| -> Value {
            let mut d = Dictionary::new();
            for (key, value) in pairs {
                d.insert(key.into(), value);
            }
            Value::Dictionary(d)
        };
        let archive = dict(vec![
            ("$archiver", Value::String("NSKeyedArchiver".into())),
            ("$top", dict(vec![("root", uid(1))])),
            (
                "$objects",
                Value::Array(vec![
                    Value::String("$null".into()),
                    dict(vec![("Song", uid(2)), ("Project", uid(7))]),
                    dict(vec![
                        ("tempo", uid(3)),
                        ("SongSignatureNumerator", uid(4)),
                        ("SongSignatureDenominator", uid(5)),
                        ("sampleRate", uid(6)),
                    ]),
                    Value::Real(98.0),
                    Value::Integer(3.into()),
                    Value::Integer(4.into()),
                    Value::Integer(48000.into()),
                    uid(7),
                ]),
            ),
        ]);
        let mut binary = Vec::new();
        archive.to_writer_binary(&mut binary).unwrap();
        let wrapper = dict(vec![("archive", Value::Data(binary))]);
        let mut xml = Vec::new();
        wrapper.to_writer_xml(&mut xml).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("iPad.band");
        zip_at(&path, &[("projectData", &xml), ("Media/Take.aif", &[0])]);
        let result = summary(&detect(&path).unwrap()).unwrap();
        assert_eq!(result.tempo, Some(98.0));
        assert_eq!(result.signature, Some((3, 4)));
        assert_eq!(result.sample_rate, Some(48_000));
        assert!(result.warnings.iter().any(|w| w.contains("archive")));
    }

    #[test]
    fn ambiguous_embedded_project_data_is_refused() {
        let mut first = plist::Dictionary::new();
        first.insert(
            "NS.data".into(),
            plist::Value::Data(vec![0x23, 0x47, 0xc0, 0xab, 1]),
        );
        let mut second = plist::Dictionary::new();
        second.insert(
            "NS.data".into(),
            plist::Value::Data(vec![0x23, 0x47, 0xc0, 0xab, 2]),
        );
        let array = plist::Value::Array(vec![
            plist::Value::Dictionary(first),
            plist::Value::Dictionary(second),
        ]);
        assert!(find_project_data(&array).is_err());
    }

    #[test]
    fn unrelated_archive_data_is_not_treated_as_project_data() {
        let mut fields = plist::Dictionary::new();
        fields.insert(
            "NS.data".into(),
            plist::Value::Data(b"not a known payload".to_vec()),
        );
        assert!(find_project_data(&plist::Value::Dictionary(fields))
            .unwrap()
            .is_none());
    }

    #[test]
    fn a_garageband_10_folder_gives_its_name_tempo_and_media() {
        let dir = tempfile::tempdir().unwrap();
        let band = garageband_10(dir.path());
        let bundle = detect(&band).unwrap();
        assert_eq!(bundle.family(), Family::GarageBand10);
        let s = summary(&bundle).unwrap();
        assert_eq!(s.name, "My Song");
        assert_eq!(s.tempo, Some(120.0));
        assert_eq!(s.signature, Some((6, 8)));
        assert_eq!(s.sample_rate, Some(44_100));
        assert_eq!(
            s.media,
            [MediaFile {
                path: "Media/Audio Files/Take 1.wav".to_string(),
                bytes: 10,
            }]
        );
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    }

    #[test]
    fn a_garageband_10_zip_reads_its_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("A Song.band");
        zip_at(
            &path,
            &[
                ("Alternatives/000/ProjectData", &[0x23, 0x47, 0xC0, 0xAB]),
                ("Alternatives/000/MetaData.plist", br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>Tempo</key><integer>96</integer>
<key>TimeSignature</key><array><integer>3</integer><integer>4</integer></array></dict></plist>"#),
                ("Media/Audio Files/a.caf", &[0u8; 3]),
            ],
        );
        let bundle = detect(&path).unwrap();
        assert_eq!(bundle.family(), Family::GarageBand10);
        let s = summary(&bundle).unwrap();
        assert_eq!(s.name, "A Song");
        assert_eq!(s.tempo, Some(96.0));
        assert_eq!(s.signature, Some((3, 4)));
        assert_eq!(s.sample_rate, None);
        assert_eq!(s.media.len(), 1);
        assert_eq!(s.media[0].path, "Media/Audio Files/a.caf");
    }

    #[test]
    fn nested_zip_summary_uses_active_alternative_and_only_its_bundle_media() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Export.zip");
        let meta = br#"<plist version="1.0"><dict><key>activeAlternative</key><integer>3</integer></dict></plist>"#;
        zip_at(&path, &[
            ("Export/Folder/Mix.BAND/Alternatives/000/ProjectData", &[0x23,0x47,0xc0,0xab]),
            ("Export/Folder/Mix.BAND/Alternatives/000/MetaData.plist", br#"<plist version="1.0"><dict><key>tempo</key><integer>77</integer></dict></plist>"#),
            ("Export/Folder/Mix.BAND/Alternatives/003/ProjectData", &[0x23,0x47,0xc0,0xab]),
            ("Export/Folder/Mix.BAND/Alternatives/003/MetaData.plist", br#"<plist version="1.0"><dict><key>tempo</key><integer>99</integer></dict></plist>"#),
            ("Export/Folder/Mix.BAND/Resources/ProjectInformation.plist", meta),
            ("Export/Folder/Mix.BAND/media/Take.wav", &[0u8; 3]),
            ("Export/Unrelated.wav", &[0u8; 5]),
            ("__MACOSX/Export/Folder/Mix.BAND/._projectData", &[0u8; 2]),
        ]);
        let info = summary(&detect(&path).unwrap()).unwrap();
        assert_eq!(info.family, Family::GarageBand10);
        assert_eq!(info.name, "Mix");
        assert_eq!(info.tempo, Some(99.0));
        assert_eq!(info.media.len(), 1);
        assert_eq!(info.media[0].path, "media/Take.wav");
    }

    #[test]
    fn an_ios_zip_is_a_legacy_project_and_its_media_is_listed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("iOS Song.band.zip");
        zip_at(
            &path,
            &[
                ("projectData", LEGACY_PROJECT),
                ("Media/Take.aif", &[0u8; 5]),
            ],
        );
        let bundle = detect(&path).unwrap();
        assert_eq!(bundle.family(), Family::Legacy);
        let s = summary(&bundle).unwrap();
        assert_eq!(s.name, "iOS Song");
        assert_eq!(s.tempo, None);
        assert_eq!(s.media.len(), 1);
        assert_eq!(s.media[0].path, "Media/Take.aif");
        assert!(
            s.warnings.iter().any(|w| w.contains("archive")),
            "{:?}",
            s.warnings
        );
    }

    #[test]
    fn a_legacy_folder_is_detected() {
        let dir = tempfile::tempdir().unwrap();
        let band = dir.path().join("Old.band");
        std::fs::create_dir_all(band.join("Media")).unwrap();
        std::fs::write(band.join("projectData"), LEGACY_PROJECT).unwrap();
        std::fs::write(band.join("Media").join("a.aif"), [0u8; 2]).unwrap();
        let bundle = detect(&band).unwrap();
        assert_eq!(bundle.family(), Family::Legacy);
        let s = summary(&bundle).unwrap();
        assert_eq!(s.name, "Old");
        assert_eq!(s.media.len(), 1);
    }

    #[test]
    fn zip_entries_outside_the_project_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Evil.band");
        zip_at(
            &path,
            &[
                ("projectData", LEGACY_PROJECT),
                ("Media/ok.wav", &[0u8; 1]),
                ("../evil.wav", &[0u8; 1]),
                ("/absolute.wav", &[0u8; 1]),
            ],
        );
        let s = summary(&detect(&path).unwrap()).unwrap();
        let names: Vec<&str> = s.media.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(names, ["Media/ok.wav"]);
        assert!(
            s.warnings.iter().filter(|w| w.contains("outside")).count() >= 2,
            "{:?}",
            s.warnings
        );
    }

    #[test]
    fn a_folder_without_project_data_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let error = detect(dir.path()).unwrap_err();
        assert!(error.contains("not a GarageBand project"), "{error}");
    }

    #[test]
    fn a_file_that_is_not_a_zip_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.txt");
        std::fs::write(&path, b"hello").unwrap();
        assert!(detect(&path).is_err());
    }

    #[test]
    fn missing_or_odd_metadata_is_reported_not_guessed() {
        let dir = tempfile::tempdir().unwrap();
        let band = dir.path().join("No Metadata.band");
        let alternative = band.join("Alternatives").join("000");
        std::fs::create_dir_all(&alternative).unwrap();
        std::fs::write(alternative.join("ProjectData"), [0u8; 4]).unwrap();
        let s = summary(&detect(&band).unwrap()).unwrap();
        assert_eq!((s.tempo, s.signature, s.sample_rate), (None, None, None));
        assert!(
            s.warnings.iter().any(|w| w.contains("MetaData")),
            "{:?}",
            s.warnings
        );

        // Wild values are refused rather than shown.
        write_metadata(
            &alternative.join("MetaData.plist"),
            "<real>1e9</real>",
            "<string>7/5</string>",
            "<integer>1</integer>",
        );
        let s = summary(&detect(&band).unwrap()).unwrap();
        assert_eq!((s.tempo, s.signature, s.sample_rate), (None, None, None));
    }
}

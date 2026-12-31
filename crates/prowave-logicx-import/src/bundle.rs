//! Tools for a `.logicx` bundle as a whole: checking it, copying it exactly, and making a copy
//! with another tempo or time signature.
//!
//! None of them changes the project it is given. A copy goes to a path that is not there yet,
//! and an edit is made in that copy, never in the original.
//!
//! - [`verify`] reads everything the reader understands and reports what it found and what is
//!   wrong with the bundle (a plist that does not parse, a link that leads out of it).
//! - [`copy`] copies every file and reads each copy back against its original, byte for byte.
//!   Links are not followed: a link in a bundle you did not make could point at any file of
//!   yours, and that file would be copied into the copy.
//! - [`set_metadata`] makes such a copy and then changes the tempo and the time signature in the
//!   active alternative's `MetaData.plist`, leaving every other key and every other file as it
//!   was. `ProjectData` is not touched, and it may hold a tempo and a meter map of its own that
//!   this does not change: that Logic opens and plays the edited copy as the new tempo has not
//!   been tested, as there is no Logic here.
//!
//! The keys are the ones Logic writes (`BeatsPerMinute`, `SongSignatureNumerator`,
//! `SongSignatureDenominator`); a plist that also has the older names the reader accepts
//! (`tempo`, `timeSignature`) has those changed to match.

use crate::{
    locate_bundle, read, read_embedded, read_full, read_plist, Error, FullProject, Project,
    MAX_PLIST_BYTES,
};
use plist::{Dictionary, Value};
use std::fmt;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The most files a bundle may have for these tools. A project of tens of thousands of audio
/// files is a mistake or an attack, not a project.
pub const MAX_FILES: usize = 200_000;

/// The slowest and the fastest tempo a copy may be given (Logic's own range is 5 to 990).
pub const TEMPO_RANGE: (f64, f64) = (5.0, 990.0);

/// Why a bundle tool did not do its work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BundleError {
    /// The bundle cannot be read as one.
    Read(Error),
    /// What the tool was asked for is not possible: a value out of range, nothing to change.
    Invalid(String),
    /// The path for the copy is there already (nothing is replaced).
    Exists(String),
    /// The file system returned an error.
    Io(String),
    /// A copy did not read back the same as its original (the copy is removed).
    Mismatch(String),
}

impl fmt::Display for BundleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(e) => write!(f, "{e}"),
            Self::Invalid(m) => f.write_str(m),
            Self::Exists(p) => write!(f, "{p} is already there (it is not replaced)"),
            Self::Io(e) => f.write_str(e),
            Self::Mismatch(p) => write!(f, "{p} was not copied exactly"),
        }
    }
}

impl std::error::Error for BundleError {}

impl From<Error> for BundleError {
    fn from(e: Error) -> Self {
        Self::Read(e)
    }
}

fn io(path: &Path, e: &std::io::Error) -> BundleError {
    BundleError::Io(format!("{}: {e}", path.display()))
}

/// What [`verify`] found.
#[derive(Clone, Debug, PartialEq)]
pub struct VerifyReport {
    /// The project's metadata, as [`read`] gives it.
    pub info: Project,
    /// The files of the bundle (links are not counted) and their size together.
    pub files: usize,
    pub bytes: u64,
    /// Plists found and the ones that parsed.
    pub plists: usize,
    pub plists_read: usize,
    /// The tracks `MetaData.plist` says the project has, when it says (not the same count as
    /// the strips).
    pub declared_tracks: Option<u32>,
    /// What the reader decoded of `ProjectData`: the channel strips (a project keeps many that
    /// are not in use), and how many of them are active.
    pub strips: usize,
    pub active_strips: usize,
    pub plugins: usize,
    pub midi_regions: usize,
    pub midi_notes: usize,
    pub audio_regions: usize,
    /// What `ProjectData` holds in plain sight: binary plists (and how many are `NSKeyedArchiver`
    /// graphs), JSON documents, and the files it refers to (each once).
    pub embedded_plists: usize,
    pub keyed_archives: usize,
    pub json_documents: usize,
    pub referenced_files: Vec<String>,
    /// The tempo of the song record in `ProjectData`, beside the metadata's in `info`. They are
    /// not checked against each other: the field is unconfirmed (see [`FullProject::song_tempo`]).
    pub song_tempo: Option<f64>,
    /// The audio files `MetaData.plist` lists, and how many of them are in the bundle (under
    /// its `Media` folder).
    pub audio_files: usize,
    pub audio_files_present: usize,
    /// Everything wrong with the bundle, each in a sentence. Empty: nothing is.
    pub problems: Vec<String>,
}

impl VerifyReport {
    /// Nothing is wrong with the bundle.
    pub fn ok(&self) -> bool {
        self.problems.is_empty()
    }
}

/// The files of a bundle, not following links; the links and the paths past [`MAX_FILES`] come
/// back separately.
struct Walk {
    dirs: Vec<PathBuf>,
    files: Vec<PathBuf>,
    links: Vec<PathBuf>,
    too_many: bool,
}

fn walk(root: &Path) -> Result<Walk, BundleError> {
    let mut out = Walk {
        dirs: Vec::new(),
        files: Vec::new(),
        links: Vec::new(),
        too_many: false,
    };
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        out.dirs.push(dir.clone());
        let entries = fs::read_dir(&dir).map_err(|e| io(&dir, &e))?;
        for entry in entries {
            let entry = entry.map_err(|e| io(&dir, &e))?;
            let kind = entry.file_type().map_err(|e| io(&entry.path(), &e))?;
            if kind.is_symlink() {
                out.links.push(entry.path());
            } else if kind.is_dir() {
                stack.push(entry.path());
            } else if kind.is_file() {
                if out.files.len() >= MAX_FILES {
                    out.too_many = true;
                } else {
                    out.files.push(entry.path());
                }
            }
        }
    }
    Ok(out)
}

/// Reads everything of the bundle at `path` that the reader understands and says what is wrong
/// with it. Errors only when the bundle cannot be read at all (not a bundle, `ProjectData`
/// cut short or not Logic's).
pub fn verify(path: &Path) -> Result<VerifyReport, BundleError> {
    let full: FullProject = read_full(path)?;
    let bundle = locate_bundle(path)?;
    let mut problems = Vec::new();
    let tree = walk(&bundle)?;
    if tree.too_many {
        problems.push(format!(
            "more than {MAX_FILES} files: the rest were not looked at"
        ));
    }
    for link in &tree.links {
        problems.push(format!(
            "{} is a link: links are not followed",
            relative(&bundle, link)
        ));
    }
    let (mut bytes, mut plists, mut plists_read) = (0u64, 0usize, 0usize);
    for file in &tree.files {
        bytes += fs::metadata(file).map_or(0, |m| m.len());
        if file.extension().and_then(|e| e.to_str()) == Some("plist") {
            plists += 1;
            match read_plist(&bundle, file) {
                Ok(_) => plists_read += 1,
                Err(e) => problems.push(e.to_string()),
            }
        }
    }
    let alternative = bundle
        .join("Alternatives")
        .join(format!("{:03}", full.info.alternative));
    let metadata = read_plist(&bundle, &alternative.join("MetaData.plist")).ok();
    let declared_tracks = metadata
        .as_ref()
        .and_then(|d| crate::integer(d, "NumberOfTracks"));
    let listed = metadata
        .as_ref()
        .map(|d| crate::string_list(d, "AudioFiles"))
        .unwrap_or_default();
    let audio_present = listed
        .iter()
        .filter(|name| audio_file_exists(&bundle, name))
        .count();
    for name in &listed {
        if !audio_file_exists(&bundle, name) {
            problems.push(format!(
                "the audio file {name} is listed and not in the bundle"
            ));
        }
    }
    let found = read_embedded(path)?;
    if found.incomplete {
        problems.push("the scan of ProjectData stopped early: what it found is partial".into());
    }
    let strips = full.tracks.len();
    let active_strips = full.tracks.iter().filter(|t| t.active).count();
    // The number of tracks the plist declares is not checked against the strips: on the one real
    // template read here the two did not agree (27 against 127 active strips), so a mismatch
    // is no sign of a fault. Both numbers are in the report.
    Ok(VerifyReport {
        files: tree.files.len(),
        bytes,
        plists,
        plists_read,
        declared_tracks,
        embedded_plists: found.plists,
        keyed_archives: found.keyed_archives,
        json_documents: found.json_documents.len(),
        referenced_files: full.referenced_files.clone(),
        song_tempo: full.song_tempo,
        strips,
        active_strips,
        plugins: full.tracks.iter().map(|t| t.plugins.len()).sum::<usize>()
            + full.unassigned_plugins.len(),
        midi_regions: full.tracks.iter().map(|t| t.midi_regions.len()).sum(),
        midi_notes: full
            .tracks
            .iter()
            .flat_map(|t| &t.midi_regions)
            .map(|r| r.notes.len())
            .sum(),
        audio_regions: full.audio_regions.len(),
        audio_files: listed.len(),
        audio_files_present: audio_present,
        problems,
        info: full.info,
    })
}

/// `path` as it is under `root`, for a message.
fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

/// Whether the audio file `name` (as the plist lists it, under the bundle's `Media` folder, or
/// beside the bundle's own files) is there, as a file inside the bundle.
fn audio_file_exists(bundle: &Path, name: &str) -> bool {
    let relative = Path::new(name);
    if relative.is_absolute()
        || relative
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return false;
    }
    [bundle.join("Media").join(relative), bundle.join(relative)]
        .iter()
        .any(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))
}

/// What [`copy`] made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyReport {
    /// The files copied and read back, and their size together.
    pub files: usize,
    pub bytes: u64,
    /// The links that were left out (see the module's text).
    pub links_skipped: Vec<String>,
}

/// Copies the bundle at `src` (a package, or a folder that holds one) to `dst`, which must not
/// be there yet, and reads every copied file back against its original. A copy that does not
/// read back the same is removed. Links are not followed: they are left out and listed.
pub fn copy(src: &Path, dst: &Path) -> Result<CopyReport, BundleError> {
    // It has to be a bundle.
    locate_bundle(src)?;
    if fs::symlink_metadata(dst).is_ok() {
        return Err(BundleError::Exists(dst.display().to_string()));
    }
    let src_real = fs::canonicalize(src).map_err(|e| io(src, &e))?;
    let parent = dst
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| io(parent, &e))?;
    let parent_real = fs::canonicalize(parent).map_err(|e| io(parent, &e))?;
    if parent_real.starts_with(&src_real) {
        return Err(BundleError::Invalid(
            "the copy cannot be inside the project it copies".into(),
        ));
    }
    let tree = walk(src)?;
    if tree.too_many {
        return Err(BundleError::Invalid(format!(
            "the bundle has more than {MAX_FILES} files"
        )));
    }
    fs::create_dir(dst).map_err(|e| io(dst, &e))?;
    match copy_into(src, dst, &tree) {
        Ok(report) => Ok(report),
        Err(e) => {
            // What was made here, and only that, is taken away.
            let _ = fs::remove_dir_all(dst);
            Err(e)
        }
    }
}

fn copy_into(src: &Path, dst: &Path, tree: &Walk) -> Result<CopyReport, BundleError> {
    for dir in &tree.dirs {
        let target = dst.join(dir.strip_prefix(src).unwrap_or(dir));
        fs::create_dir_all(&target).map_err(|e| io(&target, &e))?;
    }
    let mut bytes = 0u64;
    for file in &tree.files {
        let target = dst.join(file.strip_prefix(src).unwrap_or(file));
        bytes += fs::copy(file, &target).map_err(|e| io(file, &e))?;
        if !same_bytes(file, &target)? {
            return Err(BundleError::Mismatch(relative(src, file)));
        }
    }
    Ok(CopyReport {
        files: tree.files.len(),
        bytes,
        links_skipped: tree.links.iter().map(|l| relative(src, l)).collect(),
    })
}

/// Whether the two files hold the same bytes.
fn same_bytes(a: &Path, b: &Path) -> Result<bool, BundleError> {
    let open = |p: &Path| fs::File::open(p).map_err(|e| io(p, &e));
    let (mut fa, mut fb) = (open(a)?, open(b)?);
    let (la, lb) = (
        fa.metadata().map_err(|e| io(a, &e))?.len(),
        fb.metadata().map_err(|e| io(b, &e))?.len(),
    );
    if la != lb {
        return Ok(false);
    }
    let (mut ba, mut bb) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let n = fa.read(&mut ba).map_err(|e| io(a, &e))?;
        if n == 0 {
            return Ok(true);
        }
        fb.read_exact(&mut bb[..n]).map_err(|e| io(b, &e))?;
        if ba[..n] != bb[..n] {
            return Ok(false);
        }
    }
}

/// What to change in a copy. At least one field is given.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Changes {
    /// The tempo in quarter notes a minute, within [`TEMPO_RANGE`].
    pub tempo: Option<f64>,
    /// The time signature's upper number, 1 to 99.
    pub numerator: Option<u32>,
    /// The time signature's lower number: a power of two, 1 to 64.
    pub denominator: Option<u32>,
}

impl Changes {
    fn check(&self) -> Result<(), BundleError> {
        let bad = |m: String| Err(BundleError::Invalid(m));
        if self.tempo.is_none() && self.numerator.is_none() && self.denominator.is_none() {
            return bad("there is nothing to change".into());
        }
        if let Some(t) = self.tempo {
            if !(t.is_finite() && (TEMPO_RANGE.0..=TEMPO_RANGE.1).contains(&t)) {
                return bad(format!(
                    "the tempo must be from {} to {}; got {t}",
                    TEMPO_RANGE.0, TEMPO_RANGE.1
                ));
            }
        }
        if let Some(n) = self.numerator {
            if !(1..=99).contains(&n) {
                return bad(format!(
                    "the time signature's upper number must be 1 to 99; got {n}"
                ));
            }
        }
        if let Some(d) = self.denominator {
            if !(d.is_power_of_two() && d <= 64) {
                return bad(format!(
                    "the time signature's lower number must be 1, 2, 4, 8, 16, 32 or 64; got {d}"
                ));
            }
        }
        Ok(())
    }
}

/// What [`set_metadata`] made.
#[derive(Clone, Debug, PartialEq)]
pub struct SetReport {
    pub copy: CopyReport,
    /// The alternative whose `MetaData.plist` was changed (the active one).
    pub alternative: u32,
    /// What the copy says now, read back.
    pub info: Project,
}

/// Copies the bundle at `src` to `dst` (see [`copy`]) and changes the tempo and the time
/// signature in the active alternative's `MetaData.plist` of the copy. The copy is read back,
/// and it is removed if it does not say what was asked for.
pub fn set_metadata(src: &Path, dst: &Path, changes: &Changes) -> Result<SetReport, BundleError> {
    changes.check()?;
    // Something that cannot be read as a project is not copied and edited.
    let before = read(src)?;
    let copied = copy(src, dst)?;
    match edit_copy(dst, &before, changes) {
        Ok(info) => Ok(SetReport {
            copy: copied,
            alternative: before.alternative,
            info,
        }),
        Err(e) => {
            let _ = fs::remove_dir_all(dst);
            Err(e)
        }
    }
}

fn edit_copy(dst: &Path, before: &Project, changes: &Changes) -> Result<Project, BundleError> {
    let bundle = locate_bundle(dst)?;
    let path = bundle
        .join("Alternatives")
        .join(format!("{:03}", before.alternative))
        .join("MetaData.plist");
    let bytes = fs::read(&path).map_err(|e| io(&path, &e))?;
    if bytes.len() > MAX_PLIST_BYTES {
        return Err(BundleError::Read(Error::TooLarge {
            path: path.display().to_string(),
            limit: MAX_PLIST_BYTES,
        }));
    }
    let binary = bytes.starts_with(b"bplist");
    let mut value: Value = plist::from_bytes(&bytes).map_err(|e| {
        BundleError::Read(Error::Plist {
            path: path.display().to_string(),
            message: e.to_string(),
        })
    })?;
    let Some(dictionary) = value.as_dictionary_mut() else {
        return Err(BundleError::Read(Error::Plist {
            path: path.display().to_string(),
            message: "the plist is not a dictionary".into(),
        }));
    };
    // The meter is changed as a whole: a change of one number keeps the other as it is.
    let (n, d) = (
        changes
            .numerator
            .or_else(|| signature_number(dictionary, "SongSignatureNumerator")),
        changes
            .denominator
            .or_else(|| signature_number(dictionary, "SongSignatureDenominator")),
    );
    if let Some(tempo) = changes.tempo {
        set_real(dictionary, "BeatsPerMinute", tempo);
        // The older name, when the plist has it.
        if find_key(dictionary, "tempo").is_some() {
            set_real(dictionary, "tempo", tempo);
        }
    }
    if changes.numerator.is_some() || changes.denominator.is_some() {
        if let (Some(n), Some(d)) = (n, d) {
            set_integer(dictionary, "SongSignatureNumerator", n);
            set_integer(dictionary, "SongSignatureDenominator", d);
            if find_key(dictionary, "timeSignature").is_some() {
                set_string(dictionary, "timeSignature", &format!("{n}/{d}"));
            }
        } else {
            return Err(BundleError::Invalid(
                "the project has no time signature to change one number of: give both".into(),
            ));
        }
    }
    let written = if binary {
        let mut out = Vec::new();
        value
            .to_writer_binary(&mut out)
            .map_err(|e| BundleError::Io(format!("{}: {e}", path.display())))?;
        out
    } else {
        let mut out = Vec::new();
        value
            .to_writer_xml(&mut out)
            .map_err(|e| BundleError::Io(format!("{}: {e}", path.display())))?;
        out
    };
    fs::write(&path, written).map_err(|e| io(&path, &e))?;
    // Read back, as the reader will see it.
    let after = read(dst)?;
    if let Some(t) = changes.tempo {
        if (after.tempo - t).abs() > 1.0e-9 {
            return Err(BundleError::Mismatch("the tempo".into()));
        }
    }
    if let (Some(n), Some(d)) = (n, d) {
        if (changes.numerator.is_some() || changes.denominator.is_some())
            && after.time_signature.as_deref() != Some(format!("{n}/{d}").as_str())
        {
            return Err(BundleError::Mismatch("the time signature".into()));
        }
    }
    Ok(after)
}

/// The key of `dictionary` named `key` whatever its case, as it is spelt there.
fn find_key(dictionary: &Dictionary, key: &str) -> Option<String> {
    dictionary
        .keys()
        .find(|k| k.eq_ignore_ascii_case(key))
        .cloned()
}

fn signature_number(dictionary: &Dictionary, key: &str) -> Option<u32> {
    crate::integer(dictionary, key)
}

fn set_real(dictionary: &mut Dictionary, key: &str, value: f64) {
    let name = find_key(dictionary, key).unwrap_or_else(|| key.to_string());
    dictionary.insert(name, Value::Real(value));
}

fn set_integer(dictionary: &mut Dictionary, key: &str, value: u32) {
    let name = find_key(dictionary, key).unwrap_or_else(|| key.to_string());
    dictionary.insert(name, Value::Integer(u64::from(value).into()));
}

fn set_string(dictionary: &mut Dictionary, key: &str, value: &str) {
    let name = find_key(dictionary, key).unwrap_or_else(|| key.to_string());
    dictionary.insert(name, Value::String(value.to_string()));
}

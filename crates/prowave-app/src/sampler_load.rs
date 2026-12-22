//! Building the Sampler's zones for a track (Logic: loading an instrument into the Sampler):
//! from an SFZ instrument, an EXS instrument, or one audio file played across the keyboard (the
//! Quick Sampler's way: drop a sound in and play it).
//!
//! Reading the instrument and decoding its samples takes a while, so it runs on a background
//! thread (see `engine_sync.rs`); the finished [`Sampler`] is handed to the engine. A sample
//! that is missing is skipped (and counted in the error text when none could be loaded); an
//! instrument that names more audio than [`MAX_TOTAL_FRAMES`] stops there, so a wrong file
//! cannot use unbounded memory. SFZ and EXS parsing is done by `prowave-sfz` and `prowave-exs`,
//! which refuse sample paths that leave the instrument's folder.
//!
//! Every source is first read into a [`Mapping`] (what the zone editor changes), and the zones
//! are built from that. A sample already in use is not decoded again, so editing an instrument
//! rebuilds it quickly.

use prowave_engine::sample_file::{read_sample, SampleData};
use prowave_engine::sampler::{LoopMode, Zone};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

use crate::instruments::mapping::{Group, Mapping, ZoneDef};
use crate::instruments::quick::QuickDef;
use crate::instruments::{exs, sfz};

/// The most sample frames one instrument may load in all (8 bytes each: 256 MB).
pub const MAX_TOTAL_FRAMES: usize = 32 * 1024 * 1024;

/// Where a track's Sampler gets its sounds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SamplerSource {
    /// An SFZ instrument file (its samples are in its folder).
    Sfz(PathBuf),
    /// An EXS instrument file (its samples are found by file name in its folder, or the
    /// `Samples` folder next to it).
    Exs(PathBuf),
    /// One audio file played on every key: `root` is the key it sounds at, `looped` repeats it
    /// for as long as the key is held.
    Audio {
        path: PathBuf,
        root: u8,
        looped: bool,
    },
    /// The Quick Sampler: one sound with its mode, trim, loop and slices.
    Quick(Box<QuickDef>),
    /// An instrument made in the zone editor, by its name (its zones are the track's edit).
    Custom(String),
}

impl SamplerSource {
    /// The file the sounds come from.
    pub fn path(&self) -> &Path {
        match self {
            Self::Sfz(p) | Self::Exs(p) => p,
            Self::Audio { path, .. } => path,
            Self::Quick(q) => &q.path,
            Self::Custom(_) => Path::new(""),
        }
    }

    /// A name for the Inspector: the file's name, or the instrument's.
    pub fn name(&self) -> String {
        if let Self::Custom(name) = self {
            return name.clone();
        }
        self.path()
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    }

    /// The kind as the project file writes it.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Sfz(_) => "sfz",
            Self::Exs(_) => "exs",
            Self::Audio { .. } => "audio",
            Self::Quick(_) => "quick",
            Self::Custom(_) => "custom",
        }
    }
}

/// The samples now in use, so that an edited instrument does not decode them again.
type Shared = HashMap<(PathBuf, bool), (u64, Weak<SampleData>)>;

fn shared() -> MutexGuard<'static, Shared> {
    static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();
    SHARED
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// What tells two versions of a file apart: its length and time of change.
fn version(path: &Path) -> u64 {
    let Ok(meta) = std::fs::metadata(path) else {
        return 0;
    };
    let time = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as u64);
    time ^ meta.len().rotate_left(32)
}

/// The sample at `path` (played backwards when `reverse`), decoded or shared with whoever
/// already plays it.
pub fn load_sample(path: &Path, reverse: bool) -> Result<Arc<SampleData>, String> {
    let key = (path.to_path_buf(), reverse);
    let now = version(path);
    if let Some((then, sample)) = shared().get(&key) {
        if let Some(sample) = sample.upgrade().filter(|_| *then == now) {
            return Ok(sample);
        }
    }
    let data = if reverse {
        let forward = load_sample(path, false)?;
        let mut frames = forward.frames.clone();
        frames.reverse();
        SampleData::new(frames, forward.sample_rate)
    } else {
        read_sample(path)?
    };
    let data = Arc::new(data);
    let mut cache = shared();
    cache.retain(|_, (_, s)| s.strong_count() > 0);
    cache.insert(key, (now, Arc::downgrade(&data)));
    Ok(data)
}

/// Loads each sample once, within the memory limit.
struct Loader {
    cache: HashMap<(PathBuf, bool), Option<Arc<SampleData>>>,
    frames: usize,
    missing: usize,
}

impl Loader {
    fn new() -> Self {
        Self {
            cache: HashMap::new(),
            frames: 0,
            missing: 0,
        }
    }

    /// The sample at `path`, or `None` (counted as missing) when it cannot be read or the
    /// memory limit is reached.
    fn get(&mut self, path: &Path, reverse: bool) -> Option<Arc<SampleData>> {
        let key = (path.to_path_buf(), reverse);
        if let Some(known) = self.cache.get(&key) {
            return known.clone();
        }
        let loaded = match load_sample(path, reverse) {
            Ok(s) if self.frames + s.frames.len() <= MAX_TOTAL_FRAMES => {
                self.frames += s.frames.len();
                set_error(path, None);
                Some(s)
            }
            Ok(_) => {
                tracing::warn!("sampler: {} would pass the memory limit", path.display());
                None
            }
            Err(e) => {
                tracing::warn!("sampler: {e}");
                set_error(path, Some(e));
                None
            }
        };
        if loaded.is_none() {
            self.missing += 1;
        }
        self.cache.insert(key, loaded.clone());
        loaded
    }
}

/// The zones for `source`. An error (the instrument cannot be read, or none of its samples
/// could be loaded) is returned as text; it is also remembered for [`error`].
pub fn build_zones(source: &SamplerSource) -> Result<Vec<Zone>, String> {
    let result = mapping_of(source).and_then(|m| zones_of(&m, source));
    if !matches!(source, SamplerSource::Custom(_)) {
        set_error(source.path(), result.as_ref().err().cloned());
    }
    result
}

/// The zones of an instrument: `edit` when it has been edited, else what `source` describes.
pub fn build_edited(source: &SamplerSource, edit: Option<&Mapping>) -> Result<Vec<Zone>, String> {
    let Some(mapping) = edit else {
        return build_zones(source);
    };
    let mut loader = Loader::new();
    // An instrument being made may have no zone that plays yet.
    Ok(zones_from(mapping, &mut loader))
}

/// The groups and zones `source` describes, without loading a sample.
pub fn mapping_of(source: &SamplerSource) -> Result<Mapping, String> {
    let mut mapping = match source {
        SamplerSource::Sfz(path) => sfz::mapping(path)?,
        SamplerSource::Exs(path) => exs::load(path)?,
        SamplerSource::Audio { path, root, looped } => {
            let mut zone = ZoneDef::new(path.clone());
            zone.root_key = (*root).min(127);
            if *looped {
                zone.loop_mode = LoopMode::Continuous;
            }
            Mapping {
                zones: vec![zone],
                ..Mapping::default()
            }
        }
        SamplerSource::Quick(q) => q.mapping(),
        SamplerSource::Custom(_) => Mapping::default(),
    };
    mapping.sanitize();
    Ok(mapping)
}

fn zones_of(mapping: &Mapping, source: &SamplerSource) -> Result<Vec<Zone>, String> {
    let mut loader = Loader::new();
    let zones = zones_from(mapping, &mut loader);
    // An instrument still being made (no file chosen yet) may be silent.
    if matches!(source, SamplerSource::Custom(_))
        || mapping.zones.is_empty() && source.path().as_os_str().is_empty()
    {
        return Ok(zones);
    }
    finish(zones, &loader, source.path())
}

fn zones_from(mapping: &Mapping, loader: &mut Loader) -> Vec<Zone> {
    let plain = Group::new("");
    mapping
        .zones
        .iter()
        .filter_map(|def| {
            let group = mapping.groups.get(def.group).unwrap_or(&plain);
            if group.mute || def.path.as_os_str().is_empty() {
                return None;
            }
            let sample = loader.get(&def.path, def.reverse)?;
            Some(zone_of(def, group, sample))
        })
        .collect()
}

/// One zone definition with its group's offsets, playing `sample` (already backwards when the
/// zone is reversed).
pub(crate) fn zone_of(def: &ZoneDef, group: &Group, sample: Arc<SampleData>) -> Zone {
    let len = sample.frames.len();
    let at = |v: u32| (v as usize).min(len);
    let mut z = Zone::new(sample);
    z.key_low = def.key_low;
    z.key_high = def.key_high;
    z.vel_low = def.vel_low;
    z.vel_high = def.vel_high;
    z.root_key = def.root_key;
    z.tune_cents = def.tune_cents + group.tune_cents;
    z.pitch_track = def.pitch_track;
    z.volume_db = def.volume_db + group.volume_db;
    z.pan = (def.pan + group.pan).clamp(-1.0, 1.0);
    z.cutoff_oct = group.cutoff_oct;
    z.loop_mode = def.loop_mode;
    let (mut start, mut end) = (at(def.start), if def.end == 0 { len } else { at(def.end) });
    if end <= start {
        (start, end) = (0, len);
    }
    let loop_start = at(def.loop_start);
    let loop_end = if def.loop_end == 0 {
        end
    } else {
        at(def.loop_end)
    };
    // Positions are of the file as recorded; a reversed sample is mirrored.
    (z.start, z.end, z.loop_start, z.loop_end) = if def.reverse {
        (
            len - end,
            len - start,
            len - loop_end.max(loop_start),
            len - loop_start.min(loop_end),
        )
    } else {
        (start, end, loop_start, loop_end)
    };
    z.attack = def.attack;
    z.hold = def.hold;
    z.decay = def.decay;
    z.sustain = def.sustain;
    z.release = def.release;
    z.seq_length = def.seq_length;
    z.seq_position = def.seq_position;
    z.group = def.choke;
    z.off_by = def.off_by;
    z.cc = def.cc;
    z
}

/// The zones, or an error saying why there are none.
fn finish(zones: Vec<Zone>, loader: &Loader, path: &Path) -> Result<Vec<Zone>, String> {
    if zones.is_empty() {
        return Err(if loader.missing > 0 {
            format!(
                "{}: none of its {} samples could be loaded",
                path.display(),
                loader.missing
            )
        } else {
            format!("{}: the instrument has no samples", path.display())
        });
    }
    Ok(zones)
}

// ---------------------------------------------------------------------------------------------
// What went wrong, for the Inspector.

fn errors() -> MutexGuard<'static, HashMap<PathBuf, String>> {
    static ERRORS: OnceLock<Mutex<HashMap<PathBuf, String>>> = OnceLock::new();
    ERRORS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn set_error(path: &Path, error: Option<String>) {
    let mut map = errors();
    match error {
        Some(e) => {
            map.insert(path.to_path_buf(), e);
        }
        None => {
            map.remove(path);
        }
    }
}

/// Why the instrument at `path` could not be loaded the last time it was tried.
pub fn error(path: &Path) -> Option<String> {
    errors().get(path).cloned()
}

#[cfg(test)]
#[path = "sampler_load_tests.rs"]
mod tests;

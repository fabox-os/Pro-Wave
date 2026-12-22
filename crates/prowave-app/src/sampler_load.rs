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
use crate::instruments::sfz;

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
        SamplerSource::Sfz(path) => mapping_from_sfz(path)?,
        SamplerSource::Exs(path) => mapping_from_exs(path)?,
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
fn zone_of(def: &ZoneDef, group: &Group, sample: Arc<SampleData>) -> Zone {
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
    z
}

fn mapping_from_sfz(path: &Path) -> Result<Mapping, String> {
    let instrument = prowave_sfz::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dir = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    // SFZ's built-in generators (`*sine`) name no file.
    let regions: Vec<_> = instrument
        .regions
        .iter()
        .filter(|r| !r.sample.starts_with('*'))
        .collect();
    let (groups, group_of) = sfz::groups(&regions);
    let zones = regions
        .iter()
        .zip(group_of)
        .map(|(r, group)| {
            let mut z = ZoneDef::new(dir.join(&r.sample));
            z.group = group;
            z.key_low = r.key_low;
            z.key_high = r.key_high;
            z.vel_low = r.vel_low;
            z.vel_high = r.vel_high;
            z.root_key = r.root_key;
            z.tune_cents = f32::from(r.transpose) * 100.0 + r.tune_cents;
            z.volume_db = r.volume_db;
            z.pan = r.pan_percent / 100.0;
            z.loop_mode = match r.loop_mode {
                prowave_sfz::LoopMode::NoLoop => LoopMode::NoLoop,
                prowave_sfz::LoopMode::OneShot => LoopMode::OneShot,
                prowave_sfz::LoopMode::Continuous => LoopMode::Continuous,
                prowave_sfz::LoopMode::Sustain => LoopMode::Sustain,
            };
            z.loop_start = r.loop_start.unwrap_or(0);
            z.loop_end = r.loop_end.map_or(0, |v| v.saturating_add(1));
            z.attack = r.amp.attack;
            z.hold = r.amp.hold;
            z.decay = r.amp.decay;
            z.sustain = r.amp.sustain;
            z.release = r.amp.release;
            z.seq_length = r.seq_length;
            z.seq_position = r.seq_position;
            z.choke = r.group;
            z.off_by = r.off_by;
            z
        })
        .collect();
    Ok(Mapping { groups, zones })
}

fn mapping_from_exs(path: &Path) -> Result<Mapping, String> {
    let instrument = prowave_exs::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dir = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let mut mapping = Mapping::default();
    // The groups' own volume and pan are not decoded (how EXS encodes them is not verified).
    if !instrument.groups.is_empty() {
        mapping.groups = (1..=instrument.groups.len())
            .map(|n| Group::new(format!("Group {n}")))
            .collect();
    }
    for z in &instrument.zones {
        let Some(sample) = z.sample.and_then(|i| instrument.samples.get(i)) else {
            continue;
        };
        if !sample.file_name_is_safe() {
            continue;
        }
        // EXS stores an absolute path of the machine it was made on: the file is looked for by
        // its name next to the instrument, then in a `Samples` folder there.
        let next_to = dir.join(&sample.file_name);
        let found = [next_to.clone(), dir.join("Samples").join(&sample.file_name)]
            .into_iter()
            .find(|p| p.is_file())
            .unwrap_or(next_to);
        let group = z.group.and_then(|g| instrument.groups.get(g));
        let mut def = exs_zone(z, group, found);
        def.group = z.group.filter(|&g| g < mapping.groups.len()).unwrap_or(0);
        mapping.zones.push(def);
    }
    Ok(mapping)
}

/// One EXS zone as a zone of the instrument.
fn exs_zone(z: &prowave_exs::Zone, group: Option<&prowave_exs::Group>, sample: PathBuf) -> ZoneDef {
    let mut out = ZoneDef::new(sample);
    out.key_low = z.key_low;
    out.key_high = z.key_high;
    out.vel_low = z.vel_low;
    out.vel_high = z.vel_high;
    out.root_key = z.root_key;
    out.tune_cents = f32::from(z.coarse_tuning) * 100.0 + f32::from(z.fine_tuning);
    out.volume_db = f32::from(z.volume_adjust);
    out.pan = f32::from(z.pan) / 64.0;
    // Zones that do not follow the keyboard's pitch play every key at the root's pitch.
    out.pitch_track = z.pitch_tracking;
    out.reverse = z.reverse;
    out.start = z.sample_start;
    out.end = z.sample_end;
    out.loop_mode = if z.one_shot {
        LoopMode::OneShot
    } else if z.loop_enabled {
        if z.loop_play_to_end_on_release {
            LoopMode::Sustain
        } else {
            LoopMode::Continuous
        }
    } else {
        LoopMode::NoLoop
    };
    out.loop_start = z.loop_start;
    out.loop_end = if z.loop_end == 0 {
        0
    } else {
        z.loop_end.saturating_add(1)
    };
    // An exclusive group is a choke group: a new note cuts the others of its group.
    if let Some(g) = group {
        if g.exclusive > 0 {
            out.choke = u32::from(g.exclusive);
            out.off_by = u32::from(g.exclusive);
        }
    }
    out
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
mod tests {
    use super::*;

    fn wav(frames: usize, level: f32) -> Vec<u8> {
        let data = frames as u32 * 4;
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&(36 + data).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&3u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&48_000u32.to_le_bytes());
        v.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
        v.extend_from_slice(&4u16.to_le_bytes());
        v.extend_from_slice(&32u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data.to_le_bytes());
        for _ in 0..frames {
            v.extend_from_slice(&level.to_le_bytes());
        }
        v
    }

    #[test]
    fn an_audio_file_becomes_one_zone_on_every_key_rooted_where_asked() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("pad.wav");
        std::fs::write(&file, wav(4_800, 0.5)).expect("write");
        let zones = build_zones(&SamplerSource::Audio {
            path: file.clone(),
            root: 48,
            looped: true,
        })
        .expect("zones");
        assert_eq!(zones.len(), 1);
        let z = &zones[0];
        assert_eq!(
            (z.key_low, z.key_high, z.vel_low, z.vel_high),
            (0, 127, 0, 127)
        );
        assert_eq!(z.root_key, 48);
        assert_eq!(z.loop_mode, LoopMode::Continuous);
        let plain = build_zones(&SamplerSource::Audio {
            path: file,
            root: 200,
            looped: false,
        })
        .expect("zones");
        assert_eq!(
            plain[0].root_key, 127,
            "a root past the keyboard is the top key"
        );
        assert_eq!(plain[0].loop_mode, LoopMode::NoLoop);
        // A file that is not audio is an error, remembered for the Inspector.
        let junk = dir.path().join("junk.wav");
        std::fs::write(&junk, b"no").expect("write");
        let src = SamplerSource::Audio {
            path: junk.clone(),
            root: 60,
            looped: false,
        };
        assert!(build_zones(&src).is_err());
        assert!(error(&junk).is_some());
    }

    #[test]
    fn an_sfz_instrument_becomes_zones_with_its_ranges_loops_envelope_and_round_robin() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join("a.wav"), wav(4_800, 0.4)).expect("write");
        std::fs::write(dir.path().join("b.wav"), wav(2_400, 0.2)).expect("write");
        let sfz = "<group> ampeg_attack=0.1 ampeg_release=0.5 seq_length=2\n\
                   <region> sample=a.wav lokey=36 hikey=47 pitch_keycenter=40 transpose=2 tune=10 \
                   volume=-3 pan=-50 loop_mode=loop_sustain loop_start=100 loop_end=999 seq_position=1\n\
                   <region> sample=a.wav lokey=36 hikey=47 pitch_keycenter=40 seq_position=2\n\
                   <region> sample=b.wav key=60 lovel=80 loop_mode=one_shot group=3 off_by=4\n\
                   <region> sample=*sine key=70\n\
                   <region> sample=missing.wav key=71\n";
        let path = dir.path().join("kit.sfz");
        std::fs::write(&path, sfz).expect("write");
        let zones = build_zones(&SamplerSource::Sfz(path)).expect("zones");
        assert_eq!(
            zones.len(),
            3,
            "the generator and the missing sample are skipped"
        );
        let z = &zones[0];
        assert_eq!((z.key_low, z.key_high, z.root_key), (36, 47, 40));
        assert_eq!(
            z.tune_cents, 210.0,
            "transpose 2 semitones and tune 10 cents"
        );
        assert_eq!((z.volume_db, z.pan), (-3.0, -0.5));
        assert_eq!(z.loop_mode, LoopMode::Sustain);
        assert_eq!(
            (z.loop_start, z.loop_end),
            (100, 1000),
            "SFZ's loop_end is the last frame"
        );
        assert_eq!((z.attack, z.release), (0.1, 0.5));
        assert_eq!((z.seq_length, z.seq_position), (2, 1));
        assert_eq!(zones[1].seq_position, 2);
        assert!(
            std::sync::Arc::ptr_eq(&zones[0].sample, &zones[1].sample),
            "one decode for a sample used twice"
        );
        let drum = &zones[2];
        assert_eq!(
            (drum.vel_low, drum.loop_mode, drum.group, drum.off_by),
            (80, LoopMode::OneShot, 3, 4)
        );
        // Nothing loadable is an error that says why.
        let empty = dir.path().join("empty.sfz");
        std::fs::write(&empty, "<region> sample=nothing.wav key=60\n").expect("write");
        let e = build_zones(&SamplerSource::Sfz(empty)).unwrap_err();
        assert!(e.contains("none of its"), "{e}");
        // An instrument that leaves its folder is refused by the reader.
        let sneaky = dir.path().join("sneaky.sfz");
        std::fs::write(&sneaky, "<region> sample=../../etc/passwd key=60\n").expect("write");
        assert!(build_zones(&SamplerSource::Sfz(sneaky)).is_err());
        assert!(build_zones(&SamplerSource::Sfz(dir.path().join("none.sfz"))).is_err());
    }

    fn exs_zone_literal() -> prowave_exs::Zone {
        prowave_exs::Zone {
            key_low: 36,
            key_high: 72,
            vel_low: 1,
            vel_high: 127,
            root_key: 48,
            fine_tuning: 12,
            coarse_tuning: -2,
            pan: 32,
            volume_adjust: -6,
            one_shot: false,
            pitch_tracking: true,
            reverse: false,
            sample_start: 100,
            sample_end: 0,
            loop_start: 10,
            loop_end: 50,
            loop_enabled: true,
            loop_equal_power: false,
            loop_play_to_end_on_release: false,
            loop_direction: prowave_exs::LoopDirection::Forward,
            group: Some(0),
            sample: Some(0),
        }
    }

    #[test]
    fn an_exs_zone_maps_its_tuning_pan_loop_trim_and_exclusive_group() {
        let sample = Arc::new(SampleData::new(vec![[0.1, 0.1]; 1000], 48_000));
        let group = prowave_exs::Group {
            volume: 0,
            pan: 0,
            polyphony: 0,
            exclusive: 5,
            vel_low: 0,
            vel_high: 127,
            release_trigger_time: 0,
            round_robin_position: None,
            start_note: 0,
            end_note: 127,
        };
        let built = |z: &prowave_exs::Zone, g| {
            zone_of(
                &exs_zone(z, g, "a.wav".into()),
                &Group::new(""),
                sample.clone(),
            )
        };
        let z = built(&exs_zone_literal(), Some(&group));
        assert_eq!((z.key_low, z.key_high, z.root_key), (36, 72, 48));
        assert_eq!(z.tune_cents, -188.0, "-2 semitones and +12 cents");
        assert_eq!((z.volume_db, z.pan), (-6.0, 0.5));
        assert_eq!(
            (z.start, z.end),
            (100, 1000),
            "an end of 0 is the whole sample"
        );
        assert_eq!(z.loop_mode, LoopMode::Continuous);
        assert_eq!((z.loop_start, z.loop_end), (10, 51));
        assert_eq!((z.group, z.off_by), (5, 5));
        assert!(z.pitch_track);
        // One-shot and play-to-end-on-release; a bad trim falls back to the whole sample.
        let mut odd = exs_zone_literal();
        odd.one_shot = true;
        odd.sample_start = 900;
        odd.sample_end = 20;
        let o = built(&odd, None);
        assert_eq!(o.loop_mode, LoopMode::OneShot);
        assert_eq!((o.start, o.end), (0, 1000));
        assert_eq!((o.group, o.off_by), (0, 0));
        let mut tail = exs_zone_literal();
        tail.loop_play_to_end_on_release = true;
        assert_eq!(built(&tail, None).loop_mode, LoopMode::Sustain);
    }

    #[test]
    fn a_missing_exs_is_an_error_and_names_come_from_the_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert!(build_zones(&SamplerSource::Exs(dir.path().join("none.exs"))).is_err());
        let junk = dir.path().join("junk.exs");
        std::fs::write(&junk, b"this is not an exs file at all").expect("write");
        assert!(build_zones(&SamplerSource::Exs(junk.clone())).is_err());
        let src = SamplerSource::Exs(junk);
        assert_eq!(src.name(), "junk.exs");
        assert_eq!(src.kind(), "exs");
        assert_eq!(SamplerSource::Sfz("/x/a.sfz".into()).kind(), "sfz");
    }

    #[test]
    fn an_sfz_instrument_plays_end_to_end_through_the_sampler_at_the_right_pitch() {
        use prowave_engine::sampler::{defaults, Sampler};
        let dir = tempfile::tempdir().expect("temp dir");
        // A 440 Hz sine, 1 second at 48 kHz, as the sample of the instrument.
        let mut data = Vec::new();
        for i in 0..48_000 {
            let v = (std::f32::consts::TAU * 440.0 * i as f32 / 48_000.0).sin() * 0.8;
            data.extend_from_slice(&v.to_le_bytes());
        }
        let mut w = wav(0, 0.0);
        w.truncate(44);
        w[4..8].copy_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w[40..44].copy_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        std::fs::write(dir.path().join("tone.wav"), w).expect("write");
        let path = dir.path().join("tone.sfz");
        std::fs::write(
            &path,
            "<region> sample=tone.wav pitch_keycenter=69 lokey=0 hikey=127\n",
        )
        .expect("write");
        let zones = build_zones(&SamplerSource::Sfz(path)).expect("zones");
        let mut sampler = Sampler::new(zones, 48_000.0, defaults());
        sampler.note_on(81, 100); // an octave above the root
        let x: Vec<f32> = (0..24_000).map(|_| sampler.render().0).collect();
        // Count rising zero crossings: 880 Hz over 0.5 s is about 440 cycles.
        let cycles = x[2_000..]
            .windows(2)
            .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
            .count() as f32
            / (22_000.0 / 48_000.0);
        assert!((cycles - 880.0).abs() < 12.0, "{cycles} Hz");
    }
}

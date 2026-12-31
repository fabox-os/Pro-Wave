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

use prowave_engine::sample_file::{read_sample, SampleData};
use prowave_engine::sampler::{LoopMode, Zone};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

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
        edit: AudioEdit,
    },
}

/// Non-destructive Quick Sampler settings. Trim positions use 1/100 percent units;
/// slice count 1 means normal pitch tracking, greater than 1 maps unpitched slices to keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioEdit {
    pub trim_start: u16,
    pub trim_end: u16,
    pub one_shot: bool,
    pub slices: u8,
    pub transient_slices: bool,
    pub beat_slices: bool,
    /// Source tempo in tenths of BPM; integer storage gives stable job equality.
    pub beat_bpm_tenths: u16,
    /// Grid subdivisions per quarter note (1, 2, 4, 8).
    pub beat_division: u8,
    /// A source tempo was explicitly entered or accepted from file metadata.
    pub beat_tempo_set: bool,
}

impl Default for AudioEdit {
    fn default() -> Self {
        Self {
            trim_start: 0,
            trim_end: 10_000,
            one_shot: false,
            slices: 1,
            transient_slices: false,
            beat_slices: false,
            beat_bpm_tenths: 1200,
            beat_division: 1,
            beat_tempo_set: false,
        }
    }
}

impl AudioEdit {
    /// Apply a known file tag only once; a chosen source tempo is never silently replaced.
    pub fn use_tagged_tempo_if_unset(&mut self, tagged: Option<u16>) -> bool {
        if self.beat_slices && !self.beat_tempo_set {
            if let Some(bpm) = tagged.filter(|b| (300..=3000).contains(b)) {
                self.beat_bpm_tenths = bpm;
                self.beat_tempo_set = true;
                return true;
            }
        }
        false
    }
    pub fn sanitized(mut self) -> Self {
        self.trim_start = self.trim_start.min(9_999);
        self.trim_end = self.trim_end.clamp(self.trim_start + 1, 10_000);
        self.slices = self.slices.clamp(1, 32);
        self.transient_slices &= self.slices > 1;
        self.beat_slices &= self.slices > 1;
        if self.beat_slices {
            self.transient_slices = false;
        }
        self.beat_bpm_tenths = if self.beat_bpm_tenths == 0 {
            1200
        } else {
            self.beat_bpm_tenths.clamp(300, 3000)
        };
        if !matches!(self.beat_division, 1 | 2 | 4 | 8) {
            self.beat_division = 1;
        }
        self
    }
}

impl SamplerSource {
    /// The file the sounds come from.
    pub fn path(&self) -> &Path {
        match self {
            Self::Sfz(p) | Self::Exs(p) => p,
            Self::Audio { path, .. } => path,
        }
    }

    /// A name for the Inspector: the file's name.
    pub fn name(&self) -> String {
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
        }
    }
}

/// Reads decoded samples once each, within the memory limit.
struct Loader {
    cache: HashMap<PathBuf, Option<Arc<SampleData>>>,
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
    fn get(&mut self, path: &Path) -> Option<Arc<SampleData>> {
        if let Some(known) = self.cache.get(path) {
            return known.clone();
        }
        let loaded = match read_sample(path) {
            Ok(s) if self.frames + s.frames.len() <= MAX_TOTAL_FRAMES => {
                self.frames += s.frames.len();
                Some(Arc::new(s))
            }
            Ok(_) => {
                tracing::warn!("sampler: {} would pass the memory limit", path.display());
                None
            }
            Err(e) => {
                tracing::warn!("sampler: {e}");
                None
            }
        };
        if loaded.is_none() {
            self.missing += 1;
        }
        self.cache.insert(path.to_path_buf(), loaded.clone());
        loaded
    }
}

/// The zones for `source`. An error (the instrument cannot be read, or none of its samples
/// could be loaded) is returned as text; it is also remembered for [`error`].
pub fn build_zones(source: &SamplerSource) -> Result<Vec<Zone>, String> {
    let result = match source {
        SamplerSource::Sfz(path) => zones_from_sfz(path),
        SamplerSource::Exs(path) => zones_from_exs(path),
        SamplerSource::Audio {
            path,
            root,
            looped,
            edit,
        } => zones_from_audio(path, *root, *looped, *edit),
    };
    if result.is_err() && matches!(source, SamplerSource::Audio { .. }) {
        audio_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(source.path());
    }
    set_error(source.path(), result.as_ref().err().cloned());
    result
}

/// Find positive envelope edges in the trimmed waveform, using stereo absolute amplitude
/// rather than phase-sensitive mono summing. The user-facing count is a maximum; choose strongest
/// separated attacks, preserve their real positions, and fall back to equal divisions only when
/// no reliable onset exists.
fn transient_boundaries(sample: &SampleData, start: usize, end: usize, limit: usize) -> Vec<usize> {
    let count = limit.max(1).min(end - start);
    let equal = || {
        (0..=count)
            .map(|i| start + (end - start) * i / count)
            .collect::<Vec<_>>()
    };
    if count < 2 {
        return equal();
    }
    let hop = (sample.sample_rate as usize / 400).max(1); // 2.5 ms
    let gap = (sample.sample_rate as usize / 50).max(hop); // 20 ms
    let frames = &sample.frames[start..end];
    let envelope: Vec<f32> = frames
        .chunks(hop)
        .map(|block| {
            block
                .iter()
                .map(|f| f[0].abs().max(f[1].abs()))
                .sum::<f32>()
                / block.len() as f32
        })
        .collect();
    let peak = envelope.iter().copied().fold(0., f32::max);
    if peak < 0.00001 {
        return equal();
    }
    let mut candidates = Vec::new();
    for i in 1..envelope.len() {
        let before = envelope[i - 1];
        let rise = envelope[i] - before;
        let threshold = (peak * 0.035).max(before * 0.12);
        if rise <= threshold {
            continue;
        }
        // Refine from the frame envelope into this block: first real rise above the local floor.
        let from = i * hop;
        let to = (from + hop).min(frames.len());
        let crossing = frames[from..to]
            .iter()
            .position(|f| f[0].abs().max(f[1].abs()) > before + threshold)
            .unwrap_or(0);
        let at = start + from + crossing;
        if at.saturating_sub(start) >= gap && end.saturating_sub(at) >= gap {
            candidates.push((at, rise));
        }
    }
    candidates.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut boundaries = vec![start, end];
    for (at, _) in candidates {
        if boundaries.len() > count {
            break;
        }
        if boundaries.iter().all(|other| other.abs_diff(at) >= gap) {
            boundaries.push(at);
        }
    }
    if boundaries.len() == 2 {
        return equal();
    }
    boundaries.sort_unstable();
    boundaries
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioInfo {
    pub frames: usize,
    pub sample_rate: u32,
    pub tagged_bpm_tenths: Option<u16>,
}
struct CachedAudio {
    len: u64,
    modified: Option<std::time::SystemTime>,
    sample: std::sync::Weak<SampleData>,
    info: AudioInfo,
}
fn audio_cache() -> &'static Mutex<HashMap<PathBuf, CachedAudio>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedAudio>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}
fn tagged_tempo(path: &Path) -> Option<u16> {
    crate::apple_loops::read_file(path)?
        .tempo
        .filter(|bpm| (30.0..=300.0).contains(bpm))
        .map(|bpm| (bpm * 10.).round() as u16)
}
/// Read actual file information recorded by the background loader; never decode from the UI.
pub fn audio_info(path: &Path) -> Option<AudioInfo> {
    audio_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(path)
        .map(|p| p.info)
}
fn audio_sample(path: &Path) -> Result<Arc<SampleData>, String> {
    let metadata = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let len = metadata.len();
    let modified = metadata.modified().ok();
    {
        let cache = audio_cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = cache
            .get(path)
            .filter(|e| e.len == len && e.modified == modified)
        {
            if let Some(sample) = entry.sample.upgrade() {
                return Ok(sample);
            }
        }
    }
    let sample = Arc::new(read_sample(path)?);
    if sample.frames.is_empty() || sample.frames.len() > MAX_TOTAL_FRAMES {
        return Err("Audio sample is empty or too large".into());
    }
    let info = AudioInfo {
        frames: sample.frames.len(),
        sample_rate: sample.sample_rate,
        tagged_bpm_tenths: tagged_tempo(path),
    };
    let after = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if after.len() != len || after.modified().ok() != modified {
        return Err("Sample changed during loading".into());
    }
    let mut cache = audio_cache().lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= 64 && !cache.contains_key(path) {
        let remove = cache
            .iter()
            .find(|(_, v)| v.sample.strong_count() == 0)
            .or_else(|| cache.iter().next())
            .map(|(k, _)| k.clone());
        if let Some(k) = remove {
            cache.remove(&k);
        }
    }
    cache.insert(
        path.to_path_buf(),
        CachedAudio {
            len,
            modified,
            sample: Arc::downgrade(&sample),
            info,
        },
    );
    Ok(sample)
}

fn trim_bounds(len: usize, edit: AudioEdit) -> (usize, usize) {
    let start = (len as u64 * u64::from(edit.trim_start) / 10_000) as usize;
    let end = ((len as u64 * u64::from(edit.trim_end) / 10_000) as usize).clamp(start + 1, len);
    (start, end)
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeatLayout {
    pub count: u8,
    pub first_key: u8,
    pub last_key: u8,
    pub mapped_seconds: f32,
    pub trimmed_seconds: f32,
}
/// Exactly the same beat rounding and root clamp as the playable zones. Useful during
/// tempo/trim changes even while the next instrument is being built.
pub fn beat_layout(info: AudioInfo, root: u8, edit: AudioEdit) -> Option<BeatLayout> {
    if info.frames == 0 || info.sample_rate == 0 {
        return None;
    }
    let edit = edit.sanitized();
    let (start, end) = trim_bounds(info.frames, edit);
    let boundaries = beat_boundaries(
        info.sample_rate,
        start,
        end,
        usize::from(edit.slices).min(end - start),
        edit,
    );
    let count = (boundaries.len() - 1) as u8;
    let first_key = root.min(128 - count);
    Some(BeatLayout {
        count,
        first_key,
        last_key: first_key + count - 1,
        mapped_seconds: (boundaries.last().copied()? - start) as f32 / info.sample_rate as f32,
        trimmed_seconds: (end - start) as f32 / info.sample_rate as f32,
    })
}

/// Source-tempo beat grid anchored at the non-destructive trim start. Round each absolute
/// cumulative boundary, not the previous slice duration, so fractional frame steps do not drift.
/// The maximum count intentionally leaves later audio unmapped rather than making an oversized
/// last slice. A short final beat is clipped at the selected sample end.
fn beat_boundaries(
    sample_rate: u32,
    start: usize,
    end: usize,
    limit: usize,
    edit: AudioEdit,
) -> Vec<usize> {
    let edit = edit.sanitized();
    let den = u64::from(edit.beat_bpm_tenths) * u64::from(edit.beat_division);
    let num = u64::from(sample_rate.max(1)) * 600;
    let mut boundaries = vec![start];
    for n in 1..=limit.clamp(1, 32) {
        let offset = (num * n as u64 + den / 2) / den;
        let next = start
            .saturating_add(offset as usize)
            .max(boundaries.last().copied().unwrap_or(start) + 1)
            .min(end);
        boundaries.push(next);
        if next == end {
            break;
        }
    }
    boundaries
}

fn zones_from_audio(
    path: &Path,
    root: u8,
    looped: bool,
    edit: AudioEdit,
) -> Result<Vec<Zone>, String> {
    let sample = audio_sample(path)?;
    let len = sample.frames.len();
    if len == 0 || len > MAX_TOTAL_FRAMES {
        return Err("Audio sample is empty or too large".into());
    }
    let edit = edit.sanitized();
    let (start, end) = trim_bounds(len, edit);
    let count = usize::from(edit.slices).min(end - start);
    if edit.slices > 1 {
        let boundaries: Vec<_> = if edit.beat_slices {
            beat_boundaries(sample.sample_rate, start, end, count, edit)
        } else if edit.transient_slices {
            transient_boundaries(&sample, start, end, count)
        } else {
            (0..=count)
                .map(|n| start + (end - start) * n / count)
                .collect()
        };
        let mapped = (boundaries.len() - 1) as u8;
        let root = root.min(
            128 - if edit.beat_slices {
                mapped
            } else {
                edit.slices
            },
        );
        let mut zones = Vec::with_capacity(boundaries.len() - 1);
        for (n, pair) in boundaries.windows(2).enumerate() {
            let key = root + n as u8;
            let mut z = Zone::new(sample.clone());
            z.root_key = key;
            z.key_low = key;
            z.key_high = key;
            z.pitch_track = false;
            z.start = pair[0];
            z.end = pair[1];
            z.loop_start = z.start;
            z.loop_end = z.end;
            z.loop_mode = LoopMode::OneShot;
            zones.push(z);
        }
        Ok(zones)
    } else {
        let mut z = Zone::new(sample);
        z.root_key = root.min(127);
        z.start = start;
        z.end = end;
        z.loop_start = start;
        z.loop_end = end;
        z.loop_mode = if edit.one_shot {
            LoopMode::OneShot
        } else if looped {
            LoopMode::Continuous
        } else {
            LoopMode::NoLoop
        };
        z.release = 0.02;
        Ok(vec![z])
    }
}

fn zones_from_sfz(path: &Path) -> Result<Vec<Zone>, String> {
    let instrument = prowave_sfz::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dir = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let mut loader = Loader::new();
    let mut zones = Vec::new();
    for r in &instrument.regions {
        // SFZ's built-in generators (`*sine`) name no file.
        if r.sample.starts_with('*') {
            continue;
        }
        let Some(sample) = loader.get(&dir.join(&r.sample)) else {
            continue;
        };
        let len = sample.frames.len();
        let mut z = Zone::new(sample);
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
        z.loop_start = r.loop_start.map_or(0, |v| v as usize).min(len);
        z.loop_end = r
            .loop_end
            .map_or(len, |v| (v as usize).saturating_add(1))
            .min(len);
        z.attack = r.amp.attack;
        z.hold = r.amp.hold;
        z.decay = r.amp.decay;
        z.sustain = r.amp.sustain;
        z.release = r.amp.release;
        z.seq_length = r.seq_length;
        z.seq_position = r.seq_position;
        z.group = r.group;
        z.off_by = r.off_by;
        zones.push(z);
    }
    finish(zones, &loader, path)
}

fn zones_from_exs(path: &Path) -> Result<Vec<Zone>, String> {
    let instrument = prowave_exs::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dir = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let mut loader = Loader::new();
    let mut zones = Vec::new();
    for z in &instrument.zones {
        let Some(sample) = z.sample.and_then(|i| instrument.samples.get(i)) else {
            continue;
        };
        if !sample.file_name_is_safe() {
            continue;
        }
        // EXS stores an absolute path of the machine it was made on: the file is looked for by
        // its name next to the instrument, then in a `Samples` folder there.
        let found = [
            dir.join(&sample.file_name),
            dir.join("Samples").join(&sample.file_name),
        ]
        .into_iter()
        .find(|p| p.is_file());
        let Some(data) = found.and_then(|p| loader.get(&p)) else {
            loader.missing += 1;
            continue;
        };
        let group = z.group.and_then(|g| instrument.groups.get(g));
        zones.push(exs_zone(z, group, data));
    }
    finish(zones, &loader, path)
}

/// One EXS zone as a Sampler zone (the sample is already loaded).
fn exs_zone(
    z: &prowave_exs::Zone,
    group: Option<&prowave_exs::Group>,
    sample: Arc<SampleData>,
) -> Zone {
    let len = sample.frames.len();
    let mut out = Zone::new(sample);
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
    out.start = (z.sample_start as usize).min(len);
    out.end = if z.sample_end == 0 {
        len
    } else {
        (z.sample_end as usize).min(len)
    };
    if out.end <= out.start {
        out.end = len;
        out.start = 0;
    }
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
    out.loop_start = (z.loop_start as usize).min(len);
    out.loop_end = if z.loop_end == 0 {
        out.end
    } else {
        (z.loop_end as usize).saturating_add(1).min(len)
    };
    // An exclusive group is a choke group: a new note cuts the others of its group.
    if let Some(g) = group {
        if g.exclusive > 0 {
            out.group = u32::from(g.exclusive);
            out.off_by = u32::from(g.exclusive);
        }
    }
    out.release = 0.02;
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
            edit: AudioEdit::default(),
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
            edit: AudioEdit::default(),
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
            edit: AudioEdit::default(),
        };
        assert!(build_zones(&src).is_err());
        assert!(error(&junk).is_some());
    }

    #[test]
    fn quick_sampler_trim_and_one_shot_render_the_selected_frames() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("trim.wav");
        std::fs::write(&file, wav(4_800, 0.5)).unwrap();
        let edit = AudioEdit {
            trim_start: 2500,
            trim_end: 5000,
            one_shot: true,
            slices: 1,
            transient_slices: false,
            beat_slices: false,
            beat_bpm_tenths: 1200,
            beat_division: 1,
            beat_tempo_set: false,
        };
        let zones = build_zones(&SamplerSource::Audio {
            path: file,
            root: 60,
            looped: false,
            edit,
        })
        .unwrap();
        assert_eq!((zones[0].start, zones[0].end), (1200, 2400));
        assert_eq!(zones[0].loop_mode, LoopMode::OneShot);
        let mut sampler = prowave_engine::sampler::Sampler::new(
            zones,
            48_000.,
            prowave_engine::sampler::defaults(),
        );
        sampler.note_on(60, 127);
        for _ in 0..10 {
            sampler.render();
        }
        sampler.note_off(60);
        let (l, r) = sampler.render();
        assert!(
            l.abs() + r.abs() > 0.001,
            "one shot plays after key release"
        );
        for _ in 0..1200 {
            sampler.render();
        }
        let (l, r) = sampler.render();
        assert!(l.abs() + r.abs() < 1e-5, "trimmed end stops the sample");
    }

    #[test]
    fn quick_sampler_slices_partition_trim_and_map_keys_without_transposition() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("slices.wav");
        std::fs::write(&file, wav(4_800, 0.5)).unwrap();
        let edit = AudioEdit {
            trim_start: 2500,
            trim_end: 7500,
            one_shot: false,
            slices: 8,
            transient_slices: false,
            beat_slices: false,
            beat_bpm_tenths: 1200,
            beat_division: 1,
            beat_tempo_set: false,
        };
        let zones = build_zones(&SamplerSource::Audio {
            path: file,
            root: 127,
            looped: true,
            edit,
        })
        .unwrap();
        assert_eq!(zones.len(), 8);
        for (i, z) in zones.iter().enumerate() {
            assert_eq!((z.start, z.end), (1200 + 300 * i, 1500 + 300 * i));
            assert_eq!(
                (z.key_low, z.key_high, z.root_key),
                (120 + i as u8, 120 + i as u8, 120 + i as u8)
            );
            assert!(!z.pitch_track);
            assert_eq!(z.loop_mode, LoopMode::OneShot);
        }
        let mut sampler = prowave_engine::sampler::Sampler::new(
            zones,
            48_000.,
            prowave_engine::sampler::defaults(),
        );
        sampler.note_on(119, 127);
        assert_eq!(sampler.active_voices(), 0);
        sampler.note_on(124, 127);
        assert_eq!(sampler.active_voices(), 1);
        let (l, r) = sampler.render();
        assert!(l.is_finite() && r.is_finite());
        for _ in 0..310 {
            sampler.render();
        }
        assert_eq!(sampler.active_voices(), 0);
    }

    #[test]
    fn transient_slicing_uses_detected_attacks_and_real_note_playback() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("attacks.wav");
        // Synthetic uneven stereo-independent events: no copyrighted musical material.
        let mut bytes = wav(14_400, 0.);
        for attack in [2400, 6600, 10_200] {
            for i in attack..attack + 300 {
                bytes[44 + i * 4..48 + i * 4].copy_from_slice(&0.7f32.to_le_bytes());
            }
        }
        std::fs::write(&file, bytes).unwrap();
        let source = SamplerSource::Audio {
            path: file,
            root: 48,
            looped: false,
            edit: AudioEdit {
                transient_slices: true,
                slices: 8,
                ..Default::default()
            },
        };
        let zones = build_zones(&source).unwrap();
        assert_eq!(zones.len(), 4, "maximum count does not invent transients");
        assert_eq!(
            zones.iter().map(|z| z.start).collect::<Vec<_>>(),
            vec![0, 2400, 6600, 10_200]
        );
        assert_eq!(zones.last().unwrap().end, 14_400);
        let mut sampler = prowave_engine::sampler::Sampler::new(
            zones,
            48_000.,
            prowave_engine::sampler::defaults(),
        );
        sampler.note_on(49, 127);
        let peak = (0..100)
            .map(|_| {
                let (l, r) = sampler.render();
                l.abs().max(r.abs())
            })
            .fold(0., f32::max);
        assert!(peak > 0.01, "the mapped attack key really plays audio");
        let equal = transient_boundaries(
            &SampleData::new(vec![[0.25, 0.25]; 5000], 48_000),
            0,
            5000,
            4,
        );
        assert_eq!(
            equal,
            vec![0, 1250, 2500, 3750, 5000],
            "steady samples use equal divisions"
        );
    }

    #[test]
    fn beat_slicer_maps_exact_trimmed_grid_and_plays_one_shot_keys() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("beat-grid.wav");
        std::fs::write(&file, wav(96_000, 0.5)).unwrap();
        let edit = AudioEdit {
            trim_start: 2500,
            trim_end: 7500,
            slices: 8,
            beat_slices: true,
            beat_bpm_tenths: 1200,
            beat_division: 2,
            ..Default::default()
        };
        let zones = build_zones(&SamplerSource::Audio {
            path: file.clone(),
            root: 48,
            looped: false,
            edit,
        })
        .unwrap();
        assert_eq!(zones.len(), 4);
        for (i, z) in zones.iter().enumerate() {
            assert_eq!((z.start, z.end), (24_000 + i * 12_000, 36_000 + i * 12_000));
            assert_eq!(
                (z.key_low, z.key_high, z.root_key),
                (48 + i as u8, 48 + i as u8, 48 + i as u8)
            );
            assert!(!z.pitch_track);
            assert_eq!(z.loop_mode, LoopMode::OneShot);
        }
        let mut sampler = prowave_engine::sampler::Sampler::new(
            zones,
            48_000.,
            prowave_engine::sampler::defaults(),
        );
        sampler.note_on(52, 127);
        assert_eq!(sampler.active_voices(), 0);
        sampler.note_on(49, 127);
        for _ in 0..10 {
            sampler.render();
        }
        sampler.note_off(49);
        let (l, r) = sampler.render();
        assert!(l.abs() + r.abs() > 0.01);
        for _ in 0..12_100 {
            sampler.render();
        }
        assert_eq!(sampler.active_voices(), 0);
        let short = build_zones(&SamplerSource::Audio {
            path: file,
            root: 48,
            looped: false,
            edit: AudioEdit { slices: 2, ..edit },
        })
        .unwrap();
        assert_eq!(short.len(), 2);
        assert_eq!(
            short.last().unwrap().end,
            48_000,
            "unmapped tail is not merged"
        );
        let grid = beat_boundaries(
            44_100,
            123,
            500_000,
            32,
            AudioEdit {
                beat_slices: true,
                slices: 32,
                beat_bpm_tenths: 1234,
                beat_division: 4,
                ..Default::default()
            },
        );
        assert_eq!(grid.len(), 33);
        for (i, &frame) in grid.iter().enumerate() {
            assert_eq!(
                frame,
                123 + (i as f64 * 44_100.0 * 60.0 / 123.4 / 4.0).round() as usize
            );
        }
    }

    #[test]
    fn short_beat_grid_keeps_high_valid_root_and_reuses_decoded_sample_for_edits() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("short.wav");
        std::fs::write(&file, wav(33_600, 0.5)).unwrap();
        let edit = AudioEdit {
            beat_slices: true,
            slices: 32,
            beat_bpm_tenths: 1200,
            beat_division: 1,
            ..Default::default()
        };
        let first = build_zones(&SamplerSource::Audio {
            path: file.clone(),
            root: 126,
            looped: false,
            edit,
        })
        .unwrap();
        assert_eq!(
            first.iter().map(|z| z.key_low).collect::<Vec<_>>(),
            vec![126, 127]
        );
        let layout = beat_layout(audio_info(&file).unwrap(), 126, edit).unwrap();
        assert_eq!(
            (layout.count, layout.first_key, layout.last_key),
            (2, 126, 127)
        );
        assert!((layout.mapped_seconds - 0.7).abs() < 1e-5);
        let next = AudioEdit {
            beat_division: 4,
            trim_end: 5000,
            ..edit
        };
        let second = build_zones(&SamplerSource::Audio {
            path: file.clone(),
            root: 126,
            looped: false,
            edit: next,
        })
        .unwrap();
        let layout = beat_layout(audio_info(&file).unwrap(), 126, next).unwrap();
        assert_eq!(second.len(), 3);
        assert_eq!((layout.first_key, layout.last_key), (125, 127));
        assert_eq!(
            (second[0].key_low, second.last().unwrap().key_high),
            (125, 127)
        );
        assert!(
            Arc::ptr_eq(&first[0].sample, &second[0].sample),
            "tempo/trim edits reuse the active decoded audio"
        );
        assert!((layout.trimmed_seconds - 0.35).abs() < 1e-5);
    }

    #[test]
    fn explicit_caf_tempo_is_accepted_once_and_never_guessed_or_overwrites_manual() {
        // Minimal CAF headers and original synthetic metadata, no protected recording.
        fn chunk(kind: &[u8; 4], body: &[u8], out: &mut Vec<u8>) {
            out.extend_from_slice(kind);
            out.extend_from_slice(&(body.len() as i64).to_be_bytes());
            out.extend_from_slice(body);
        }
        let mut bytes = b"caff".to_vec();
        bytes.extend_from_slice(&[0, 1, 0, 0]);
        let mut desc = 48_000f64.to_be_bytes().to_vec();
        desc.extend_from_slice(b"lpcm");
        for n in [0u32, 4, 1, 2, 16] {
            desc.extend_from_slice(&n.to_be_bytes());
        }
        chunk(b"desc", &desc, &mut bytes);
        let mut meta = vec![
            0x29, 0x81, 0x92, 0x73, 0xb5, 0xbf, 0x4a, 0xef, 0xb7, 0x8d, 0x62, 0xd1, 0xef, 0x90,
            0xbb, 0x2c,
        ];
        meta.extend_from_slice(&1u32.to_be_bytes());
        meta.extend_from_slice(b"beat count\0");
        meta.extend_from_slice(b"4\0");
        chunk(b"uuid", &meta, &mut bytes);
        // Four beats in 1.875 seconds at 48 kHz = 128 BPM.
        chunk(b"data", &vec![0; 4 + 4 * 90_000], &mut bytes);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("tagged.caf");
        std::fs::write(&file, bytes).unwrap();
        let tempo = tagged_tempo(&file);
        assert_eq!(tempo, Some(1280));
        let unknown = dir.path().join("120bpm.wav");
        std::fs::write(&unknown, wav(4800, 0.5)).unwrap();
        assert_eq!(tagged_tempo(&unknown), None);
        let mut edit = AudioEdit {
            beat_slices: true,
            slices: 8,
            ..Default::default()
        };
        assert!(edit.use_tagged_tempo_if_unset(tempo));
        assert_eq!(edit.beat_bpm_tenths, 1280);
        edit.beat_bpm_tenths = 1111;
        assert!(!edit.use_tagged_tempo_if_unset(tempo));
        assert_eq!(edit.beat_bpm_tenths, 1111);
    }

    #[test]
    fn quick_sampler_gate_keeps_the_expected_octave_pitch_ratio() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ramp.wav");
        let mut bytes = wav(4800, 0.);
        for i in 0..4800 {
            let value = i as f32 / 4800. * 0.8;
            bytes[44 + i * 4..48 + i * 4].copy_from_slice(&value.to_le_bytes());
        }
        std::fs::write(&file, bytes).unwrap();
        let zones = build_zones(&SamplerSource::Audio {
            path: file,
            root: 60,
            looped: false,
            edit: AudioEdit::default(),
        })
        .unwrap();
        let render = |key| {
            let mut s = prowave_engine::sampler::Sampler::new(
                zones.clone(),
                48_000.,
                prowave_engine::sampler::defaults(),
            );
            s.note_on(key, 127);
            let mut last = 0.;
            for _ in 0..120 {
                last = s.render().0;
            }
            last
        };
        let root = render(60);
        let octave = render(72);
        assert!(
            root > 0.001 && (octave / root - 2.).abs() < 0.05,
            "actual sample speed ratio: {}",
            octave / root
        );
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
        let z = exs_zone(&exs_zone_literal(), Some(&group), sample.clone());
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
        let o = exs_zone(&odd, None, sample.clone());
        assert_eq!(o.loop_mode, LoopMode::OneShot);
        assert_eq!((o.start, o.end), (0, 1000));
        assert_eq!((o.group, o.off_by), (0, 0));
        let mut tail = exs_zone_literal();
        tail.loop_play_to_end_on_release = true;
        assert_eq!(exs_zone(&tail, None, sample).loop_mode, LoopMode::Sustain);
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

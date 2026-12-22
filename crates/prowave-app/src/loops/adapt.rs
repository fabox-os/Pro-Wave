//! How a loop is changed to fit the project, and the changed copy of its sound: stretched so
//! that its beats fall on the project's (at every tempo the project has along the loop), and
//! moved to the project's key, without changing its pitch with the tempo.
use crate::apple_loops::LoopTags;
use prowave_engine::{AudioFile, FlexMode, WarpPoint};
use prowave_stretch::{shift_pitch, stretch, tideway_stretch, TidewaySettings};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// A loop is not stretched to more than four times its length or less than a quarter of it.
pub(super) const RATIO_RANGE: std::ops::RangeInclusive<f64> = 0.25..=4.0;
/// The furthest a loop is moved in pitch (the Region Inspector's transpose included).
pub(super) const MAX_SEMITONES: i32 = 36;

/// What a loop needs to fit the project.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// New length over old: above one plays slower.
    pub time_ratio: f64,
    pub semitones: i32,
    /// Percussion keeps its attacks with the overlap-add method; the rest keeps its chords
    /// cleaner with the phase vocoder.
    pub percussive: bool,
}

impl Plan {
    pub const UNCHANGED: Plan = Plan {
        time_ratio: 1.0,
        semitones: 0,
        percussive: false,
    };

    pub fn changes(&self) -> bool {
        (self.time_ratio - 1.0).abs() > 0.000_5 || self.semitones != 0
    }
}

/// The pitch class of a note name such as "F#" or "Bb".
fn pitch_class(name: &str) -> Option<i32> {
    let mut chars = name.chars();
    let natural = match chars.next()?.to_ascii_uppercase() {
        'C' => 0i32,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let accidental = match chars.next() {
        None => 0,
        Some('#') => 1,
        Some('b') => -1,
        Some(_) => return None,
    };
    Some((natural + accidental).rem_euclid(12))
}

/// The key a loop was recorded in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LoopKey {
    /// Pitch class of the root, 0 (C) to 11 (B).
    pub root: u8,
    pub minor: bool,
}

impl LoopKey {
    /// The key the tags name; none for drums and percussion, which are never moved.
    pub fn from_tags(tags: &LoopTags) -> Option<Self> {
        if is_percussive(tags) {
            return None;
        }
        Some(Self {
            root: pitch_class(&tags.key)? as u8,
            minor: tags.key_type == "minor",
        })
    }

    /// The semitones that bring this key to the project's.
    pub fn shift_to(self, project_key: &str) -> i32 {
        shift(i32::from(self.root), self.minor, project_key)
    }
}

/// Whether the tags name drums or percussion.
pub fn is_percussive(tags: &LoopTags) -> bool {
    let category = tags.category.to_lowercase();
    category.contains("drum") || category.contains("percussion")
}

/// The semitones (the short way round) that bring a loop in `key` (of the kind `key_type`) to
/// the key signature of the project: a minor loop in a major project goes to the relative
/// minor, so that it uses the project's notes.
pub fn semitones(key: &str, key_type: &str, project_key: &str) -> i32 {
    pitch_class(key).map_or(0, |root| shift(root, key_type == "minor", project_key))
}

fn shift(root: i32, minor: bool, project_key: &str) -> i32 {
    let Some(&(_, fifths)) = crate::score::KEYS.iter().find(|(k, _)| *k == project_key) else {
        return 0;
    };
    let loop_major = if minor { root + 3 } else { root };
    let project_major = i32::from(fifths) * 7;
    (project_major - loop_major + 6).rem_euclid(12) - 6
}

/// What the loop with `tags` needs in a project at `bpm` in `project_key`. A file without
/// tags is left as it is.
pub fn plan(tags: Option<&LoopTags>, bpm: f32, project_key: &str) -> Plan {
    let Some(tags) = tags else {
        return Plan::UNCHANGED;
    };
    let time_ratio = tags
        .tempo
        .filter(|_| bpm > 0.0)
        .map(|own| f64::from(own) / f64::from(bpm))
        .filter(|r| RATIO_RANGE.contains(r))
        .unwrap_or(1.0);
    let percussive = is_percussive(tags);
    Plan {
        time_ratio,
        semitones: if percussive {
            0
        } else {
            semitones(&tags.key, &tags.key_type, project_key)
        },
        percussive,
    }
}

/// The sound of interleaved stereo `input` as `plan` changes it.
pub fn apply(input: &[f32], sample_rate: u32, plan: Plan) -> Result<Vec<f32>, String> {
    if plan.percussive {
        let mut out = stretch(input, 2, plan.time_ratio).map_err(|e| e.to_string())?;
        if plan.semitones != 0 {
            out = shift_pitch(&out, 2, f64::from(plan.semitones)).map_err(|e| e.to_string())?;
        }
        return Ok(out);
    }
    let settings = TidewaySettings {
        time_ratio: plan.time_ratio,
        pitch_ratio: 2f64.powf(f64::from(plan.semitones) / 12.0),
        keep_formants: false,
    };
    Ok(tideway_stretch(input, 2, sample_rate, settings))
}

/// What makes a loop fit a stretch of the project.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// (seconds of the loop, seconds of the copy), from (0, 0) to the loop's end, both
    /// rising. Empty: the time is not changed.
    pub map: Vec<(f64, f64)>,
    pub semitones: i32,
    pub percussive: bool,
}

impl Change {
    /// The one ratio of copy to loop time, when every stretch of the map has it.
    pub fn uniform_ratio(&self) -> Option<f64> {
        let Some(&(src, dst)) = self.map.last().filter(|(src, _)| *src > 0.0) else {
            return Some(1.0);
        };
        let ratio = dst / src;
        self.map
            .iter()
            .all(|&(s, d)| (d - s * ratio).abs() < 0.000_5)
            .then_some(ratio)
    }

    /// Whether the copy is the loop itself.
    pub fn is_identity(&self) -> bool {
        self.semitones == 0
            && self
                .uniform_ratio()
                .is_some_and(|r| (r - 1.0).abs() <= 0.000_5)
    }

    /// A number that changes with anything that changes the copy.
    pub fn hash_into(&self, hash: &mut impl Hasher) {
        // Rounded, so that the same tempo reached from another place is the same number.
        let round = |x: f64| (x * 1e5).round() as i64;
        match self.uniform_ratio() {
            Some(ratio) => round(ratio).hash(hash),
            None => {
                for &(src, dst) in &self.map {
                    (round(src), round(dst)).hash(hash);
                }
            }
        }
        self.semitones.hash(hash);
        self.percussive.hash(hash);
    }
}

/// The sound of interleaved stereo `input` as `change` changes it.
pub fn apply_change(input: &[f32], sample_rate: u32, change: &Change) -> Result<Vec<f32>, String> {
    let ratio = change.uniform_ratio();
    let plan = Plan {
        time_ratio: ratio.unwrap_or(1.0),
        semitones: change.semitones,
        percussive: change.percussive,
    };
    if ratio.is_some() {
        return if plan.changes() {
            apply(input, sample_rate, plan)
        } else {
            Ok(input.to_vec())
        };
    }
    // Several tempos along the loop: a marker at each change, then the pitch.
    let mut points: Vec<WarpPoint> = change
        .map
        .iter()
        .map(|&(src, dst)| WarpPoint { src, dst })
        .collect();
    // The warp ignores a marker on the very end, so the last one sits just before it.
    if let [.., before, last] = points[..] {
        let slope = (last.dst - before.dst) / (last.src - before.src).max(1e-9);
        let src = (last.src - 0.002).max(before.src);
        points.pop();
        points.push(WarpPoint {
            src,
            dst: last.dst - (last.src - src) * slope,
        });
    }
    let mode = if change.percussive {
        FlexMode::Slicing
    } else {
        FlexMode::Polyphonic
    };
    let out = prowave_engine::warp(input, sample_rate, &points, mode);
    if change.semitones == 0 {
        return Ok(out);
    }
    apply(
        &out,
        sample_rate,
        Plan {
            time_ratio: 1.0,
            ..plan
        },
    )
}

/// The file that plays `source` changed as `change` says: `source` itself, or a copy written
/// into `folder`. Decodes and renders, so call it off the UI thread.
pub fn render_change(source: &Path, change: &Change, folder: &Path) -> Result<PathBuf, String> {
    if change.is_identity() {
        return Ok(source.to_path_buf());
    }
    write_copy(
        source,
        folder,
        |hash| change.hash_into(hash),
        |input, rate| apply_change(input, rate, change),
    )
}

/// The name of the changed copy: the same source, unchanged since, and the same change give
/// the same name.
fn copy_name(
    source: &Path,
    what: impl FnOnce(&mut std::collections::hash_map::DefaultHasher),
) -> String {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hash);
    if let Ok(meta) = std::fs::metadata(source) {
        meta.len().hash(&mut hash);
        meta.modified().ok().hash(&mut hash);
    }
    what(&mut hash);
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("loop");
    let stem: String = stem.chars().take(60).collect();
    format!("{stem} {:08x}.wav", hash.finish() as u32)
}

/// Writes the copy of `source` that `make` gives, unless it is already there.
fn write_copy(
    source: &Path,
    folder: &Path,
    what: impl FnOnce(&mut std::collections::hash_map::DefaultHasher),
    make: impl FnOnce(&[f32], u32) -> Result<Vec<f32>, String>,
) -> Result<PathBuf, String> {
    let target = folder.join(copy_name(source, what));
    if target.is_file() || prowave_engine::memfs::get(&target).is_some() {
        return Ok(target);
    }
    let file = AudioFile::open(source).map_err(|e| e.to_string())?;
    let input = file.read_stereo().map_err(|e| e.to_string())?;
    let out = make(&input, file.sample_rate)?;
    // A browser has no files: the copy is held in memory.
    if cfg!(target_arch = "wasm32") {
        let bytes =
            prowave_engine::wav_bytes(&out, file.sample_rate).map_err(|e| e.to_string())?;
        prowave_engine::memfs::insert(&target, bytes);
        return Ok(target);
    }
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    // Two threads can make the same copy at once, so each writes a file of its own.
    static PARTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = PARTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let part = target.with_extension(format!("{n}.part"));
    prowave_engine::write_wav(&part, &out, file.sample_rate).map_err(|e| e.to_string())?;
    std::fs::rename(&part, &target).map_err(|e| e.to_string())?;
    Ok(target)
}

/// The file the project plays for `source`: itself, or a changed copy written into `folder`.
/// Decodes and renders, so call it off the UI thread.
pub fn render(source: &Path, plan: Plan, folder: &Path) -> Result<PathBuf, String> {
    if !plan.changes() {
        return Ok(source.to_path_buf());
    }
    let what = |hash: &mut std::collections::hash_map::DefaultHasher| {
        plan.time_ratio.to_bits().hash(hash);
        plan.semitones.hash(hash);
    };
    write_copy(source, folder, what, |input, rate| apply(input, rate, plan))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn tags(tempo: f32, key: &str, kind: &str, category: &str) -> LoopTags {
        LoopTags {
            tempo: Some(tempo),
            key: key.into(),
            key_type: kind.into(),
            category: category.into(),
            ..LoopTags::default()
        }
    }

    #[test]
    fn keys_move_the_short_way_and_minor_follows_the_relative_major() {
        assert_eq!(semitones("C", "major", "Cmaj"), 0);
        assert_eq!(semitones("A", "minor", "Cmaj"), 0);
        assert_eq!(semitones("C", "major", "Dmaj"), 2);
        assert_eq!(semitones("A", "minor", "Emin"), -5);
        assert_eq!(semitones("Bb", "major", "Cmaj"), 2);
        assert_eq!(semitones("F#", "major", "Cmaj"), -6);
        assert_eq!(semitones("", "major", "Dmaj"), 0);
    }

    #[test]
    fn a_tempo_change_inside_a_loop_moves_each_part_to_its_own_tempo() {
        let rate = 44_100u32;
        // Two seconds of a 220 Hz tone, the first second kept, the second twice as long.
        let tone: Vec<f32> = (0..rate * 2)
            .flat_map(|n| {
                let s = (std::f32::consts::TAU * 220.0 * n as f32 / rate as f32).sin() * 0.5;
                [s, s]
            })
            .collect();
        let change = Change {
            map: vec![(0.0, 0.0), (1.0, 1.0), (2.0, 3.0)],
            semitones: 0,
            percussive: false,
        };
        assert_eq!(change.uniform_ratio(), None);
        let out = apply_change(&tone, rate, &change).unwrap();
        let secs = out.len() as f64 / 2.0 / f64::from(rate);
        assert!((secs - 3.0).abs() < 0.02, "{secs}");
        // The pitch is kept in the stretched part too.
        let late = &out[(rate as usize * 2 * 2)..(rate as usize * 2 * 3 - 200)];
        let f = frequency(late, rate as f32);
        assert!((f - 220.0).abs() < 8.0, "{f} Hz");
        // One ratio all along is a plain stretch; nothing changed is the loop itself.
        let plain = Change {
            map: vec![(0.0, 0.0), (1.0, 2.0), (2.0, 4.0)],
            ..change.clone()
        };
        assert_eq!(plain.uniform_ratio(), Some(2.0));
        assert!(Change {
            map: Vec::new(),
            ..change
        }
        .is_identity());
    }

    #[test]
    fn a_plan_matches_tempo_and_key_but_never_transposes_drums() {
        let p = plan(Some(&tags(100.0, "C", "major", "Bass")), 125.0, "Dmaj");
        assert!((p.time_ratio - 0.8).abs() < 1e-9);
        assert_eq!(p.semitones, 2);
        let d = plan(Some(&tags(120.0, "C", "major", "Drums")), 120.0, "Dmaj");
        assert!(!d.changes());
        assert_eq!(plan(None, 90.0, "Dmaj"), Plan::UNCHANGED);
        let far = plan(Some(&tags(400.0, "", "", "Bass")), 30.0, "Cmaj");
        assert_eq!(far.time_ratio, 1.0, "a stretch this far is not made");
    }

    /// The frequency of a tone from its zero crossings.
    fn frequency(stereo: &[f32], rate: f32) -> f32 {
        let left: Vec<f32> = stereo.iter().step_by(2).copied().collect();
        let middle = &left[left.len() / 4..left.len() * 3 / 4];
        let crossings = middle
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        crossings as f32 * rate / middle.len() as f32
    }

    #[test]
    fn the_copy_has_the_new_length_and_pitch() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("tone.wav");
        let rate = 44_100;
        let tone: Vec<f32> = (0..rate * 2)
            .flat_map(|n| {
                let s = (std::f32::consts::TAU * 220.0 * n as f32 / rate as f32).sin() * 0.5;
                [s, s]
            })
            .collect();
        prowave_engine::write_wav(&source, &tone, rate).unwrap();
        for percussive in [false, true] {
            let plan = Plan {
                time_ratio: 1.25,
                semitones: 12,
                percussive,
            };
            let out = render(&source, plan, &dir.path().join(format!("{percussive}"))).unwrap();
            let file = AudioFile::open(&out).unwrap();
            assert!(
                (file.duration_secs() - 2.5).abs() < 0.02,
                "{}",
                file.duration_secs()
            );
            let f = frequency(&file.read_stereo().unwrap(), rate as f32);
            assert!((f - 440.0).abs() < 6.0, "{percussive}: {f} Hz");
        }
        assert_eq!(
            render(&source, Plan::UNCHANGED, dir.path()).unwrap(),
            source
        );
    }
}

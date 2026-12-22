//! How a loop is changed to fit the project, and the changed copy of its sound: stretched so
//! that its beats fall on the project's, and moved to the project's key.
use crate::apple_loops::LoopTags;
use prowave_engine::AudioFile;
use prowave_stretch::{shift_pitch, stretch, tideway_stretch, TidewaySettings};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// A loop is not stretched to more than four times its length or less than a quarter of it.
const RATIO_RANGE: std::ops::RangeInclusive<f64> = 0.25..=4.0;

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

/// The semitones (the short way round) that bring a loop in `key` (of the kind `key_type`) to
/// the key signature of the project: a minor loop in a major project goes to the relative
/// minor, so that it uses the project's notes.
pub fn semitones(key: &str, key_type: &str, project_key: &str) -> i32 {
    let Some(root) = pitch_class(key) else {
        return 0;
    };
    let Some(&(_, fifths)) = crate::score::KEYS.iter().find(|(k, _)| *k == project_key) else {
        return 0;
    };
    let loop_major = if key_type == "minor" { root + 3 } else { root };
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
    let category = tags.category.to_lowercase();
    let percussive = category.contains("drum") || category.contains("percussion");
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

/// The name of the changed copy: the same source, unchanged since, and the same plan give the
/// same name.
fn copy_name(source: &Path, plan: Plan) -> String {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hash);
    if let Ok(meta) = std::fs::metadata(source) {
        meta.len().hash(&mut hash);
        meta.modified().ok().hash(&mut hash);
    }
    plan.time_ratio.to_bits().hash(&mut hash);
    plan.semitones.hash(&mut hash);
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("loop");
    let stem: String = stem.chars().take(60).collect();
    format!("{stem} {:08x}.wav", hash.finish() as u32)
}

/// The file the project plays for `source`: itself, or a changed copy written into `folder`.
/// Decodes and renders, so call it off the UI thread.
pub fn render(source: &Path, plan: Plan, folder: &Path) -> Result<PathBuf, String> {
    if !plan.changes() {
        return Ok(source.to_path_buf());
    }
    let target = folder.join(copy_name(source, plan));
    if target.is_file() {
        return Ok(target);
    }
    let file = AudioFile::open(source).map_err(|e| e.to_string())?;
    let input = file.read_stereo().map_err(|e| e.to_string())?;
    let out = apply(&input, file.sample_rate, plan)?;
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let part = target.with_extension("part");
    prowave_engine::write_wav(&part, &out, file.sample_rate).map_err(|e| e.to_string())?;
    std::fs::rename(&part, &target).map_err(|e| e.to_string())?;
    Ok(target)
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

//! MIDI Transform (Logic Pro: Functions > Transform > MIDI Transform): changes the notes of a
//! region that meet some conditions in one go. The conditions say which notes (a range of
//! pitches, velocities and lengths); the operations say what happens to them (pitch, velocity,
//! length and position each get one). The presets of the Piano Roll's Functions menu
//! (Transpose, Fixed Velocity, Legato, Humanize) are sets of these.
use crate::model::Note;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Notes sorted into the same chord start within this many beats of each other.
const SAME_START: f32 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PitchOp {
    Keep,
    /// Semitones up (or down).
    Add(i8),
    Set(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum VelocityOp {
    Keep,
    Add(i16),
    Set(u8),
    /// Percent of the velocity it has (10 - 400).
    Scale(u16),
    /// Up to this much louder or softer, a different amount for each note.
    Randomize(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum LengthOp {
    Keep,
    /// Beats.
    Set(f32),
    /// Percent of the length it has (10 - 400).
    Scale(u16),
    /// Held until the next note starts (or, for the last, as it is).
    Legato,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PositionOp {
    Keep,
    /// Beats later (or earlier); notes do not go before the start of the region.
    Shift(f32),
    /// Pulled to the nearest line of a grid of this many beats, by this percent of the way.
    Quantize {
        grid: f32,
        strength: u8,
    },
    /// Up to this many beats early or late, a different amount for each note.
    Randomize(f32),
}

/// Which notes, and what is done to them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    /// Lowest and highest pitch that match.
    pub pitch: (u8, u8),
    pub velocity: (u8, u8),
    /// Shortest and longest length that match, in beats.
    pub length: (f32, f32),
    pub pitch_op: PitchOp,
    pub velocity_op: VelocityOp,
    pub length_op: LengthOp,
    pub position_op: PositionOp,
}

impl Default for Transform {
    /// Every note, and nothing done to it.
    fn default() -> Self {
        Self {
            pitch: (0, 127),
            velocity: (1, 127),
            length: (0.0, f32::MAX),
            pitch_op: PitchOp::Keep,
            velocity_op: VelocityOp::Keep,
            length_op: LengthOp::Keep,
            position_op: PositionOp::Keep,
        }
    }
}

/// The ready-made transforms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Transpose,
    FixedVelocity,
    Legato,
    Humanize,
    Quantize,
}

impl Preset {
    pub const ALL: [Preset; 5] = [
        Self::Transpose,
        Self::FixedVelocity,
        Self::Legato,
        Self::Humanize,
        Self::Quantize,
    ];

    pub fn transform(self) -> Transform {
        let base = Transform::default();
        match self {
            Self::Transpose => Transform {
                pitch_op: PitchOp::Add(12),
                ..base
            },
            Self::FixedVelocity => Transform {
                velocity_op: VelocityOp::Set(100),
                ..base
            },
            Self::Legato => Transform {
                length_op: LengthOp::Legato,
                ..base
            },
            Self::Humanize => Transform {
                velocity_op: VelocityOp::Randomize(8),
                position_op: PositionOp::Randomize(0.03),
                ..base
            },
            Self::Quantize => Transform {
                position_op: PositionOp::Quantize {
                    grid: 0.25,
                    strength: 100,
                },
                ..base
            },
        }
    }
}

impl Transform {
    /// Whether `n` meets the conditions.
    pub fn matches(&self, n: &Note) -> bool {
        (self.pitch.0..=self.pitch.1).contains(&n.pitch)
            && (self.velocity.0..=self.velocity.1).contains(&n.vel)
            && n.len >= self.length.0
            && n.len <= self.length.1
    }
}

const MAX_PRESETS: usize = 128;
const MAX_PRESET_BYTES: u64 = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UserPreset {
    pub name: String,
    pub transform: Transform,
}

/// The preset file is a local application preference, never a project payload. Only bounded,
/// finite values representable in the real Transform editor may cross its disk boundary.
fn valid_transform(t: Transform) -> bool {
    let in_range = |v: f32, lo: f32, hi: f32| v.is_finite() && (lo..=hi).contains(&v);
    t.pitch.0 <= t.pitch.1
        && t.pitch.1 <= 127
        && t.velocity.0 >= 1
        && t.velocity.0 <= t.velocity.1
        && t.velocity.1 <= 127
        && in_range(t.length.0, 0.0, 64.0)
        && (in_range(t.length.1, t.length.0, 64.0) || t.length.1 == f32::MAX)
        && match t.pitch_op {
            PitchOp::Keep => true,
            PitchOp::Add(v) => (-48..=48).contains(&v),
            PitchOp::Set(v) => v <= 127,
        }
        && match t.velocity_op {
            VelocityOp::Keep => true,
            VelocityOp::Add(v) => (-127..=127).contains(&v),
            VelocityOp::Set(v) => (1..=127).contains(&v),
            VelocityOp::Scale(v) => (10..=400).contains(&v),
            VelocityOp::Randomize(v) => v <= 127,
        }
        && match t.length_op {
            LengthOp::Keep | LengthOp::Legato => true,
            LengthOp::Set(v) => in_range(v, 0.01, 64.0),
            LengthOp::Scale(v) => (10..=400).contains(&v),
        }
        && match t.position_op {
            PositionOp::Keep => true,
            PositionOp::Shift(v) => in_range(v, -64.0, 64.0),
            PositionOp::Quantize { grid, strength } => in_range(grid, 0.01, 4.0) && strength <= 100,
            PositionOp::Randomize(v) => in_range(v, 0.0, 1.0),
        }
}

pub(crate) fn valid_preset_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty() && name.chars().count() <= 64 && !name.chars().any(char::is_control)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PresetDoc {
    version: u8,
    presets: Vec<UserPreset>,
}

fn read_presets(path: &Path) -> Result<Vec<UserPreset>, String> {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_PRESET_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_PRESET_BYTES {
        return Err("preset file too large".into());
    }
    let doc: PresetDoc = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if doc.version != 1 || doc.presets.len() > MAX_PRESETS {
        return Err("unsupported preset file".into());
    }
    let mut names = std::collections::HashSet::new();
    for p in &doc.presets {
        if !valid_preset_name(&p.name)
            || p.name != p.name.trim()
            || !names.insert(&p.name)
            || !valid_transform(p.transform)
        {
            return Err("invalid custom preset".into());
        }
    }
    Ok(doc.presets)
}

#[derive(Default)]
pub(crate) struct PresetStore {
    pub presets: Vec<UserPreset>,
    path: Option<PathBuf>,
    pub error: Option<String>,
}

impl PresetStore {
    pub fn load() -> Self {
        Self::from_file(
            crate::recent_files::config_dir()
                .filter(|_| !cfg!(test))
                .map(|d| d.join("midi-transform-presets.json")),
        )
    }

    pub fn from_file(path: Option<PathBuf>) -> Self {
        let mut s = Self {
            path,
            ..Self::default()
        };
        if let Some(path) = &s.path {
            match read_presets(path) {
                Ok(entries) => s.presets = entries,
                Err(e) => s.error = Some(e),
            }
        }
        s
    }

    pub fn reload(&mut self) {
        if self.path.is_some() {
            *self = Self::from_file(self.path.clone());
        }
    }

    /// Commit a replacement list only after the new file is fully written. Refuse to overwrite
    /// malformed files or edits made by a different ProWave window since this store opened.
    fn commit(&mut self, next: Vec<UserPreset>) -> Result<(), String> {
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        if let Some(path) = &self.path {
            if read_presets(path)? != self.presets {
                return Err("preset file changed; reopen the window".into());
            }
            let parent = path.parent().ok_or("invalid config path")?;
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            let bytes = serde_json::to_vec_pretty(&PresetDoc {
                version: 1,
                presets: next.clone(),
            })
            .map_err(|e| e.to_string())?;
            if bytes.len() as u64 > MAX_PRESET_BYTES {
                return Err("preset file too large".into());
            }
            let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
            temp.write_all(&bytes).map_err(|e| e.to_string())?;
            temp.as_file().sync_all().map_err(|e| e.to_string())?;
            temp.persist(path).map_err(|e| e.error.to_string())?;
        } else if !cfg!(test) {
            return Err("no local preferences folder".into());
        }
        self.presets = next;
        Ok(())
    }

    pub fn save(&mut self, name: &str, transform: Transform, replace: bool) -> Result<(), String> {
        let name = name.trim();
        if !valid_preset_name(name) || !valid_transform(transform) {
            return Err("invalid custom preset".into());
        }
        let mut next = self.presets.clone();
        if let Some(old) = next.iter_mut().find(|p| p.name == name) {
            if !replace {
                return Err("preset name already exists".into());
            }
            old.transform = transform;
        } else {
            if next.len() >= MAX_PRESETS {
                return Err("custom preset limit reached".into());
            }
            next.push(UserPreset {
                name: name.into(),
                transform,
            });
        }
        self.commit(next)
    }

    pub fn delete(&mut self, name: &str) -> Result<(), String> {
        let mut next = self.presets.clone();
        next.retain(|p| p.name != name);
        if next.len() == self.presets.len() {
            return Err("preset not found".into());
        }
        self.commit(next)
    }
}

/// A number from -1 to 1 for note `index`, the same every time for the same `seed`.
fn noise(seed: u32, index: usize, salt: u32) -> f32 {
    let mut x =
        u64::from(seed) ^ (index as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ u64::from(salt);
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^= x >> 33;
    (x >> 40) as f32 / 16_777_216.0 * 2.0 - 1.0
}

/// Applies `t` to the notes at `which` (all of them when `None`) that meet its conditions.
/// Returns how many were changed. `region_len` (beats) is where notes are kept inside.
pub fn apply(
    t: &Transform,
    notes: &mut [Note],
    which: Option<&[usize]>,
    region_len: f32,
    seed: u32,
) -> usize {
    let chosen: Vec<usize> = match which {
        Some(w) => w.iter().copied().filter(|i| *i < notes.len()).collect(),
        None => (0..notes.len()).collect(),
    };
    // For legato: every note start in the region, in order.
    let mut starts: Vec<f32> = notes.iter().map(|n| n.start).collect();
    starts.sort_by(f32::total_cmp);
    starts.dedup_by(|a, b| (*a - *b).abs() < SAME_START);
    let mut changed = 0;
    for i in chosen {
        let before = notes[i];
        if !t.matches(&before) {
            continue;
        }
        let mut n = before;
        n.pitch = match t.pitch_op {
            PitchOp::Keep => n.pitch,
            PitchOp::Add(d) => (i16::from(n.pitch) + i16::from(d)).clamp(0, 127) as u8,
            PitchOp::Set(p) => p.min(127),
        };
        n.vel = match t.velocity_op {
            VelocityOp::Keep => n.vel,
            VelocityOp::Add(d) => (i32::from(n.vel) + i32::from(d)).clamp(1, 127) as u8,
            VelocityOp::Set(v) => v.clamp(1, 127),
            VelocityOp::Scale(pct) => (f32::from(n.vel) * f32::from(pct.clamp(10, 400)) / 100.0)
                .round()
                .clamp(1.0, 127.0) as u8,
            VelocityOp::Randomize(amount) => (f32::from(n.vel)
                + noise(seed, i, 1) * f32::from(amount))
            .round()
            .clamp(1.0, 127.0) as u8,
        };
        // Position first, then length (legato looks at where the note now starts).
        n.start = match t.position_op {
            PositionOp::Keep => n.start,
            PositionOp::Shift(d) => n.start + if d.is_finite() { d } else { 0.0 },
            PositionOp::Quantize { grid, strength } => {
                if grid.is_finite() && grid > 1e-4 {
                    let target = (n.start / grid).round() * grid;
                    n.start + (target - n.start) * f32::from(strength.min(100)) / 100.0
                } else {
                    n.start
                }
            }
            PositionOp::Randomize(amount) => {
                n.start + noise(seed, i, 2) * if amount.is_finite() { amount } else { 0.0 }
            }
        }
        .clamp(0.0, region_len.max(0.0));
        n.len = match t.length_op {
            LengthOp::Keep => n.len,
            LengthOp::Set(l) => {
                if l.is_finite() {
                    l.max(1.0 / 960.0)
                } else {
                    n.len
                }
            }
            LengthOp::Scale(pct) => {
                (n.len * f32::from(pct.clamp(10, 400)) / 100.0).max(1.0 / 960.0)
            }
            LengthOp::Legato => {
                match starts
                    .iter()
                    .find(|s| **s > n.start + SAME_START)
                    .map(|s| s - n.start)
                {
                    Some(gap) => gap,
                    None => n.len,
                }
            }
        };
        if n != before {
            notes[i] = n;
            changed += 1;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_presets_persist_exact_transform_replace_and_delete() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("midi-transform-presets.json");
        let transform = Transform {
            pitch: (41, 90),
            velocity: (10, 112),
            length: (0.25, 4.0),
            pitch_op: PitchOp::Add(-7),
            velocity_op: VelocityOp::Randomize(13),
            length_op: LengthOp::Scale(75),
            position_op: PositionOp::Quantize {
                grid: 0.125,
                strength: 85,
            },
        };
        let mut store = PresetStore::from_file(Some(path.clone()));
        store.save("  Ritmo  ", transform, false).unwrap();
        assert_eq!(store.presets[0].name, "Ritmo");
        assert_eq!(store.presets[0].transform, transform);
        assert!(store.save("Ritmo", Transform::default(), false).is_err());
        let mut reloaded = PresetStore::from_file(Some(path.clone()));
        assert_eq!(reloaded.presets, store.presets);
        reloaded.save("Ritmo", Transform::default(), true).unwrap();
        let mut again = PresetStore::from_file(Some(path.clone()));
        assert_eq!(again.presets[0].transform, Transform::default());
        assert!(
            store.delete("Ritmo").is_err(),
            "stale store cannot clobber new file"
        );
        again.delete("Ritmo").unwrap();
        assert!(PresetStore::from_file(Some(path)).presets.is_empty());
    }

    #[test]
    fn malformed_or_oversized_custom_preset_file_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("presets.json");
        for bytes in [
            b"{broken json".to_vec(),
            vec![b' '; MAX_PRESET_BYTES as usize + 1],
        ] {
            std::fs::write(&path, &bytes).unwrap();
            let mut store = PresetStore::from_file(Some(path.clone()));
            assert!(store.error.is_some());
            assert!(store.save("New", Transform::default(), false).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
    }

    #[test]
    fn custom_presets_reject_duplicate_invalid_and_too_many_entries() {
        let mut store = PresetStore::default();
        let mut bad = Transform {
            position_op: PositionOp::Shift(f32::NAN),
            ..Transform::default()
        };
        assert!(store.save("Bad", bad, false).is_err());
        bad.position_op = PositionOp::Shift(99.0);
        assert!(store.save("Bad", bad, false).is_err());
        assert!(store.save("  ", Transform::default(), false).is_err());
        assert!(store.save("a\nb", Transform::default(), false).is_err());
        for i in 0..MAX_PRESETS {
            store
                .save(&format!("Preset {i}"), Transform::default(), false)
                .unwrap();
        }
        assert!(store
            .save("One too many", Transform::default(), false)
            .is_err());
        assert_eq!(store.presets.len(), MAX_PRESETS);
    }

    fn n(start: f32, len: f32, pitch: u8, vel: u8) -> Note {
        Note {
            start,
            len,
            pitch,
            vel,
        }
    }

    fn song() -> Vec<Note> {
        vec![
            n(0.0, 0.5, 60, 100),
            n(1.0, 0.5, 64, 80),
            n(1.0, 0.5, 67, 80),
            n(3.0, 0.25, 72, 40),
        ]
    }

    #[test]
    fn conditions_pick_the_notes() {
        let t = Transform {
            pitch: (62, 70),
            ..Transform::default()
        };
        let hits: Vec<bool> = song().iter().map(|x| t.matches(x)).collect();
        assert_eq!(hits, [false, true, true, false]);
        let t = Transform {
            velocity: (50, 90),
            length: (0.4, 1.0),
            ..Transform::default()
        };
        let hits: Vec<bool> = song().iter().map(|x| t.matches(x)).collect();
        assert_eq!(hits, [false, true, true, false]);
        assert!(Transform::default().matches(&n(0.0, 99.0, 0, 1)));
    }

    #[test]
    fn pitch_velocity_and_length_operations() {
        let mut notes = song();
        let changed = apply(&Preset::Transpose.transform(), &mut notes, None, 8.0, 1);
        assert_eq!(changed, 4);
        assert_eq!(
            notes.iter().map(|x| x.pitch).collect::<Vec<_>>(),
            [72, 76, 79, 84]
        );
        // Only the notes that match, and only the ones asked for.
        let mut notes = song();
        let t = Transform {
            pitch: (0, 65),
            pitch_op: PitchOp::Set(10),
            ..Transform::default()
        };
        assert_eq!(apply(&t, &mut notes, Some(&[0, 1, 3, 99]), 8.0, 1), 2);
        assert_eq!(
            notes.iter().map(|x| x.pitch).collect::<Vec<_>>(),
            [10, 10, 67, 72]
        );
        // The top and bottom of the range stop.
        let mut notes = vec![n(0.0, 1.0, 125, 120), n(1.0, 1.0, 2, 3)];
        let t = Transform {
            pitch_op: PitchOp::Add(12),
            velocity_op: VelocityOp::Add(30),
            ..Transform::default()
        };
        apply(&t, &mut notes, None, 8.0, 1);
        assert_eq!(
            (notes[0].pitch, notes[0].vel, notes[1].pitch),
            (127, 127, 14)
        );
        let mut notes = song();
        apply(&Preset::FixedVelocity.transform(), &mut notes, None, 8.0, 1);
        assert!(notes.iter().all(|x| x.vel == 100));
        let mut notes = song();
        let t = Transform {
            velocity_op: VelocityOp::Scale(50),
            length_op: LengthOp::Scale(200),
            ..Transform::default()
        };
        apply(&t, &mut notes, None, 8.0, 1);
        assert_eq!((notes[0].vel, notes[0].len), (50, 1.0));
        let mut notes = song();
        let t = Transform {
            length_op: LengthOp::Set(2.0),
            ..Transform::default()
        };
        apply(&t, &mut notes, None, 8.0, 1);
        assert!(notes.iter().all(|x| x.len == 2.0));
        // Nothing to do: nothing is counted.
        assert_eq!(apply(&Transform::default(), &mut song(), None, 8.0, 1), 0);
    }

    #[test]
    fn legato_holds_each_note_until_the_next_one_starts() {
        let mut notes = song();
        apply(&Preset::Legato.transform(), &mut notes, None, 8.0, 1);
        // The note at 0 reaches the chord at 1; the chord reaches the note at 3; the last
        // note has nothing after it.
        assert_eq!(
            notes.iter().map(|x| x.len).collect::<Vec<_>>(),
            [1.0, 2.0, 2.0, 0.25]
        );
    }

    #[test]
    fn position_operations_keep_notes_inside_the_region() {
        let mut notes = vec![
            n(0.1, 0.5, 60, 90),
            n(1.37, 0.5, 60, 90),
            n(7.9, 0.5, 60, 90),
        ];
        let t = Transform {
            position_op: PositionOp::Quantize {
                grid: 0.25,
                strength: 100,
            },
            ..Transform::default()
        };
        apply(&t, &mut notes, None, 8.0, 1);
        assert_eq!(
            notes.iter().map(|x| x.start).collect::<Vec<_>>(),
            [0.0, 1.25, 8.0]
        );
        let mut notes = vec![n(1.0, 1.0, 60, 90)];
        let half = Transform {
            position_op: PositionOp::Quantize {
                grid: 1.0,
                strength: 50,
            },
            ..Transform::default()
        };
        notes[0].start = 1.4;
        apply(&half, &mut notes, None, 8.0, 1);
        assert!((notes[0].start - 1.2).abs() < 1e-6);
        let mut notes = vec![n(0.2, 1.0, 60, 90), n(7.9, 1.0, 60, 90)];
        let shift = Transform {
            position_op: PositionOp::Shift(-0.5),
            ..Transform::default()
        };
        apply(&shift, &mut notes, None, 8.0, 1);
        assert_eq!(notes[0].start, 0.0, "not before the start");
        let shift = Transform {
            position_op: PositionOp::Shift(5.0),
            ..Transform::default()
        };
        apply(&shift, &mut notes, None, 8.0, 1);
        assert_eq!(notes[1].start, 8.0, "not past the end");
        // Wild numbers do nothing wild.
        for op in [
            PositionOp::Shift(f32::NAN),
            PositionOp::Quantize {
                grid: 0.0,
                strength: 255,
            },
            PositionOp::Quantize {
                grid: f32::NAN,
                strength: 5,
            },
            PositionOp::Randomize(f32::INFINITY),
        ] {
            let mut notes = song();
            apply(
                &Transform {
                    position_op: op,
                    ..Transform::default()
                },
                &mut notes,
                None,
                8.0,
                1,
            );
            assert!(
                notes.iter().all(|x| x.start.is_finite() && x.start >= 0.0),
                "{op:?}"
            );
        }
    }

    #[test]
    fn humanize_is_random_but_the_same_every_time_and_within_its_limits() {
        let notes: Vec<Note> = (0..50).map(|i| n(i as f32 + 1.0, 0.5, 60, 90)).collect();
        let t = Preset::Humanize.transform();
        let mut a = notes.clone();
        apply(&t, &mut a, None, 100.0, 5);
        let mut b = notes.clone();
        apply(&t, &mut b, None, 100.0, 5);
        assert_eq!(a, b);
        let mut c = notes.clone();
        apply(&t, &mut c, None, 100.0, 6);
        assert_ne!(a, c, "another seed, another take");
        assert!(a.iter().all(|x| (82..=98).contains(&x.vel)));
        assert!(a
            .iter()
            .zip(&notes)
            .all(|(x, y)| (x.start - y.start).abs() <= 0.03 + 1e-6));
        assert!(
            a.iter().any(|x| x.vel != 90) && a.iter().zip(&notes).any(|(x, y)| x.start != y.start)
        );
    }

    #[test]
    fn the_presets_are_all_there() {
        for p in Preset::ALL {
            let t = p.transform();
            assert_ne!(t, Transform::default(), "{p:?} does something");
            let mut notes = song();
            apply(&t, &mut notes, None, 8.0, 1);
        }
    }
}

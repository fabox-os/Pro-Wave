//! An editable Sampler instrument: its groups and zones, each zone naming its sample file. This
//! is what the zone editor changes and what a patch or project saves; the engine's zones are
//! built from it (`sampler_load`).

use prowave_engine::sampler::{CcRange, LoopMode, MAX_ZONES};
use std::path::{Path, PathBuf};

/// The most groups an instrument keeps.
pub const MAX_GROUPS: usize = 128;

/// A group of zones: what they share.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    /// -60 to 12 dB, added to each zone's.
    pub volume_db: f32,
    /// -1 to 1, added to each zone's.
    pub pan: f32,
    /// Cents, -2400 to 2400.
    pub tune_cents: f32,
    /// Octaves added to the filter's cutoff, -5 to 5.
    pub cutoff_oct: f32,
    pub mute: bool,
}

impl Group {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            volume_db: 0.0,
            pan: 0.0,
            tune_cents: 0.0,
            cutoff_oct: 0.0,
            mute: false,
        }
    }
}

/// One zone: a sample file and what selects and shapes it. Positions are frames of the sample;
/// an end of 0 is the end of the sample.
#[derive(Clone, Debug, PartialEq)]
pub struct ZoneDef {
    pub path: PathBuf,
    pub group: usize,
    pub key_low: u8,
    pub key_high: u8,
    pub vel_low: u8,
    pub vel_high: u8,
    pub root_key: u8,
    pub tune_cents: f32,
    pub pitch_track: bool,
    pub volume_db: f32,
    pub pan: f32,
    pub loop_mode: LoopMode,
    pub loop_start: u32,
    pub loop_end: u32,
    pub start: u32,
    pub end: u32,
    pub reverse: bool,
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub seq_length: u8,
    pub seq_position: u8,
    pub choke: u32,
    pub off_by: u32,
    /// Only sounds while a controller is in this range (64 is the sustain pedal).
    pub cc: Option<CcRange>,
}

impl ZoneDef {
    /// A zone playing all of `path` on every key and velocity, rooted at middle C.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            group: 0,
            key_low: 0,
            key_high: 127,
            vel_low: 0,
            vel_high: 127,
            root_key: 60,
            tune_cents: 0.0,
            pitch_track: true,
            volume_db: 0.0,
            pan: 0.0,
            loop_mode: LoopMode::NoLoop,
            loop_start: 0,
            loop_end: 0,
            start: 0,
            end: 0,
            reverse: false,
            attack: 0.0,
            hold: 0.0,
            decay: 0.0,
            sustain: 1.0,
            release: 0.02,
            seq_length: 1,
            seq_position: 1,
            choke: 0,
            off_by: 0,
            cc: None,
        }
    }

    /// The file name, for lists.
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    }

    /// Puts keys, velocities and numbers into range (hostile files).
    pub fn sanitize(&mut self, groups: usize) {
        let key = |k: u8| k.min(127);
        (self.key_low, self.key_high) = (key(self.key_low), key(self.key_high));
        if self.key_high < self.key_low {
            std::mem::swap(&mut self.key_low, &mut self.key_high);
        }
        (self.vel_low, self.vel_high) = (key(self.vel_low), key(self.vel_high));
        if self.vel_high < self.vel_low {
            std::mem::swap(&mut self.vel_low, &mut self.vel_high);
        }
        self.root_key = key(self.root_key);
        if let Some(cc) = &mut self.cc {
            (cc.number, cc.low, cc.high) = (key(cc.number), key(cc.low), key(cc.high));
            if cc.high < cc.low {
                std::mem::swap(&mut cc.low, &mut cc.high);
            }
        }
        self.group = self.group.min(groups.saturating_sub(1));
        let f = |v: &mut f32, lo: f32, hi: f32, d: f32| {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { d };
        };
        f(&mut self.tune_cents, -12_800.0, 12_800.0, 0.0);
        f(&mut self.volume_db, -96.0, 24.0, 0.0);
        f(&mut self.pan, -1.0, 1.0, 0.0);
        for t in [
            &mut self.attack,
            &mut self.hold,
            &mut self.decay,
            &mut self.release,
        ] {
            f(t, 0.0, 60.0, 0.0);
        }
        f(&mut self.sustain, 0.0, 1.0, 1.0);
        self.seq_length = self.seq_length.max(1);
        self.seq_position = self.seq_position.clamp(1, self.seq_length);
    }
}

/// An instrument: groups and zones.
#[derive(Clone, Debug, PartialEq)]
pub struct Mapping {
    pub groups: Vec<Group>,
    pub zones: Vec<ZoneDef>,
}

impl Default for Mapping {
    fn default() -> Self {
        Self {
            groups: vec![Group::new("Group 1")],
            zones: Vec::new(),
        }
    }
}

impl Mapping {
    /// Caps the lists and puts every value into range.
    pub fn sanitize(&mut self) {
        self.groups.truncate(MAX_GROUPS);
        if self.groups.is_empty() {
            self.groups.push(Group::new("Group 1"));
        }
        for g in &mut self.groups {
            let f = |v: &mut f32, lo: f32, hi: f32| {
                *v = if v.is_finite() { v.clamp(lo, hi) } else { 0.0 };
            };
            f(&mut g.volume_db, -60.0, 12.0);
            f(&mut g.pan, -1.0, 1.0);
            f(&mut g.tune_cents, -2400.0, 2400.0);
            f(&mut g.cutoff_oct, -5.0, 5.0);
        }
        self.zones.truncate(MAX_ZONES);
        let groups = self.groups.len();
        for z in &mut self.zones {
            z.sanitize(groups);
        }
    }

    /// Adds `paths` as zones of `group`: a file whose name ends in a note (`Piano_C3.wav`) sits
    /// on that key, and each such zone reaches half way to its neighbours; the others take one
    /// key each from C1 up, after the zones already there.
    pub fn add_files(&mut self, paths: &[PathBuf], group: usize) -> std::ops::Range<usize> {
        let first = self.zones.len();
        let mut free = self
            .zones
            .iter()
            .filter(|z| z.key_low == z.key_high)
            .map(|z| u32::from(z.key_high) + 1)
            .max()
            .unwrap_or(36);
        let mut pitched = Vec::new();
        for path in paths.iter().take(MAX_ZONES.saturating_sub(first)) {
            let mut z = ZoneDef::new(path.clone());
            z.group = group.min(self.groups.len().saturating_sub(1));
            match note_in_name(path) {
                Some(key) => {
                    (z.key_low, z.key_high, z.root_key) = (key, key, key);
                    pitched.push(self.zones.len());
                }
                None => {
                    let key = free.min(127) as u8;
                    (z.key_low, z.key_high, z.root_key) = (key, key, key);
                    z.pitch_track = true;
                    free += 1;
                }
            }
            self.zones.push(z);
        }
        self.spread(&pitched);
        first..self.zones.len()
    }

    /// Stretches the zones at `which` so they meet half way between their root keys and the
    /// ends reach the ends of the keyboard.
    pub fn spread(&mut self, which: &[usize]) {
        let mut keys: Vec<u8> = which
            .iter()
            .filter_map(|&i| self.zones.get(i).map(|z| z.root_key))
            .collect();
        keys.sort_unstable();
        keys.dedup();
        for &i in which {
            let Some(z) = self.zones.get_mut(i) else {
                continue;
            };
            let Some(at) = keys.iter().position(|&k| k == z.root_key) else {
                continue;
            };
            z.key_low = match at.checked_sub(1) {
                Some(below) => ((u16::from(keys[below]) + u16::from(z.root_key)) / 2 + 1) as u8,
                None => 0,
            };
            z.key_high = match keys.get(at + 1) {
                Some(&above) => ((u16::from(z.root_key) + u16::from(above)) / 2) as u8,
                None => 127,
            };
        }
    }

    /// Splits zone `i` into two velocity layers, the second a copy playing `path`.
    pub fn split_velocity(&mut self, i: usize, path: PathBuf) -> Option<usize> {
        if self.zones.len() >= MAX_ZONES {
            return None;
        }
        let z = self.zones.get_mut(i)?;
        if z.vel_high <= z.vel_low {
            return None;
        }
        let middle = z.vel_low + (z.vel_high - z.vel_low) / 2;
        let mut upper = z.clone();
        upper.path = path;
        upper.vel_low = middle + 1;
        z.vel_high = middle;
        self.zones.push(upper);
        Some(self.zones.len() - 1)
    }

    /// The zones answering the same keys and velocities as zone `i`, itself included.
    pub fn takes_of(&self, i: usize) -> Vec<usize> {
        let Some(z) = self.zones.get(i) else {
            return Vec::new();
        };
        let same = |o: &ZoneDef| {
            (o.key_low, o.key_high, o.vel_low, o.vel_high, o.group, o.cc)
                == (z.key_low, z.key_high, z.vel_low, z.vel_high, z.group, z.cc)
        };
        (0..self.zones.len())
            .filter(|&k| same(&self.zones[k]))
            .collect()
    }

    /// Adds a round-robin take of zone `i` playing `path`: the zones with the same keys and
    /// velocities take turns.
    pub fn add_round_robin(&mut self, i: usize, path: PathBuf) -> Option<usize> {
        if self.zones.len() >= MAX_ZONES {
            return None;
        }
        let mut copy = self.zones.get(i)?.clone();
        copy.path = path;
        let takes = self.takes_of(i);
        if takes.len() >= usize::from(u8::MAX) {
            return None;
        }
        self.zones.push(copy);
        self.number_takes(self.zones.len() - 1);
        Some(self.zones.len() - 1)
    }

    /// Numbers the takes of zone `i` in order.
    pub fn number_takes(&mut self, i: usize) {
        let takes = self.takes_of(i);
        let length = takes.len().min(usize::from(u8::MAX)) as u8;
        for (n, k) in takes.into_iter().enumerate() {
            self.zones[k].seq_length = length;
            self.zones[k].seq_position = (n + 1).min(usize::from(u8::MAX)) as u8;
        }
    }

    /// Removes zone `i` (the takes left behind are numbered again).
    pub fn remove_zone(&mut self, i: usize) {
        if i >= self.zones.len() {
            return;
        }
        let takes: Vec<usize> = self.takes_of(i).into_iter().filter(|&k| k != i).collect();
        self.zones.remove(i);
        if let Some(&k) = takes.first() {
            self.number_takes(if k > i { k - 1 } else { k });
        }
    }

    /// Removes group `g` and moves its zones to the first group; the last group stays.
    pub fn remove_group(&mut self, g: usize) {
        if g >= self.groups.len() || self.groups.len() == 1 {
            return;
        }
        self.groups.remove(g);
        for z in &mut self.zones {
            if z.group == g {
                z.group = 0;
            } else if z.group > g {
                z.group -= 1;
            }
        }
    }
}

/// The key a file name ends in, such as `C3`, `f#2` or `Bb-1` (C3 is middle C, as in Logic).
pub fn note_in_name(path: &Path) -> Option<u8> {
    let stem = path.file_stem()?.to_str()?;
    let tail = stem.rsplit([' ', '_', '-', '.', '(']).next()?;
    // A negative octave is split off with its minus: take the letter before it.
    let text = if tail.chars().all(|c| c.is_ascii_digit()) && !tail.is_empty() {
        let head = &stem[..stem.len() - tail.len()];
        let minus = head.strip_suffix('-')?;
        let letter = minus.rsplit([' ', '_', '-', '.', '(']).next()?;
        format!("{letter}-{tail}")
    } else {
        tail.trim_end_matches(')').to_string()
    };
    let mut chars = text.chars();
    let base: i32 = match chars.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    let (shift, rest) = match rest.chars().next() {
        Some('#') => (1, &rest[1..]),
        Some('b') => (-1, &rest[1..]),
        _ => (0, rest),
    };
    let octave: i32 = rest.parse().ok()?;
    u8::try_from((octave + 2).checked_mul(12)? + base + shift)
        .ok()
        .filter(|k| *k <= 127)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn note_names_in_file_names_follow_logic() {
        let key = |s: &str| note_in_name(Path::new(s));
        assert_eq!(key("Piano_C3.wav"), Some(60));
        assert_eq!(key("x f#2.aif"), Some(54));
        assert_eq!(key("Bass-Bb0.wav"), Some(34));
        assert_eq!(key("low C-2.wav"), Some(0));
        assert_eq!(key("kick 01.wav"), None);
        assert_eq!(key("Snare.wav"), None);
        assert_eq!(key("Z9.wav"), None);
    }

    #[test]
    fn added_files_are_mapped_by_name_or_one_key_each() {
        let mut m = Mapping::default();
        m.add_files(&paths(&["a_C2.wav", "a_C3.wav", "a_C4.wav"]), 0);
        let ranges: Vec<_> = m.zones.iter().map(|z| (z.key_low, z.key_high)).collect();
        assert_eq!(ranges, [(0, 54), (55, 66), (67, 127)]);
        let mut m = Mapping::default();
        m.add_files(&paths(&["kick.wav", "snare.wav"]), 0);
        assert_eq!((m.zones[0].key_low, m.zones[1].key_low), (36, 37));
        m.add_files(&paths(&["hat.wav"]), 7);
        assert_eq!((m.zones[2].key_low, m.zones[2].group), (38, 0));
    }

    #[test]
    fn velocity_layers_and_round_robin_takes() {
        let mut m = Mapping::default();
        m.add_files(&paths(&["a.wav"]), 0);
        let hard = m.split_velocity(0, "b.wav".into()).expect("split");
        assert_eq!((m.zones[0].vel_low, m.zones[0].vel_high), (0, 63));
        assert_eq!((m.zones[hard].vel_low, m.zones[hard].vel_high), (64, 127));
        let t = m.add_round_robin(0, "c.wav".into()).expect("take");
        assert_eq!((m.zones[0].seq_length, m.zones[0].seq_position), (2, 1));
        assert_eq!((m.zones[t].seq_length, m.zones[t].seq_position), (2, 2));
        assert_eq!(m.zones[hard].seq_length, 1, "another layer is not a take");
        m.remove_zone(0);
        assert!(m.zones.iter().all(|z| z.seq_length == 1));
    }

    #[test]
    fn groups_go_and_hostile_values_are_put_right() {
        let mut m = Mapping::default();
        m.groups.push(Group::new("B"));
        m.add_files(&paths(&["a.wav"]), 1);
        m.remove_group(1);
        assert_eq!(m.zones[0].group, 0);
        m.remove_group(0);
        assert_eq!(m.groups.len(), 1, "the last group stays");
        m.zones[0].group = 90;
        (m.zones[0].key_low, m.zones[0].key_high) = (200, 3);
        m.zones[0].volume_db = f32::NAN;
        m.zones[0].seq_position = 9;
        m.groups[0].pan = 9.0;
        m.sanitize();
        let z = &m.zones[0];
        assert_eq!((z.group, z.key_low, z.key_high), (0, 3, 127));
        assert_eq!(
            (z.volume_db, z.seq_position, m.groups[0].pan),
            (0.0, 1, 1.0)
        );
        m.groups.clear();
        m.sanitize();
        assert_eq!(m.groups.len(), 1);
    }
}

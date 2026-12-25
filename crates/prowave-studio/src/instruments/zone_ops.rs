//! What the Sampler's key commands and its Edit menu do to the zones and groups of the open
//! instrument.
use super::mapping::note_in_name;
pub use super::mapping::Group;
use super::mapping::Mapping;
use super::mapping::ZoneDef;
use super::mapping::MAX_GROUPS;
use super::sample_scan;
pub use crate::model::Project;
use crate::ViewState;
use prowave_engine::sampler::LoopMode;
use prowave_engine::sampler::MAX_ZONES;
use std::path::PathBuf;

/// What a command works on: the instrument, the group on show and the picked zone.
pub struct Edit<'a> {
    pub mapping: &'a mut Mapping,
    pub group: &'a mut usize,
    pub zone: &'a mut Option<usize>,
    /// The settings Copy Zone Settings keeps.
    pub clip: &'a mut Option<ZoneDef>,
    /// Why a command could not do its work.
    pub error: &'a mut Option<String>,
}

/// Runs `change` on the zones of the instrument whose Sampler window is open, and keeps them
/// if it changed any.
pub fn edit(p: &mut Project, s: &mut ViewState, change: impl FnOnce(&mut Edit)) {
    let Some(sampler) = s
        .instruments
        .sampler
        .and_then(|ti| p.tracks.get_mut(ti))
        .and_then(|t| t.sampler.as_mut())
    else {
        return;
    };
    let zones = match s.instruments.editor.zones(sampler) {
        Ok(zones) => zones,
        Err(e) => {
            s.instruments.error = Some(e);
            return;
        }
    };
    let mut mapping = (*zones).clone();
    let state = &mut s.instruments;
    state.editor.group = state
        .editor
        .group
        .min(mapping.groups.len().saturating_sub(1));
    if state.editor.zone.is_some_and(|z| z >= mapping.zones.len()) {
        state.editor.zone = None;
    }
    change(&mut Edit {
        mapping: &mut mapping,
        group: &mut state.editor.group,
        zone: &mut state.editor.zone,
        clip: &mut state.zone_clip,
        error: &mut state.error,
    });
    if mapping != *zones {
        super::sampler_window::keep(sampler, mapping);
    }
}

/// A command on the zones: its id, its name and what it does.
pub type ZoneAction = (&'static str, &'static str, fn(&mut Edit));

/// Every zone and group command, in the order the Edit menu lists them.
pub const ACTIONS: [ZoneAction; 39] = [
    ("sampler.next_zone", "Select Next Zone", |e| {
        e.select_zone(true)
    }),
    ("sampler.previous_zone", "Select Previous Zone", |e| {
        e.select_zone(false)
    }),
    ("sampler.next_group", "Select Next Sampler Group", |e| {
        e.select_group(true)
    }),
    (
        "sampler.previous_group",
        "Select Previous Sampler Group",
        |e| e.select_group(false),
    ),
    ("sampler.new_group", "New Sampler Group", |e| e.new_group()),
    ("sampler.duplicate_group", "Duplicate Sampler Group", |e| {
        e.duplicate_group()
    }),
    ("sampler.delete_group", "Delete Sampler Group", |e| {
        e.delete_group()
    }),
    ("sampler.duplicate_zone", "Duplicate Zone", |e| {
        e.duplicate_zone()
    }),
    ("sampler.delete_zone", "Delete Zone", |e| e.delete_zone()),
    ("sampler.zone_next_group", "Move Zone to Next Group", |e| {
        e.move_to_group(true)
    }),
    (
        "sampler.zone_previous_group",
        "Move Zone to Previous Group",
        |e| e.move_to_group(false),
    ),
    ("sampler.zone_new_group", "Move Zone to New Group", |e| {
        e.move_to_new_group()
    }),
    ("sampler.zone_up", "Move Zone Up a Semitone", |e| {
        e.transpose(1)
    }),
    ("sampler.zone_down", "Move Zone Down a Semitone", |e| {
        e.transpose(-1)
    }),
    ("sampler.zone_octave_up", "Move Zone Up an Octave", |e| {
        e.transpose(12)
    }),
    (
        "sampler.zone_octave_down",
        "Move Zone Down an Octave",
        |e| e.transpose(-12),
    ),
    ("sampler.root_up", "Raise Zone Root Key", |e| e.move_root(1)),
    ("sampler.root_down", "Lower Zone Root Key", |e| {
        e.move_root(-1)
    }),
    ("sampler.widen", "Widen Zone Key Range", |e| e.widen(1)),
    ("sampler.narrow", "Narrow Zone Key Range", |e| e.widen(-1)),
    (
        "sampler.range_root",
        "Set Zone Key Range to Root Key",
        |e| e.range_to_root(),
    ),
    ("sampler.range_all", "Set Zone Key Range to All Keys", |e| {
        e.all_keys()
    }),
    (
        "sampler.velocity_all",
        "Set Zone Velocity Range to All Velocities",
        |e| e.all_velocities(),
    ),
    (
        "sampler.split_layers",
        "Split Zone into Velocity Layers",
        |e| e.split_layers(),
    ),
    ("sampler.map_names", "Map Zones by Note Names", |e| {
        e.map_by_names()
    }),
    ("sampler.map_chromatic", "Map Zones Chromatically", |e| {
        e.map_chromatically()
    }),
    ("sampler.spread", "Spread Zones across the Keyboard", |e| {
        e.spread()
    }),
    ("sampler.loop_off", "Zone Loop: Off", |e| {
        e.loop_mode(LoopMode::NoLoop)
    }),
    ("sampler.loop_one_shot", "Zone Loop: One Shot", |e| {
        e.loop_mode(LoopMode::OneShot)
    }),
    ("sampler.loop_continuous", "Zone Loop: Continuous", |e| {
        e.loop_mode(LoopMode::Continuous)
    }),
    ("sampler.loop_held", "Zone Loop: While Held", |e| {
        e.loop_mode(LoopMode::Sustain)
    }),
    ("sampler.reverse", "Reverse Zone On/Off", |e| e.reverse()),
    ("sampler.key_tracking", "Zone Key Tracking On/Off", |e| {
        e.key_tracking()
    }),
    ("sampler.mute_group", "Mute Sampler Group On/Off", |e| {
        e.mute_group()
    }),
    ("sampler.detect_root", "Detect Zone Root Key", |e| {
        e.detect_root()
    }),
    ("sampler.trim_silence", "Trim Zone Silence", |e| {
        e.trim_silence()
    }),
    ("sampler.reset_zone", "Reset Zone Settings", |e| e.reset()),
    ("sampler.copy_zone", "Copy Zone Settings", |e| {
        e.copy_settings()
    }),
    ("sampler.paste_zone", "Paste Zone Settings", |e| {
        e.paste_settings()
    }),
];

/// The next (or previous) of `items` after `current`, going round.
fn step(items: &[usize], current: Option<usize>, forward: bool) -> Option<usize> {
    let n = items.len();
    let at = current.and_then(|c| items.iter().position(|&i| i == c));
    let next = match (at, forward) {
        (Some(i), true) => (i + 1) % n.max(1),
        (Some(i), false) => (i + n - 1) % n.max(1),
        (None, true) => 0,
        (None, false) => n.saturating_sub(1),
    };
    items.get(next).copied()
}

impl Edit<'_> {
    fn zones_of_group(&self, group: usize) -> Vec<usize> {
        (0..self.mapping.zones.len())
            .filter(|&i| self.mapping.zones[i].group == group)
            .collect()
    }

    fn picked(&mut self) -> Option<&mut ZoneDef> {
        let i = (*self.zone)?;
        self.mapping.zones.get_mut(i)
    }

    pub fn select_zone(&mut self, forward: bool) {
        let zones = self.zones_of_group(*self.group);
        *self.zone = step(&zones, *self.zone, forward);
    }

    pub fn select_group(&mut self, forward: bool) {
        let groups: Vec<usize> = (0..self.mapping.groups.len()).collect();
        if let Some(next) = step(&groups, Some(*self.group), forward) {
            *self.group = next;
            *self.zone = self.zones_of_group(next).first().copied();
        }
    }

    pub fn new_group(&mut self) {
        if self.mapping.groups.len() >= MAX_GROUPS {
            return;
        }
        let name = format!(
            "{} {}",
            crate::i18n::tr("Group"),
            self.mapping.groups.len() + 1
        );
        self.mapping.groups.push(Group::new(name));
        *self.group = self.mapping.groups.len() - 1;
        *self.zone = None;
    }

    /// A copy of the group on show, its zones with it.
    pub fn duplicate_group(&mut self) {
        let zones = self.zones_of_group(*self.group);
        let room = self.mapping.zones.len() + zones.len() <= MAX_ZONES;
        let Some(group) = self.mapping.groups.get(*self.group).cloned() else {
            return;
        };
        if self.mapping.groups.len() >= MAX_GROUPS || !room {
            return;
        }
        self.mapping.groups.push(group);
        *self.group = self.mapping.groups.len() - 1;
        for i in zones {
            let mut copy = self.mapping.zones[i].clone();
            copy.group = *self.group;
            self.mapping.zones.push(copy);
        }
        *self.zone = self.zones_of_group(*self.group).first().copied();
    }

    /// Removes the group on show and its zones; the last group stays.
    pub fn delete_group(&mut self) {
        if self.mapping.groups.len() < 2 {
            return;
        }
        let group = *self.group;
        self.mapping.zones.retain(|z| z.group != group);
        self.mapping.remove_group(group);
        *self.group = group.saturating_sub(1);
        *self.zone = None;
    }

    /// A copy of the picked zone, as another round robin take of it.
    pub fn duplicate_zone(&mut self) {
        let Some(i) = *self.zone else { return };
        let Some(path) = self.mapping.zones.get(i).map(|z| z.path.clone()) else {
            return;
        };
        if let Some(copy) = self.mapping.add_round_robin(i, path) {
            *self.zone = Some(copy);
        }
    }

    pub fn delete_zone(&mut self) {
        if let Some(i) = self.zone.take() {
            self.mapping.remove_zone(i);
            *self.zone = self.zones_of_group(*self.group).first().copied();
        }
    }

    /// Moves the picked zone to the group after or before its own, and shows that group.
    pub fn move_to_group(&mut self, forward: bool) {
        let groups = self.mapping.groups.len();
        let Some(z) = self.picked() else { return };
        let next = if forward {
            (z.group + 1) % groups
        } else {
            (z.group + groups - 1) % groups
        };
        z.group = next;
        *self.group = next;
    }

    pub fn move_to_new_group(&mut self) {
        let zone = *self.zone;
        if zone.is_none() || self.mapping.groups.len() >= MAX_GROUPS {
            return;
        }
        self.new_group();
        let group = *self.group;
        *self.zone = zone;
        if let Some(z) = self.picked() {
            z.group = group;
        }
    }

    /// Moves the picked zone's keys and root `by` semitones, staying on the keyboard.
    pub fn transpose(&mut self, by: i16) {
        let Some(z) = self.picked() else { return };
        let lowest = i16::from(z.key_low.min(z.root_key));
        let highest = i16::from(z.key_high.max(z.root_key));
        let by = by.clamp(-lowest, 127 - highest);
        let moved = |k: u8| (i16::from(k) + by).clamp(0, 127) as u8;
        (z.key_low, z.key_high) = (moved(z.key_low), moved(z.key_high));
        z.root_key = moved(z.root_key);
    }

    pub fn move_root(&mut self, by: i16) {
        if let Some(z) = self.picked() {
            z.root_key = (i16::from(z.root_key) + by).clamp(0, 127) as u8;
        }
    }

    /// One key more (`by` 1) or less (-1) at each end of the key range.
    pub fn widen(&mut self, by: i8) {
        let Some(z) = self.picked() else { return };
        let low = i16::from(z.key_low) - i16::from(by);
        let high = i16::from(z.key_high) + i16::from(by);
        let (low, high) = (low.clamp(0, 127) as u8, high.clamp(0, 127) as u8);
        if low <= high {
            (z.key_low, z.key_high) = (low, high);
        }
    }

    pub fn range_to_root(&mut self) {
        if let Some(z) = self.picked() {
            (z.key_low, z.key_high) = (z.root_key, z.root_key);
        }
    }

    pub fn all_keys(&mut self) {
        if let Some(z) = self.picked() {
            (z.key_low, z.key_high) = (0, 127);
        }
    }

    pub fn all_velocities(&mut self) {
        if let Some(z) = self.picked() {
            (z.vel_low, z.vel_high) = (0, 127);
        }
    }

    /// Two velocity layers of the picked zone, both playing its sample.
    pub fn split_layers(&mut self) {
        let Some(i) = *self.zone else { return };
        let Some(path) = self.mapping.zones.get(i).map(|z| z.path.clone()) else {
            return;
        };
        if let Some(upper) = self.mapping.split_velocity(i, path) {
            *self.zone = Some(upper);
        }
    }

    /// The zones of the group whose file names end in a note go to that note, meeting half way.
    pub fn map_by_names(&mut self) {
        let mut pitched = Vec::new();
        for i in self.zones_of_group(*self.group) {
            let z = &mut self.mapping.zones[i];
            if let Some(key) = note_in_name(&z.path) {
                (z.key_low, z.key_high, z.root_key) = (key, key, key);
                pitched.push(i);
            }
        }
        self.mapping.spread(&pitched);
    }

    /// One key each for the zones of the group, from C1 up, in the order of the list.
    pub fn map_chromatically(&mut self) {
        for (n, i) in self.zones_of_group(*self.group).into_iter().enumerate() {
            let key = (36 + n).min(127) as u8;
            let z = &mut self.mapping.zones[i];
            (z.key_low, z.key_high, z.root_key) = (key, key, key);
        }
    }

    /// The zones of the group share the keyboard, meeting half way between their root keys.
    pub fn spread(&mut self) {
        let zones = self.zones_of_group(*self.group);
        self.mapping.spread(&zones);
    }

    pub fn loop_mode(&mut self, mode: LoopMode) {
        if let Some(z) = self.picked() {
            z.loop_mode = mode;
        }
    }

    pub fn reverse(&mut self) {
        if let Some(z) = self.picked() {
            z.reverse = !z.reverse;
        }
    }

    pub fn key_tracking(&mut self) {
        if let Some(z) = self.picked() {
            z.pitch_track = !z.pitch_track;
        }
    }

    pub fn mute_group(&mut self) {
        if let Some(g) = self.mapping.groups.get_mut(*self.group) {
            g.mute = !g.mute;
        }
    }

    /// Reads the picked zone's sample, and `apply`s what `read` finds.
    fn read<T>(
        &mut self,
        read: impl FnOnce(&std::path::Path) -> Result<T, String>,
        apply: impl FnOnce(&mut ZoneDef, T),
    ) {
        let Some(path) = self.picked().map(|z| z.path.clone()) else {
            return;
        };
        match read(&path) {
            Ok(found) => {
                if let Some(z) = self.picked() {
                    apply(z, found);
                }
            }
            Err(e) => *self.error = Some(e),
        }
    }

    pub fn detect_root(&mut self) {
        self.read(sample_scan::root_key, |z, key| z.root_key = key);
    }

    pub fn trim_silence(&mut self) {
        self.read(sample_scan::bounds, |z, (start, end)| {
            (z.start, z.end) = (start, end);
        });
    }

    /// Everything but the sample, the keys, the velocities and the group back to its start.
    pub fn reset(&mut self) {
        if let Some(z) = self.picked() {
            let fresh = ZoneDef::new(PathBuf::new());
            let kept = z.clone();
            *z = ZoneDef {
                path: kept.path,
                group: kept.group,
                key_low: kept.key_low,
                key_high: kept.key_high,
                vel_low: kept.vel_low,
                vel_high: kept.vel_high,
                root_key: kept.root_key,
                seq_length: kept.seq_length,
                seq_position: kept.seq_position,
                ..fresh
            };
        }
    }

    pub fn copy_settings(&mut self) {
        if let Some(z) = self.picked() {
            *self.clip = Some(z.clone());
        }
    }

    /// The copied zone's level, tuning, playback and envelope onto the picked zone.
    pub fn paste_settings(&mut self) {
        let Some(from) = self.clip.clone() else {
            return;
        };
        if let Some(z) = self.picked() {
            (z.tune_cents, z.volume_db, z.pan) = (from.tune_cents, from.volume_db, from.pan);
            (z.pitch_track, z.loop_mode, z.reverse) =
                (from.pitch_track, from.loop_mode, from.reverse);
            (z.attack, z.hold, z.decay) = (from.attack, from.hold, from.decay);
            (z.sustain, z.release) = (from.sustain, from.release);
            (z.choke, z.off_by, z.cc) = (from.choke, from.off_by, from.cc);
        }
    }
}

/// Goes back to the zones the instrument's file describes.
pub fn revert(p: &mut Project, s: &mut ViewState) {
    let Some(sampler) = s
        .instruments
        .sampler
        .and_then(|ti| p.tracks.get_mut(ti))
        .and_then(|t| t.sampler.as_mut())
    else {
        return;
    };
    if sampler.edit.take().is_some() {
        s.instruments.editor.zone = None;
        s.instruments.editor.group = 0;
    }
}

#[cfg(test)]
#[path = "zone_ops_tests.rs"]
mod tests;

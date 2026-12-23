//! What an EXS instrument becomes in the Sampler: its zones, its groups' volume, pan and
//! switching conditions, and (in [`settings`]) the filter, envelopes, LFOs and modulation
//! matrix of its parameters block.
//!
//! What the numbers mean follows the published reverse-engineering (see `prowave-exs`); the
//! sound was not compared with Logic's.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use prowave_engine::sampler::{CcRange, LoopMode};
use prowave_exs::params::id;
use prowave_exs::units::envelope_seconds;
use prowave_exs::{Enable, Instrument, Parameters};

use super::mapping::{Group, Mapping, ZoneDef, MAX_GROUPS};

/// The Sampler's zones and groups for the instrument file at `path`.
pub fn load(path: &Path) -> Result<Mapping, String> {
    let instrument = prowave_exs::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dir = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    Ok(mapping(&instrument, &dir))
}

/// The zones of `instrument`, whose samples are looked for in `dir`.
pub fn mapping(instrument: &Instrument, dir: &Path) -> Mapping {
    let mut mapping = Mapping::default();
    if !instrument.groups.is_empty() {
        mapping.groups = groups(instrument);
    }
    let amp = Amp::of(&instrument.parameters);
    let tune = global_tune(&instrument.parameters);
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
        let mut def = zone(z, group, found);
        if let Some(g) = group {
            // A zone outside its group's keys or velocities never sounds.
            let Some(velocities) =
                overlap((def.vel_low, def.vel_high), limit(g.vel_low, g.vel_high))
            else {
                continue;
            };
            let Some(keys) = overlap((def.key_low, def.key_high), limit(g.start_note, g.end_note))
            else {
                continue;
            };
            (def.vel_low, def.vel_high) = velocities;
            (def.key_low, def.key_high) = keys;
        }
        def.group = z.group.filter(|&g| g < mapping.groups.len()).unwrap_or(0);
        def.tune_cents += tune;
        amp.apply(&mut def);
        mapping.zones.push(def);
    }
    number_round_robins(&mut mapping, instrument);
    mapping
}

/// A group's range, or everything for a range left empty.
fn limit(low: u8, high: u8) -> (u8, u8) {
    if high == 0 {
        (0, 127)
    } else {
        (low, high)
    }
}

fn overlap(a: (u8, u8), b: (u8, u8)) -> Option<(u8, u8)> {
    let (low, high) = (a.0.max(b.0), a.1.min(b.1));
    (low <= high).then_some((low, high))
}

/// The instrument's groups. A group played on release is muted (the Sampler has no release
/// triggers), and of the groups switched by a key, a channel or an articulation only the first
/// choice (the lowest) is heard.
fn groups(instrument: &Instrument) -> Vec<Group> {
    let choice =
        |of: fn(Enable) -> Option<u8>| instrument.groups.iter().filter_map(|g| of(g.enable)).min();
    let note = |e| match e {
        Enable::Note(n) => Some(n),
        _ => None,
    };
    let channel = |e| match e {
        Enable::Channel(n) => Some(n),
        _ => None,
    };
    let articulation = |e| match e {
        Enable::Articulation(n) => Some(n),
        _ => None,
    };
    let (first_note, first_channel, first_articulation) =
        (choice(note), choice(channel), choice(articulation));
    instrument
        .groups
        .iter()
        .take(MAX_GROUPS)
        .enumerate()
        .map(|(n, g)| {
            let name: String = g.name.chars().take(80).collect();
            let mut out = Group::new(if name.is_empty() {
                format!("Group {}", n + 1)
            } else {
                name
            });
            out.volume_db = f32::from(g.volume);
            out.pan = f32::from(g.pan) / 50.0;
            let switched_off = match g.enable {
                Enable::Note(n) => Some(n) != first_note,
                Enable::Channel(n) => Some(n) != first_channel,
                Enable::Articulation(n) => Some(n) != first_articulation,
                _ => false,
            };
            out.mute = g.muted || g.release_trigger || switched_off;
            out
        })
        .collect()
}

/// One EXS zone as a zone of the instrument.
fn zone(z: &prowave_exs::Zone, group: Option<&prowave_exs::Group>, sample: PathBuf) -> ZoneDef {
    let mut out = ZoneDef::new(sample);
    out.key_low = z.key_low;
    out.key_high = z.key_high;
    out.vel_low = z.vel_low;
    out.vel_high = z.vel_high;
    out.root_key = z.root_key;
    out.tune_cents = f32::from(z.coarse_tuning) * 100.0 + f32::from(z.fine_tuning);
    out.volume_db = f32::from(z.volume_adjust);
    out.pan = f32::from(z.pan) / 50.0;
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
    if let Some(g) = group {
        // An exclusive group is a choke group: a new note cuts the others of its group.
        if g.exclusive > 0 {
            out.choke = u32::from(g.exclusive);
            out.off_by = u32::from(g.exclusive);
        }
        // A group switched by a controller (the sustain pedal is 64).
        if let Enable::Control { number, low, high } = g.enable {
            out.cc = Some(CcRange { number, low, high });
        }
    }
    out
}

/// Numbers the takes of the round-robin groups: a group's place is its round-robin position
/// plus two (-1 is the first), and a zone's cycle is as long as the last place among the
/// round-robin zones that share keys and velocities with it.
fn number_round_robins(mapping: &mut Mapping, instrument: &Instrument) {
    let place = |group: usize| {
        let g = instrument.groups.get(group)?;
        if g.enable != Enable::RoundRobin {
            return None;
        }
        let after = g.round_robin_position.map_or(0, |p| p.saturating_add(1));
        Some(after.saturating_add(1).min(u32::from(u8::MAX)) as u8)
    };
    // Every distinct range a round-robin zone covers, with the places found in it.
    let takes: BTreeSet<(u8, u8, u8, u8, u8)> = mapping
        .zones
        .iter()
        .filter_map(|z| {
            let p = place(z.group)?;
            Some((z.key_low, z.key_high, z.vel_low, z.vel_high, p))
        })
        .collect();
    for z in &mut mapping.zones {
        let Some(position) = place(z.group) else {
            continue;
        };
        let length = takes
            .iter()
            .filter(|t| {
                overlap((t.0, t.1), (z.key_low, z.key_high)).is_some()
                    && overlap((t.2, t.3), (z.vel_low, z.vel_high)).is_some()
            })
            .map(|t| t.4)
            .max()
            .unwrap_or(position);
        (z.seq_position, z.seq_length) = (position, length.max(position));
    }
}

/// The transpose and tuning of the whole instrument, in cents.
fn global_tune(p: &Parameters) -> f32 {
    f32::from(p.or(id::TRANSPOSE, 0).clamp(-60, 60)) * 100.0
        + f32::from(p.or(id::COARSE_TUNE, 0).clamp(-60, 60)) * 100.0
        + f32::from(p.or(id::FINE_TUNE, 0).clamp(-100, 100))
}

/// The stages of one EXS envelope as the Sampler's: seconds, and the sustain 0 to 1.
pub(super) struct Stages {
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
}

/// Envelope `which` (0 the volume, 1 the second) when the file sets it. The delay stage has
/// nothing to map to.
pub(super) fn envelope(p: &Parameters, which: usize) -> Option<Stages> {
    let time = |ids: [u16; 2]| p.get(ids[which]).map(envelope_seconds);
    let sustain = p
        .get(id::ENV_SUSTAIN[which])
        .map(|v| f32::from(v.clamp(0, 127)) / 127.0);
    let (attack, decay, release) = (
        time(id::ENV_ATTACK),
        time(id::ENV_DECAY),
        time(id::ENV_RELEASE),
    );
    if attack.is_none() && decay.is_none() && release.is_none() && sustain.is_none() {
        return None;
    }
    let kind = p.or(id::ENV_TYPE[which], 2);
    let mut out = Stages {
        attack: attack.unwrap_or(0.0),
        hold: match kind {
            3 | 5 => time(id::ENV_HOLD).unwrap_or(0.0),
            _ => 0.0,
        },
        decay: decay.unwrap_or(0.0),
        sustain: sustain.unwrap_or(1.0),
        release: release.unwrap_or(0.02),
    };
    match kind {
        // Attack and decay only: nothing is sustained.
        0 => out.sustain = 0.0,
        // Attack and release only.
        1 => (out.decay, out.sustain) = (0.0, 1.0),
        _ => {}
    }
    Some(out)
}

/// The volume envelope, given to every zone.
struct Amp(Option<Stages>);

impl Amp {
    fn of(p: &Parameters) -> Self {
        Self(envelope(p, 0))
    }

    fn apply(&self, z: &mut ZoneDef) {
        let Some(e) = &self.0 else {
            return;
        };
        (z.attack, z.hold, z.decay, z.sustain) = (e.attack, e.hold, e.decay, e.sustain);
        z.release = e.release.max(0.001);
    }
}

#[cfg(test)]
#[path = "exs_tests.rs"]
mod tests;

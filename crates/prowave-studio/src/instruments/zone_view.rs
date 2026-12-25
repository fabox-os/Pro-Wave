//! What the Sampler's Mapping view shows and does besides the key commands: the lines of the
//! zone list, the group buttons and the limits a zone's figures keep.
use super::mapping::{Group, Mapping, ZoneDef, MAX_GROUPS};
use crate::i18n::tr;
use crate::inspector::number::note_name;
use prowave_engine::sampler::{CcRange, LoopMode};
use std::path::PathBuf;

/// The loop modes, in the order their list shows them.
pub const LOOP_MODES: [LoopMode; 4] = [
    LoopMode::NoLoop,
    LoopMode::OneShot,
    LoopMode::Continuous,
    LoopMode::Sustain,
];

pub fn loop_name(mode: LoopMode) -> &'static str {
    match mode {
        LoopMode::NoLoop => "No Loop",
        LoopMode::OneShot => "One Shot",
        LoopMode::Continuous => "Continuous Loop",
        LoopMode::Sustain => "Loop While Held",
    }
}

/// The names [`loop_name`] can show (for the translations' test).
pub const LOOP_NAMES: [&str; 4] = ["No Loop", "One Shot", "Continuous Loop", "Loop While Held"];

/// A zone in one line: file, keys, velocities and its turn in the round robin.
pub fn summary(z: &ZoneDef) -> String {
    let mut text = format!(
        "{}  {}–{}  v{}–{}",
        z.name(),
        note_name(z.key_low),
        note_name(z.key_high),
        z.vel_low,
        z.vel_high
    );
    if z.seq_length > 1 {
        text.push_str(&format!("  RR {}/{}", z.seq_position, z.seq_length));
    }
    text
}

/// Keeps the figures of an edited zone in order.
pub fn tidy(z: &mut ZoneDef) {
    if z.key_high < z.key_low {
        z.key_high = z.key_low;
    }
    if z.vel_high < z.vel_low {
        z.vel_high = z.vel_low;
    }
    z.seq_position = z.seq_position.clamp(1, z.seq_length.max(1));
}

/// Whether another group can be added.
pub fn can_add_group(mapping: &Mapping) -> bool {
    mapping.groups.len() < MAX_GROUPS
}

/// The + button of the groups.
pub fn add_group(mapping: &mut Mapping, group: &mut usize) {
    if can_add_group(mapping) {
        let name = format!("{} {}", tr("Group"), mapping.groups.len() + 1);
        mapping.groups.push(Group::new(&name));
        *group = mapping.groups.len() - 1;
    }
}

/// The − button of the groups.
pub fn remove_group(mapping: &mut Mapping, group: &mut usize) {
    if mapping.groups.len() > 1 {
        mapping.remove_group(*group);
        *group = group.saturating_sub(1);
    }
}

/// Replace Sample: the zone's file, played whole.
pub fn replace_sample(z: &mut ZoneDef, path: PathBuf) {
    z.path = path;
    (z.start, z.end, z.loop_start, z.loop_end) = (0, 0, 0, 0);
}

/// Turns the controller condition of a zone on (the sustain pedal, down) or off.
pub fn set_controller(z: &mut ZoneDef, on: bool) {
    z.cc = on.then_some(CcRange {
        number: 64,
        low: 64,
        high: 127,
    });
}

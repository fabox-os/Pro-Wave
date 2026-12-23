//! A command for each of the MIDI Transform window's ready-made transforms.
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::transform::Preset;

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, "MIDI Transform", Scope::Global);
    for (preset, id, title) in PRESETS {
        reg.arg(
            id,
            title,
            |_, s, at| {
                s.transform
                    .open_with(Preset::ALL.get(usize::from(at)).copied());
            },
            preset as u16,
        );
    }
}

const PRESETS: [(Preset, &str, &str); 16] = [
    (
        Preset::Transpose,
        "transform.transpose",
        "MIDI Transform: Transpose",
    ),
    (
        Preset::FixedVelocity,
        "transform.fixed_velocity",
        "MIDI Transform: Fixed Velocity",
    ),
    (Preset::Legato, "transform.legato", "MIDI Transform: Legato"),
    (
        Preset::Humanize,
        "transform.humanize",
        "MIDI Transform: Humanize",
    ),
    (
        Preset::Quantize,
        "transform.quantize",
        "MIDI Transform: Quantize",
    ),
    (
        Preset::Crescendo,
        "transform.crescendo",
        "MIDI Transform: Crescendo",
    ),
    (
        Preset::VelocityLimiter,
        "transform.velocity_limiter",
        "MIDI Transform: Velocity Limiter",
    ),
    (
        Preset::RandomVelocity,
        "transform.random_velocity",
        "MIDI Transform: Random Velocity",
    ),
    (
        Preset::RandomPitch,
        "transform.random_pitch",
        "MIDI Transform: Random Pitch",
    ),
    (
        Preset::ReversePitch,
        "transform.reverse_pitch",
        "MIDI Transform: Reverse Pitch",
    ),
    (
        Preset::ReversePosition,
        "transform.reverse_position",
        "MIDI Transform: Reverse Position",
    ),
    (
        Preset::DoubleSpeed,
        "transform.double_speed",
        "MIDI Transform: Double Speed",
    ),
    (
        Preset::HalfSpeed,
        "transform.half_speed",
        "MIDI Transform: Half Speed",
    ),
    (
        Preset::FixedLength,
        "transform.fixed_length",
        "MIDI Transform: Fixed Note Length",
    ),
    (
        Preset::MaximumLength,
        "transform.maximum_length",
        "MIDI Transform: Maximum Note Length",
    ),
    (
        Preset::MinimumLength,
        "transform.minimum_length",
        "MIDI Transform: Minimum Note Length",
    ),
];

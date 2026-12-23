//! MIDI FX (Logic Pro: the MIDI FX slot of a channel strip): a chain of effects on a track
//! that changes its notes before they reach the instrument. They work on the notes the track
//! plays (after region and track transpose, quantize and limits), so the notes in the regions
//! stay as they were recorded; export writes the changed notes.
//!
//! - **Transposer** moves every note by semitones.
//! - **Velocity Processor** adds to the velocity and scales it.
//! - **Scale Quantizer** moves each note to the nearest note of a scale.
//! - **Chord Trigger** plays a chord on every note.
//! - **Note Repeater** repeats each note, at a rate, for as long as it is held.
//! - **Arpeggiator** plays the notes held together one after the other.
//! - **Randomizer** shifts pitch, velocity and time by a random amount (the same every time).
//! - **Modulator** is an LFO that moves each note's velocity or pitch with its place in the
//!   cycle, or, for an External MIDI track, sends a controller (a filter, a volume) that follows
//!   the cycle all along the track.
mod choices;
mod play;

use crate::pattern::StepRate;
use prowave_engine::NoteEvent;

pub use choices::*;
pub use play::*;

/// Most effects in a chain.
pub const MAX_FX: usize = 8;
/// Most notes a track's chain hands on: a repeater or arpeggiator over very many notes stops
/// here instead of using all the memory.
pub const MAX_FX_NOTES: usize = 1_000_000;

/// One effect and its settings.
#[derive(Clone, Debug, PartialEq)]
pub enum MidiFx {
    /// A program that changes the notes (see `scripter.rs`).
    Scripter {
        source: String,
    },
    Modulator {
        shape: LfoShape,
        /// Index into [`MOD_PERIODS`].
        period: u8,
        /// 0 - 100 percent of the full swing.
        depth: u8,
        target: ModTarget,
        seed: u32,
    },
    Transposer {
        semitones: i8,
    },
    Velocity {
        add: i8,
        /// 10 - 200 percent.
        scale: u8,
    },
    Scale {
        /// 0 = C.
        root: u8,
        minor: bool,
    },
    Chord {
        kind: ChordKind,
    },
    Repeater {
        rate: StepRate,
    },
    Arpeggiator {
        rate: StepRate,
        pattern: ArpPattern,
        octaves: u8,
        /// 5 - 100 percent of a step.
        gate: u8,
    },
    Randomizer {
        /// Up to this many semitones either way.
        pitch: u8,
        /// Up to this much velocity either way.
        velocity: u8,
        /// 0 - 100: up to a sixteenth note early or late.
        timing: u8,
        seed: u32,
    },
}

impl MidiFx {
    /// Every kind with its settings at their start values, in the order a menu lists them.
    pub fn all_defaults() -> [MidiFx; 9] {
        [
            Self::Scripter {
                source: crate::scripter::DEFAULT_SCRIPT.to_string(),
            },
            Self::Modulator {
                shape: LfoShape::Sine,
                period: 3,
                depth: 50,
                target: ModTarget::Velocity,
                seed: 1,
            },
            Self::Transposer { semitones: 0 },
            Self::Velocity { add: 0, scale: 100 },
            Self::Scale {
                root: 0,
                minor: false,
            },
            Self::Chord {
                kind: ChordKind::Major,
            },
            Self::Repeater {
                rate: StepRate::Sixteenth,
            },
            Self::Arpeggiator {
                rate: StepRate::Sixteenth,
                pattern: ArpPattern::Up,
                octaves: 1,
                gate: 80,
            },
            Self::Randomizer {
                pitch: 0,
                velocity: 10,
                timing: 0,
                seed: 1,
            },
        ]
    }

    /// How it is written in the project file.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Scripter { .. } => "scripter",
            Self::Modulator { .. } => "modulator",
            Self::Transposer { .. } => "transposer",
            Self::Velocity { .. } => "velocity",
            Self::Scale { .. } => "scale",
            Self::Chord { .. } => "chord",
            Self::Repeater { .. } => "repeater",
            Self::Arpeggiator { .. } => "arpeggiator",
            Self::Randomizer { .. } => "randomizer",
        }
    }

    /// The settings as numbers, for the project file.
    pub fn numbers(&self) -> Vec<f32> {
        match *self {
            Self::Scripter { .. } => Vec::new(),
            Self::Modulator {
                shape,
                period,
                depth,
                target,
                seed,
            } => {
                let (kind, number) = match target {
                    ModTarget::Velocity => (0u8, 0u8),
                    ModTarget::Pitch => (1u8, 0u8),
                    ModTarget::Controller { number } => (2u8, number),
                };
                vec![
                    f32::from(shape.index()),
                    f32::from(period),
                    f32::from(depth),
                    f32::from(kind),
                    f32::from(number),
                    seed as f32,
                ]
            }
            Self::Transposer { semitones } => vec![f32::from(semitones)],
            Self::Velocity { add, scale } => vec![f32::from(add), f32::from(scale)],
            Self::Scale { root, minor } => vec![f32::from(root), f32::from(u8::from(minor))],
            Self::Chord { kind } => vec![f32::from(kind.index())],
            Self::Repeater { rate } => vec![rate_index(rate) as f32],
            Self::Arpeggiator {
                rate,
                pattern,
                octaves,
                gate,
            } => vec![
                rate_index(rate) as f32,
                f32::from(pattern.index()),
                f32::from(octaves),
                f32::from(gate),
            ],
            Self::Randomizer {
                pitch,
                velocity,
                timing,
                seed,
            } => vec![
                f32::from(pitch),
                f32::from(velocity),
                f32::from(timing),
                seed as f32,
            ],
        }
    }

    /// The effect called `name` with settings `n` (missing ones start values, wild ones
    /// repaired), if there is one.
    pub fn from_numbers(name: &str, n: &[f32]) -> Option<MidiFx> {
        Self::from_parts(name, n, "")
    }

    /// [`MidiFx::from_numbers`] for a file's effect: the scripter's script comes along.
    pub fn from_parts(name: &str, n: &[f32], script: &str) -> Option<MidiFx> {
        let get = |i: usize, default: f32| {
            n.get(i)
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or(default)
        };
        let int = |i: usize, default: f32, lo: f32, hi: f32| get(i, default).round().clamp(lo, hi);
        let fx = match name {
            "scripter" => Self::Scripter {
                source: script
                    .chars()
                    .take(crate::scripter::MAX_SCRIPT_CHARS)
                    .collect(),
            },
            "modulator" => Self::Modulator {
                shape: LfoShape::from_index(int(0, 0.0, 0.0, 255.0) as u8),
                period: int(1, 3.0, 0.0, (MOD_PERIODS.len() - 1) as f32) as u8,
                depth: int(2, 50.0, 0.0, 100.0) as u8,
                target: match int(3, 0.0, 0.0, 2.0) as u8 {
                    0 => ModTarget::Velocity,
                    1 => ModTarget::Pitch,
                    _ => ModTarget::Controller {
                        number: int(4, 1.0, 0.0, 127.0) as u8,
                    },
                },
                seed: get(5, 1.0).max(0.0) as u32,
            },
            "transposer" => Self::Transposer {
                semitones: int(0, 0.0, -48.0, 48.0) as i8,
            },
            "velocity" => Self::Velocity {
                add: int(0, 0.0, -127.0, 127.0) as i8,
                scale: int(1, 100.0, 10.0, 200.0) as u8,
            },
            "scale" => Self::Scale {
                root: int(0, 0.0, 0.0, 11.0) as u8,
                minor: get(1, 0.0) >= 0.5,
            },
            "chord" => Self::Chord {
                kind: ChordKind::from_index(int(0, 0.0, 0.0, 255.0) as u8),
            },
            "repeater" => Self::Repeater {
                rate: rate_of_index(int(0, 2.0, 0.0, 255.0) as usize),
            },
            "arpeggiator" => Self::Arpeggiator {
                rate: rate_of_index(int(0, 2.0, 0.0, 255.0) as usize),
                pattern: ArpPattern::from_index(int(1, 0.0, 0.0, 255.0) as u8),
                octaves: int(2, 1.0, 1.0, 4.0) as u8,
                gate: int(3, 80.0, 5.0, 100.0) as u8,
            },
            "randomizer" => Self::Randomizer {
                pitch: int(0, 0.0, 0.0, 24.0) as u8,
                velocity: int(1, 10.0, 0.0, 127.0) as u8,
                timing: int(2, 0.0, 0.0, 100.0) as u8,
                seed: get(3, 1.0).max(0.0) as u32,
            },
            _ => return None,
        };
        Some(fx)
    }
}

fn rate_index(rate: StepRate) -> usize {
    StepRate::ALL.iter().position(|r| *r == rate).unwrap_or(2)
}

fn rate_of_index(i: usize) -> StepRate {
    StepRate::ALL.get(i).copied().unwrap_or(StepRate::Sixteenth)
}

#[cfg(test)]
mod tests;

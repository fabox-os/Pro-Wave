//! The choices a MIDI effect offers: patterns, chords, LFO shapes and targets.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArpPattern {
    Up,
    Down,
    UpDown,
    Random,
    /// The notes in the order they were played (by pitch when they start together).
    AsPlayed,
}

impl ArpPattern {
    pub const ALL: [ArpPattern; 5] = [
        Self::Up,
        Self::Down,
        Self::UpDown,
        Self::Random,
        Self::AsPlayed,
    ];

    pub fn index(self) -> u8 {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0) as u8
    }

    pub fn from_index(i: u8) -> Self {
        Self::ALL.get(i as usize).copied().unwrap_or(Self::Up)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChordKind {
    Major,
    Minor,
    Seventh,
    MajorSeventh,
    MinorSeventh,
    Sus4,
    Fifth,
    Octave,
}

impl ChordKind {
    pub const ALL: [ChordKind; 8] = [
        Self::Major,
        Self::Minor,
        Self::Seventh,
        Self::MajorSeventh,
        Self::MinorSeventh,
        Self::Sus4,
        Self::Fifth,
        Self::Octave,
    ];

    /// Semitones above the note, besides the note itself.
    pub fn intervals(self) -> &'static [i32] {
        match self {
            Self::Major => &[4, 7],
            Self::Minor => &[3, 7],
            Self::Seventh => &[4, 7, 10],
            Self::MajorSeventh => &[4, 7, 11],
            Self::MinorSeventh => &[3, 7, 10],
            Self::Sus4 => &[5, 7],
            Self::Fifth => &[7],
            Self::Octave => &[12],
        }
    }

    pub fn index(self) -> u8 {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0) as u8
    }

    pub fn from_index(i: u8) -> Self {
        Self::ALL.get(i as usize).copied().unwrap_or(Self::Major)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LfoShape {
    Sine,
    Triangle,
    Saw,
    Square,
    /// A new random value each cycle.
    Random,
}

impl LfoShape {
    pub const ALL: [LfoShape; 5] = [
        Self::Sine,
        Self::Triangle,
        Self::Saw,
        Self::Square,
        Self::Random,
    ];

    pub fn index(self) -> u8 {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0) as u8
    }

    pub fn from_index(i: u8) -> Self {
        Self::ALL.get(i as usize).copied().unwrap_or(Self::Sine)
    }

    /// The LFO at `phase` (0..1) of cycle number `cycle`, from -1 to 1.
    pub fn at(self, phase: f64, cycle: i64, seed: u32) -> f64 {
        let p = phase.rem_euclid(1.0);
        match self {
            Self::Sine => (p * std::f64::consts::TAU).sin(),
            Self::Triangle => {
                if p < 0.5 {
                    4.0 * p - 1.0
                } else {
                    3.0 - 4.0 * p
                }
            }
            Self::Saw => 2.0 * p - 1.0,
            Self::Square => {
                if p < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Self::Random => f64::from(noise(seed, cycle as u64, 99)),
        }
    }
}

/// What a Modulator moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModTarget {
    /// Each note's velocity, up to 63 either way.
    Velocity,
    /// Each note's pitch, up to 12 semitones either way.
    Pitch,
    /// A MIDI controller sent to an External MIDI track, around the middle (64).
    Controller { number: u8 },
}

/// The lengths of a Modulator's cycle, in quarter notes.
pub const MOD_PERIODS: [f64; 8] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0];

/// A controller change a Modulator makes: beats from the start of the song.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModControl {
    pub beat: f64,
    pub number: u8,
    pub value: u8,
}

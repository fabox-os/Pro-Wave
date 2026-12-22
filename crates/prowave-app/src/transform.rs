//! MIDI Transform (Logic Pro: Functions > Transform > MIDI Transform): changes the notes of a
//! region that meet some conditions in one go. The conditions say which notes (a range of
//! pitches, velocities, lengths, positions and MPE channels); the operations say what happens
//! to them (pitch, velocity, length, position and channel each get one). The presets of the Piano Roll's Functions menu
//! (Transpose, Fixed Velocity, Legato, Humanize) are sets of these.
use crate::model::Note;
use serde::{Deserialize, Serialize};

/// Notes sorted into the same chord start within this many beats of each other.
const SAME_START: f32 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PitchOp {
    Keep,
    /// Semitones up (or down).
    Add(i8),
    Set(u8),
    /// Upside down between the lowest and the highest of the notes that match.
    Flip,
    /// Up to this many semitones up or down, a different amount for each note.
    Randomize(u8),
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
    /// Kept between the first and the second.
    Limit(u8, u8),
    /// From the first velocity at the first note that matches to the second at the last.
    Ramp(u8, u8),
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
    /// Shorter notes are made this long (beats); longer ones are left.
    AtLeast(f32),
    /// Longer notes are cut to this; shorter ones are left.
    AtMost(f32),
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
    /// The distance from the first note that matches, in percent (10 - 400).
    Scale(u16),
    /// Back to front: the note that ended last starts where the first one did.
    Reverse,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ChannelOp {
    Keep,
    /// MPE member channel, 0-15 (0: the track's own).
    Set(u8),
}

/// Which notes, and what is done to them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transform {
    /// Lowest and highest pitch that match.
    pub pitch: (u8, u8),
    pub velocity: (u8, u8),
    /// Shortest and longest length that match, in beats.
    pub length: (f32, f32),
    /// First and last start that match, in beats from the start of the region.
    pub position: (f32, f32),
    /// Lowest and highest MPE channel that match, 0-15.
    pub channel: (u8, u8),
    pub pitch_op: PitchOp,
    pub velocity_op: VelocityOp,
    pub length_op: LengthOp,
    pub position_op: PositionOp,
    pub channel_op: ChannelOp,
}

impl Default for Transform {
    /// Every note, and nothing done to it.
    fn default() -> Self {
        Self {
            pitch: (0, 127),
            velocity: (1, 127),
            length: (0.0, f32::MAX),
            position: (0.0, f32::MAX),
            channel: (0, 15),
            pitch_op: PitchOp::Keep,
            velocity_op: VelocityOp::Keep,
            length_op: LengthOp::Keep,
            position_op: PositionOp::Keep,
            channel_op: ChannelOp::Keep,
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
    Crescendo,
    VelocityLimiter,
    RandomVelocity,
    RandomPitch,
    ReversePitch,
    ReversePosition,
    DoubleSpeed,
    HalfSpeed,
    FixedLength,
    MaximumLength,
    MinimumLength,
}

impl Preset {
    pub const ALL: [Preset; 16] = [
        Self::Transpose,
        Self::FixedVelocity,
        Self::Legato,
        Self::Humanize,
        Self::Quantize,
        Self::Crescendo,
        Self::VelocityLimiter,
        Self::RandomVelocity,
        Self::RandomPitch,
        Self::ReversePitch,
        Self::ReversePosition,
        Self::DoubleSpeed,
        Self::HalfSpeed,
        Self::FixedLength,
        Self::MaximumLength,
        Self::MinimumLength,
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
            Self::Crescendo => Transform {
                velocity_op: VelocityOp::Ramp(40, 120),
                ..base
            },
            Self::VelocityLimiter => Transform {
                velocity_op: VelocityOp::Limit(1, 100),
                ..base
            },
            Self::RandomVelocity => Transform {
                velocity_op: VelocityOp::Randomize(32),
                ..base
            },
            Self::RandomPitch => Transform {
                pitch_op: PitchOp::Randomize(12),
                ..base
            },
            Self::ReversePitch => Transform {
                pitch_op: PitchOp::Flip,
                ..base
            },
            Self::ReversePosition => Transform {
                position_op: PositionOp::Reverse,
                ..base
            },
            Self::DoubleSpeed => Transform {
                position_op: PositionOp::Scale(50),
                length_op: LengthOp::Scale(50),
                ..base
            },
            Self::HalfSpeed => Transform {
                position_op: PositionOp::Scale(200),
                length_op: LengthOp::Scale(200),
                ..base
            },
            Self::FixedLength => Transform {
                length_op: LengthOp::Set(0.25),
                ..base
            },
            Self::MaximumLength => Transform {
                length_op: LengthOp::AtMost(0.5),
                ..base
            },
            Self::MinimumLength => Transform {
                length_op: LengthOp::AtLeast(0.25),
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
            && n.start >= self.position.0
            && n.start <= self.position.1
            && (self.channel.0..=self.channel.1).contains(&n.chan)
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

/// Where the notes that match lie: what Flip, Ramp, Scale and Reverse work between.
struct Span {
    low: u8,
    high: u8,
    first: f32,
    last: f32,
    end: f32,
}

impl Span {
    fn of(notes: &[Note], which: &[usize]) -> Self {
        let mut span = Self {
            low: 127,
            high: 0,
            first: f32::MAX,
            last: 0.0,
            end: 0.0,
        };
        for n in which.iter().filter_map(|&i| notes.get(i)) {
            span.low = span.low.min(n.pitch);
            span.high = span.high.max(n.pitch);
            span.first = span.first.min(n.start);
            span.last = span.last.max(n.start);
            span.end = span.end.max(n.start + n.len);
        }
        span
    }

    /// How far `start` is from the first note (0) to the last (1).
    fn along(&self, start: f32) -> f32 {
        if self.last - self.first > SAME_START {
            ((start - self.first) / (self.last - self.first)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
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
    let matched: Vec<usize> = chosen
        .into_iter()
        .filter(|&i| t.matches(&notes[i]))
        .collect();
    let span = Span::of(notes, &matched);
    let mut changed = 0;
    for i in matched {
        let before = notes[i];
        let mut n = before;
        n.pitch = match t.pitch_op {
            PitchOp::Keep => n.pitch,
            PitchOp::Add(d) => (i16::from(n.pitch) + i16::from(d)).clamp(0, 127) as u8,
            PitchOp::Set(p) => p.min(127),
            PitchOp::Flip => (i16::from(span.low) + i16::from(span.high) - i16::from(n.pitch))
                .clamp(0, 127) as u8,
            PitchOp::Randomize(most) => {
                let shift = (noise(seed, i, 3) * f32::from(most.min(127))).round() as i16;
                (i16::from(n.pitch) + shift).clamp(0, 127) as u8
            }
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
            VelocityOp::Limit(low, high) => {
                let high = high.clamp(1, 127);
                n.vel.clamp(low.clamp(1, high), high)
            }
            VelocityOp::Ramp(from, to) => {
                let along = span.along(before.start);
                (f32::from(from) + (f32::from(to) - f32::from(from)) * along)
                    .round()
                    .clamp(1.0, 127.0) as u8
            }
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
            PositionOp::Scale(pct) => {
                span.first + (n.start - span.first) * f32::from(pct.clamp(10, 400)) / 100.0
            }
            PositionOp::Reverse => span.first + span.end - (n.start + n.len),
        }
        .max(0.0);
        // Stretching the notes apart may take them past the region's end.
        if !matches!(t.position_op, PositionOp::Scale(_)) {
            n.start = n.start.min(region_len.max(0.0));
        }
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
            LengthOp::AtLeast(l) if l.is_finite() => n.len.max(l),
            LengthOp::AtMost(l) if l.is_finite() => n.len.min(l.max(1.0 / 960.0)),
            LengthOp::AtLeast(_) | LengthOp::AtMost(_) => n.len,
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
        if let ChannelOp::Set(c) = t.channel_op {
            n.chan = c.min(15);
        }
        if n != before {
            notes[i] = n;
            changed += 1;
        }
    }
    changed
}

#[cfg(test)]
#[path = "transform_tests.rs"]
mod tests;

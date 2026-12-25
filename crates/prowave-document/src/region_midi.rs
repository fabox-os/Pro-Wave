//! Region MIDI parameters (Region Inspector > More): Gate, Delay, Dynamics, Q-Swing and the
//! others, applied to the notes as they play.
use crate::groove::Saved;
use crate::groove_quantize::{in_range, quantize, Shape};
use crate::model::Note;

/// Ticks in a quarter note, the unit of Q-Range and Q-Flam.
pub const TICKS: f32 = 960.0;

/// What Gate Time: Fixed makes every note last, in quarter notes.
pub const FIXED_LEN: f32 = 1.0 / 16.0;

/// Dynamics: how far velocities stand from the middle (64).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dynamics {
    /// In percent; 100 leaves them as they are.
    Percent(u16),
    /// Every note at 64.
    Fixed,
}

/// Gate Time: how long notes sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// In percent of the written length.
    Percent(u16),
    /// Each note lasts until the next one starts.
    Legato,
    /// Every note very short.
    Fixed,
}

pub const DYNAMICS: [Dynamics; 9] = [
    Dynamics::Percent(25),
    Dynamics::Percent(50),
    Dynamics::Percent(75),
    Dynamics::Percent(100),
    Dynamics::Percent(150),
    Dynamics::Percent(200),
    Dynamics::Percent(300),
    Dynamics::Percent(400),
    Dynamics::Fixed,
];

pub const GATES: [Gate; 10] = [
    Gate::Fixed,
    Gate::Percent(25),
    Gate::Percent(50),
    Gate::Percent(75),
    Gate::Percent(100),
    Gate::Percent(150),
    Gate::Percent(200),
    Gate::Percent(300),
    Gate::Percent(400),
    Gate::Legato,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiParams {
    /// Where every second grid step falls, in percent of a pair of steps (50: even).
    pub q_swing: u8,
    /// How far notes move to the grid, in percent.
    pub q_strength: u8,
    /// In ticks: above 0 only notes this close to the grid move, below 0 only notes further
    /// from it than that; 0 moves all.
    pub q_range: i16,
    /// Ticks between the notes of a chord: above 0 from the lowest, below 0 from the highest.
    pub q_flam: i16,
    pub dynamics: Dynamics,
    pub gate: Gate,
    /// Notes end where the region ends.
    pub clip_length: bool,
    /// The region is shown in the score.
    pub score: bool,
    /// Quantize to this groove template of the project instead of to a grid.
    pub groove: Option<u16>,
    /// How far notes take the groove's velocities and lengths, -100 to 100 percent.
    pub q_velocity: i8,
    pub q_length: i8,
}

impl Default for MidiParams {
    fn default() -> Self {
        Self {
            q_swing: 50,
            q_strength: 100,
            q_range: 0,
            q_flam: 0,
            dynamics: Dynamics::Percent(100),
            gate: Gate::Percent(100),
            clip_length: false,
            score: true,
            groove: None,
            q_velocity: 0,
            q_length: 0,
        }
    }
}

pub const SWING_RANGE: (i32, i32) = (25, 75);

pub const TICK_RANGE: (i32, i32) = (-960, 960);

impl MidiParams {
    /// The values as the project file writes them (none when all are at their defaults).
    pub fn to_doc(self) -> Option<prowave_project::RegionMidiDoc> {
        (self != Self::default()).then_some(prowave_project::RegionMidiDoc {
            q_swing: self.q_swing,
            q_strength: self.q_strength,
            q_range: self.q_range,
            q_flam: self.q_flam,
            dynamics: match self.dynamics {
                Dynamics::Percent(pct) => pct,
                Dynamics::Fixed => 0,
            },
            gate: match self.gate {
                Gate::Percent(pct) => pct,
                Gate::Fixed => 0,
                Gate::Legato => u16::MAX,
            },
            clip_length: self.clip_length,
            score: self.score,
            groove: self.groove,
            q_velocity: self.q_velocity,
            q_length: self.q_length,
        })
    }

    /// The values of a project file, put into range.
    pub fn from_doc(doc: Option<&prowave_project::RegionMidiDoc>) -> Self {
        let Some(d) = doc else {
            return Self::default();
        };
        let ticks = |v: i16| i32::from(v).clamp(TICK_RANGE.0, TICK_RANGE.1) as i16;
        Self {
            q_swing: i32::from(d.q_swing).clamp(SWING_RANGE.0, SWING_RANGE.1) as u8,
            q_strength: d.q_strength.min(100),
            q_range: ticks(d.q_range),
            q_flam: ticks(d.q_flam),
            dynamics: match d.dynamics {
                0 => Dynamics::Fixed,
                pct => Dynamics::Percent(pct.min(400)),
            },
            gate: match d.gate {
                0 => Gate::Fixed,
                u16::MAX => Gate::Legato,
                pct => Gate::Percent(pct.min(400)),
            },
            clip_length: d.clip_length,
            score: d.score,
            groove: d.groove,
            q_velocity: d.q_velocity.clamp(-100, 100),
            q_length: d.q_length.clamp(-100, 100),
        }
    }

    /// Where a note starting at `start` plays on a grid of `q` quarter notes.
    fn quantized(&self, start: f32, q: f32) -> f32 {
        let pair = 2.0 * q;
        let base = (start / pair).floor() * pair;
        let off = base + pair * f32::from(self.q_swing) / 100.0;
        let target = [base, off, base + pair]
            .into_iter()
            .min_by(|a, b| (a - start).abs().total_cmp(&(b - start).abs()))
            .unwrap_or(start);
        let away = (target - start).abs() * TICKS;
        if !in_range(f64::from(away), self.q_range) {
            return start;
        }
        start + (target - start) * f32::from(self.q_strength) / 100.0
    }

    fn velocity(&self, vel: u8) -> u8 {
        match self.dynamics {
            Dynamics::Percent(100) => vel,
            Dynamics::Percent(pct) => {
                let v = 64.0 + (f32::from(vel) - 64.0) * f32::from(pct) / 100.0;
                v.round().clamp(1.0, 127.0) as u8
            }
            Dynamics::Fixed => 64,
        }
    }

    /// `notes` as the region plays them: quantized to the region's groove or else to `grid`
    /// (none: off), then flam, Gate Time and Dynamics. Their order is kept.
    pub fn play(&self, notes: &[Note], grid: Option<f32>, grooves: &[Saved]) -> Vec<Note> {
        let mut out: Vec<Note> = notes.to_vec();
        let groove = self.groove.and_then(|i| grooves.get(usize::from(i)));
        if let Some(groove) = groove {
            let shape = Shape {
                strength: self.q_strength,
                range: self.q_range,
                velocity: self.q_velocity,
                length: self.q_length,
            };
            for n in &mut out {
                quantize(n, &groove.template, shape);
            }
        } else if let Some(q) = grid.filter(|q| *q > 0.0) {
            for n in &mut out {
                n.start = self.quantized(n.start, q);
            }
        }
        if self.q_flam != 0 {
            self.flam(&mut out);
        }
        match self.gate {
            Gate::Percent(100) => {}
            Gate::Percent(pct) => {
                for n in &mut out {
                    n.len = (n.len * f32::from(pct) / 100.0).max(1.0 / TICKS);
                }
            }
            Gate::Fixed => out.iter_mut().for_each(|n| n.len = FIXED_LEN),
            Gate::Legato => {
                let mut starts: Vec<f32> = out.iter().map(|n| n.start).collect();
                starts.sort_by(f32::total_cmp);
                for n in &mut out {
                    let next = starts.partition_point(|&s| s <= n.start + 1e-6);
                    if let Some(&s) = starts.get(next) {
                        n.len = s - n.start;
                    }
                }
            }
        }
        for n in &mut out {
            n.vel = self.velocity(n.vel);
        }
        out
    }

    fn flam(&self, notes: &mut [Note]) {
        let mut order: Vec<usize> = (0..notes.len()).collect();
        order.sort_by(|&a, &b| {
            let (a, b) = (&notes[a], &notes[b]);
            let by_pitch = a.pitch.cmp(&b.pitch);
            a.start.total_cmp(&b.start).then(if self.q_flam < 0 {
                by_pitch.reverse()
            } else {
                by_pitch
            })
        });
        let step = f32::from(self.q_flam.unsigned_abs()) / TICKS;
        let (mut chord, mut place) = (f32::NEG_INFINITY, 0.0);
        for i in order {
            if (notes[i].start - chord).abs() < 1e-5 {
                place += 1.0;
            } else {
                (chord, place) = (notes[i].start, 0.0);
            }
            notes[i].start = chord + place * step;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

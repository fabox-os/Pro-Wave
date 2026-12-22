//! Per-note expression: the pitch bend, pressure and timbre of one note alone, as an MPE
//! controller or a MIDI 2.0 device plays it. Each instrument gives it to the voices of that
//! note only.

use crate::filter::OnePole;

/// What one note's finger does, on top of the channel's wheels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NoteExpression {
    /// Pitch bend in semitones.
    pub bend: f32,
    /// Pressure, 0 to 1.
    pub pressure: f32,
    /// Timbre (CC 74) either side of its centre, -1 to 1.
    pub timbre: f32,
}

impl NoteExpression {
    /// How much louder pressure makes a note: up to 6 dB.
    pub fn gain(self) -> f32 {
        1.0 + self.pressure.clamp(0.0, 1.0)
    }

    /// The factor on a filter's cutoff: two octaves either way with timbre.
    pub fn cutoff(self) -> f32 {
        (self.timbre.clamp(-1.0, 1.0) * 2.0).exp2()
    }
}

/// Timbre for a voice without a filter of its own: a tilt that takes the highs away below
/// the centre and adds them above.
#[derive(Clone, Copy, Default)]
pub struct Tilt {
    low: OnePole,
}

impl Tilt {
    pub fn tick(&mut self, x: f32, e: NoteExpression, sr: f32) -> f32 {
        let low = self.low.low(x, OnePole::coeff(1_200.0, sr));
        x + e.timbre.clamp(-1.0, 1.0) * (x - low)
    }
}

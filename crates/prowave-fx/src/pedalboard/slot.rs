//! The state one pedal slot keeps, big enough for any pedal (made ahead, so changing a slot's
//! pedal while the song plays allocates nothing).
use super::pedals::PEDALS;
use crate::dsp::{Biquad, Line, PitchShifter};

/// The longest pedal delay, in seconds.
pub const MAX_DELAY: f32 = 1.5;

#[derive(Debug, Clone)]
pub struct Slot {
    /// 0 for an empty slot, else a position in [`PEDALS`] plus one.
    pub id: usize,
    pub on: bool,
    pub knobs: [f32; 4],
    /// The macro (1..=8) that drives each knob, 0 for none.
    pub macros: [usize; 4],
    /// The knob values being played.
    pub live: [f32; 4],
    pub lines: [Line; 2],
    pub combs: [Line; 6],
    pub filters: [[Biquad; 4]; 2],
    pub shift: [[PitchShifter; 2]; 2],
    /// Per channel memory: all-pass, envelope and followers, whatever the pedal needs.
    pub z: [[f32; 8]; 2],
    pub phase: f32,
    pub env: f32,
    pub count: f32,
}

impl Slot {
    pub fn new(sr: f32) -> Self {
        let delay = || Line::new((MAX_DELAY * sr) as usize + 8);
        let comb = || Line::new((0.06 * sr) as usize);
        Self {
            id: 0,
            on: true,
            knobs: [0.0; 4],
            macros: [0; 4],
            live: [0.0; 4],
            lines: [delay(), delay()],
            combs: [comb(), comb(), comb(), comb(), comb(), comb()],
            filters: [[Biquad::unity(); 4]; 2],
            shift: Default::default(),
            z: [[0.0; 8]; 2],
            phase: 0.0,
            env: 0.0,
            count: 0.0,
        }
    }

    pub fn info(&self) -> Option<&'static super::pedals::PedalInfo> {
        PEDALS.get(self.id.checked_sub(1)?)
    }

    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.combs.iter_mut().for_each(Line::clear);
        for f in self.filters.iter_mut().flatten() {
            *f = f.cleared();
        }
        self.shift = Default::default();
        self.z = [[0.0; 8]; 2];
        self.phase = 0.0;
        self.env = 0.0;
        self.count = 0.0;
    }
}

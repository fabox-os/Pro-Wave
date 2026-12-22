use std::f32::consts::TAU;

/// The shapes of a low-frequency oscillator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave {
    Sine,
    Triangle,
    SawUp,
    SawDown,
    Square,
    /// A new random value at every cycle.
    Random,
}

impl Wave {
    /// The names, in the order of [`Wave::from_index`].
    pub const NAMES: [&'static str; 6] =
        ["Sine", "Triangle", "Saw Up", "Saw Down", "Square", "Random"];

    pub fn from_index(i: f32) -> Wave {
        match i.round() as i32 {
            1 => Wave::Triangle,
            2 => Wave::SawUp,
            3 => Wave::SawDown,
            4 => Wave::Square,
            5 => Wave::Random,
            _ => Wave::Sine,
        }
    }

    /// The value (-1 to 1) at phase `x` in 0..1 (a random wave has none of its own: 0).
    pub fn value(self, x: f32) -> f32 {
        let x = x - x.floor();
        match self {
            Wave::Sine => (x * TAU).sin(),
            Wave::Triangle => {
                if x < 0.25 {
                    4.0 * x
                } else if x < 0.75 {
                    2.0 - 4.0 * x
                } else {
                    4.0 * x - 4.0
                }
            }
            Wave::SawUp => 2.0 * x - 1.0,
            Wave::SawDown => 1.0 - 2.0 * x,
            Wave::Square => {
                if x < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Wave::Random => 0.0,
        }
    }
}

/// A free-running low-frequency oscillator.
#[derive(Clone, Copy, Debug)]
pub struct Lfo {
    phase: f32,
    step: f32,
    held: f32,
    seed: u32,
}

impl Default for Lfo {
    fn default() -> Self {
        Self {
            phase: 0.0,
            step: 0.0,
            held: 0.0,
            seed: 0x2545_F491,
        }
    }
}

impl Lfo {
    pub fn set_rate(&mut self, hz: f32, sr: f32) {
        self.step = (hz / sr).clamp(0.0, 0.5);
    }

    /// The phase, 0..1.
    pub fn phase(&self) -> f32 {
        self.phase
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.held = 0.0;
    }

    /// Moves one sample on.
    #[inline]
    pub fn advance(&mut self) {
        self.phase += self.step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            self.held = self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
        }
    }

    /// The value now with `wave`, offset by `offset` cycles.
    #[inline]
    pub fn value(&self, wave: Wave, offset: f32) -> f32 {
        if wave == Wave::Random {
            self.held
        } else {
            wave.value(self.phase + offset)
        }
    }
}

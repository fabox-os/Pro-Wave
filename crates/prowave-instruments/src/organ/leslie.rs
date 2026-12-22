//! The rotating speaker: a horn for the highs and a drum for the lows, each turning with its
//! own inertia, heard by two microphones. Turning brings Doppler (a moving delay) and
//! loudness changes.
use crate::delay::Delay;
use crate::dsp::{sine, wrap};
use crate::filter::{OnePole, Svf, SvfCoefs};

/// Where each rotor should turn, in Hz.
#[derive(Clone, Copy)]
pub struct Speeds {
    pub horn: f32,
    pub drum: f32,
    /// How fast they get there, 1 being a real cabinet.
    pub accel: f32,
}

struct Rotor {
    line: Delay,
    phase: f32,
    /// The speed it turns at now.
    hz: f32,
    /// Seconds to spin up and to run down.
    up: f32,
    down: f32,
    /// How far the sound source swings, in seconds of delay.
    swing: f32,
    tremolo: f32,
}

impl Rotor {
    fn new(sr: f32, up: f32, down: f32, swing: f32, tremolo: f32) -> Self {
        Self {
            line: Delay::new((sr * 0.01) as usize),
            phase: 0.0,
            hz: 0.0,
            up,
            down,
            swing,
            tremolo,
        }
    }

    /// The sound of `x` turning towards `target` Hz, at the two microphones.
    fn tick(&mut self, x: f32, target: f32, accel: f32, spread: f32, sr: f32) -> (f32, f32) {
        let tau = if target > self.hz { self.up } else { self.down };
        self.hz += (target - self.hz) / (tau / accel.max(0.05) * sr);
        self.phase = wrap(self.phase + self.hz / sr);
        self.line.push(x);
        let mic = |offset: f32| {
            let s = sine(self.phase + offset);
            let delay = (0.0012 + self.swing * s) * sr;
            let gain = 1.0 + self.tremolo * sine(self.phase + offset + 0.25);
            self.line.read(delay) * gain
        };
        (mic(0.0), mic(spread * 0.5))
    }
}

pub struct Leslie {
    split: Svf,
    horn: Rotor,
    drum: Rotor,
    horn_tone: OnePole,
    sr: f32,
}

impl Leslie {
    pub fn new(sr: f32) -> Self {
        Self {
            split: Svf::default(),
            horn: Rotor::new(sr, 0.25, 0.6, 0.0005, 0.35),
            drum: Rotor::new(sr, 1.4, 1.8, 0.0003, 0.2),
            horn_tone: OnePole::default(),
            sr,
        }
    }

    /// The rates the rotors turn at now, in Hz.
    pub fn rates(&self) -> (f32, f32) {
        (self.horn.hz, self.drum.hz)
    }

    pub fn tick(&mut self, x: f32, speed: Speeds, spread: f32) -> (f32, f32) {
        let c = SvfCoefs::new(800.0, 0.0, self.sr);
        let split = self.split.tick(x, &c);
        let top = self
            .horn_tone
            .low(split.high, OnePole::coeff(6_000.0, self.sr));
        let (hl, hr) = self
            .horn
            .tick(top, speed.horn, speed.accel, spread, self.sr);
        let (dl, dr) = self
            .drum
            .tick(split.low, speed.drum, speed.accel, spread * 0.5, self.sr);
        (hl + dl, hr + dr)
    }
}

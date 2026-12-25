//! Small shared building blocks: band-limited oscillators, noise and unit helpers.
use std::f32::consts::TAU;

/// Frequency of a MIDI note with A4 at `a4` Hz.
pub fn note_hz(note: f32, a4: f32) -> f32 {
    a4 * ((note - 69.0) / 12.0).exp2()
}

pub fn db_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Keeps a phase in 0..1.
pub fn wrap(p: f32) -> f32 {
    p - p.floor()
}

fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// A sawtooth at phase `t` (0..1) with `dt` cycles per sample.
pub fn saw(t: f32, dt: f32) -> f32 {
    2.0 * t - 1.0 - poly_blep(t, dt)
}

/// A pulse of width `pw`, without its offset.
pub fn pulse(t: f32, dt: f32, pw: f32) -> f32 {
    let naive = if t < pw { 1.0 } else { -1.0 };
    naive + poly_blep(t, dt) - poly_blep(wrap(t + 1.0 - pw), dt) - (2.0 * pw - 1.0)
}

pub fn triangle(t: f32) -> f32 {
    1.0 - 4.0 * (wrap(t + 0.25) - 0.5).abs()
}

pub fn sine(t: f32) -> f32 {
    (t * TAU).sin()
}

/// A xorshift noise source.
#[derive(Clone, Copy)]
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(2_654_435_761) | 1)
    }

    /// White noise from -1 to 1.
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// A number from 0 to 1.
    pub fn unit(&mut self) -> f32 {
        self.next() * 0.5 + 0.5
    }
}

/// A one-pole smoother for dials moved while notes ring.
#[derive(Clone, Copy, Default)]
pub struct Smooth {
    value: f32,
    coeff: f32,
}

impl Smooth {
    pub fn new(value: f32, sr: f32) -> Self {
        Self {
            value,
            coeff: 1.0 - (-1.0 / (0.01 * sr)).exp(),
        }
    }

    pub fn next(&mut self, target: f32) -> f32 {
        self.value += (target - self.value) * self.coeff;
        self.value
    }
}

/// Soft clipping with unit gain for small signals.
pub fn soft_clip(x: f32) -> f32 {
    if x > 3.0 {
        1.0
    } else if x < -3.0 {
        -1.0
    } else {
        x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
    }
}

/// Drive from 0 (clean) to 1: a soft clipper whose level stays about the same.
pub fn drive(x: f32, amount: f32) -> f32 {
    if amount <= 0.0 {
        return x;
    }
    let pre = 1.0 + amount * 12.0;
    let y = soft_clip(x * pre) / soft_clip(pre * 0.5) * 0.5;
    x + (y - x) * (amount * 4.0).min(1.0)
}

/// Stops a runaway or broken signal from reaching the mix.
pub fn safe(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(-4.0, 4.0)
    } else {
        0.0
    }
}

//! One string as a set of resonating modes (partials). Each mode keeps a rotating pair
//! `(u, v)`: `v` is its displacement and `n * u` its velocity, so objects touching the string
//! at a point can read and push it there.
use std::f32::consts::{PI, TAU};

pub const MAX_MODES: usize = 64;

/// The shape of mode `n` (from 1) at `x` along the string (0 to 1).
fn shape(n: usize, x: f32) -> f32 {
    (PI * n as f32 * x).sin()
}

#[derive(Clone, Copy)]
pub struct Modes {
    u: [f32; MAX_MODES],
    v: [f32; MAX_MODES],
    cos: [f32; MAX_MODES],
    sin: [f32; MAX_MODES],
    decay: [f32; MAX_MODES],
    pub count: usize,
}

/// How the string rings.
#[derive(Clone, Copy)]
pub struct Tuning {
    pub hz: f32,
    pub sample_rate: f32,
    /// Ring time of the fundamental (to -60 dB) in seconds.
    pub ring: f32,
    pub upper_loss: f32,
    pub stiffness: f32,
    /// A damper touching the string at a point: (position, strength).
    pub damper: Option<(f32, f32)>,
}

impl Modes {
    pub fn new() -> Self {
        Self {
            u: [0.0; MAX_MODES],
            v: [0.0; MAX_MODES],
            cos: [1.0; MAX_MODES],
            sin: [0.0; MAX_MODES],
            decay: [0.0; MAX_MODES],
            count: 0,
        }
    }

    pub fn clear(&mut self) {
        self.u = [0.0; MAX_MODES];
        self.v = [0.0; MAX_MODES];
    }

    /// Works out the modes; `bend` multiplies every frequency.
    pub fn tune(&mut self, t: &Tuning, wanted: usize, bend: f32) {
        let base = 1.0 / (1.0 + t.stiffness).sqrt();
        let mut count = 0;
        for i in 0..wanted.min(MAX_MODES) {
            let n = (i + 1) as f32;
            let hz = n * t.hz * bend * (1.0 + t.stiffness * n * n).sqrt() * base;
            if hz >= t.sample_rate * 0.45 {
                break;
            }
            let loss = 1.0 + t.upper_loss * (hz / t.hz - 1.0).max(0.0) * (t.hz / 150.0).sqrt();
            let mut ring = t.ring / loss;
            if let Some((at, amount)) = t.damper {
                ring /= 1.0 + amount * 60.0 * shape(i + 1, at).powi(2);
            }
            let r = (-6.9 / (ring.max(0.002) * t.sample_rate)).exp();
            let (s, c) = (TAU * hz / t.sample_rate).sin_cos();
            self.cos[i] = c;
            self.sin[i] = s;
            self.decay[i] = r;
            count = i + 1;
        }
        for i in count..self.count {
            self.u[i] = 0.0;
            self.v[i] = 0.0;
        }
        self.count = count;
    }

    /// Plucks at `at`: the string starts held in a triangle; a soft plectrum rounds it.
    pub fn pluck(&mut self, at: f32, amount: f32, softness: f32) {
        for i in 0..self.count {
            let n = (i + 1) as f32;
            let soft = (-(n * softness * 0.12).powi(2)).exp();
            self.v[i] += amount * soft * shape(i + 1, at) / (n * n * 2.0 * at * (1.0 - at));
        }
    }

    /// Strikes at `at` with a hammer `softness` wide.
    pub fn strike(&mut self, at: f32, amount: f32, softness: f32) {
        for i in 0..self.count {
            let n = (i + 1) as f32;
            let soft = (-(n * (0.03 + softness * 0.15)).powi(2)).exp();
            self.u[i] += amount * soft * shape(i + 1, at) / n;
        }
    }

    pub fn velocity_at(&self, at: f32) -> f32 {
        (0..self.count)
            .map(|i| (i + 1) as f32 * self.u[i] * shape(i + 1, at))
            .sum()
    }

    pub fn displacement_at(&self, at: f32) -> f32 {
        (0..self.count).map(|i| self.v[i] * shape(i + 1, at)).sum()
    }

    /// A push on the string at `at`.
    pub fn push(&mut self, at: f32, force: f32) {
        for i in 0..self.count {
            self.u[i] += force * shape(i + 1, at) / (i + 1) as f32;
        }
    }

    /// A push by something wide (a bow, a breath), which moves the upper partials less.
    pub fn push_wide(&mut self, at: f32, force: f32) {
        for i in 0..self.count {
            let n = (i + 1) as f32;
            self.u[i] += force * shape(i + 1, at) / (n * n * n * n);
        }
    }

    /// Advances one sample.
    pub fn step(&mut self) {
        for i in 0..self.count {
            let (u, v) = (self.u[i], self.v[i]);
            self.u[i] = (self.cos[i] * u - self.sin[i] * v) * self.decay[i];
            self.v[i] = (self.sin[i] * u + self.cos[i] * v) * self.decay[i];
        }
    }

    /// Makes every mode die out faster by `factor` per sample.
    pub fn damp(&mut self, factor: f32) {
        for i in 0..self.count {
            self.u[i] *= factor;
            self.v[i] *= factor;
        }
    }

    pub fn energy(&self) -> f32 {
        (0..self.count)
            .map(|i| self.u[i] * self.u[i] + self.v[i] * self.v[i])
            .sum()
    }

    /// Keeps a broken or runaway state from going on.
    pub fn guard(&mut self) {
        let e = self.energy();
        if !e.is_finite() || e > 100.0 {
            self.clear();
        }
    }
}

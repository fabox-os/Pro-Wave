/// The linear gain of a level in dB (-96 dB and below is silence).
#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    if db <= -95.9 {
        0.0
    } else {
        10f32.powf(db / 20.0)
    }
}

/// The level in dB of a linear gain (floor -120 dB).
#[inline]
pub fn gain_to_db(g: f32) -> f32 {
    20.0 * g.abs().max(1e-6).log10()
}

#[inline]
pub fn finite_or_zero(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

/// The coefficient of a one-pole smoother with time constant `ms`.
#[inline]
pub fn one_pole(ms: f32, sr: f32) -> f32 {
    1.0 - (-1.0 / (ms.max(0.01) * 0.001 * sr)).exp()
}

/// A value that moves to its target without clicks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Smooth {
    now: f32,
    target: f32,
    k: f32,
    set: bool,
}

impl Smooth {
    /// The smoother's time constant.
    pub fn time(&mut self, ms: f32, sr: f32) {
        self.k = one_pole(ms, sr);
    }

    /// Aims at `v`; the first target is taken at once.
    pub fn aim(&mut self, v: f32) {
        self.target = v;
        if !self.set {
            self.now = v;
            self.set = true;
        }
    }

    #[inline]
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f32 {
        self.now += (self.target - self.now) * self.k;
        self.now
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn reset(&mut self) {
        self.now = self.target;
    }
}

/// A peak follower with separate attack and release times.
#[derive(Clone, Copy, Debug, Default)]
pub struct Follower {
    env: f32,
    up: f32,
    down: f32,
}

impl Follower {
    pub fn times(&mut self, attack_ms: f32, release_ms: f32, sr: f32) {
        self.up = one_pole(attack_ms, sr);
        self.down = one_pole(release_ms, sr);
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let a = x.abs();
        let k = if a > self.env { self.up } else { self.down };
        self.env += (a - self.env) * k;
        self.env
    }

    pub fn reset(&mut self) {
        self.env = 0.0;
    }
}

//! A zero-delay-feedback state variable filter (Zavalishin's topology).

#[derive(Clone, Copy, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
}

#[derive(Clone, Copy, Default)]
pub struct SvfCoefs {
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
}

impl SvfCoefs {
    /// Cutoff `hz` and resonance `res` (0..1) at `sr`.
    pub fn new(hz: f32, res: f32, sr: f32) -> Self {
        let g = (std::f32::consts::PI * hz.clamp(10.0, sr * 0.45) / sr).tan();
        let k = 2.0 - 1.96 * res.clamp(0.0, 1.0);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        Self {
            k,
            a1,
            a2,
            a3: g * a2,
        }
    }
}

/// The outputs of one filtered sample.
pub struct SvfOut {
    pub low: f32,
    pub band: f32,
    pub high: f32,
}

impl Svf {
    pub fn tick(&mut self, x: f32, c: &SvfCoefs) -> SvfOut {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        if !(self.ic1.is_finite() && self.ic2.is_finite()) {
            *self = Self::default();
        }
        SvfOut {
            low: v2,
            band: v1,
            high: x - c.k * v1 - v2,
        }
    }

    /// The filter as `mode`: 0 lowpass, 1 highpass, 2 bandpass, 3 band reject, 4 peak.
    pub fn mode(&mut self, x: f32, c: &SvfCoefs, mode: usize) -> f32 {
        let o = self.tick(x, c);
        match mode {
            1 => o.high,
            2 => o.band,
            3 => o.low + o.high,
            4 => o.low - o.high,
            _ => o.low,
        }
    }
}

/// A one-pole lowpass.
#[derive(Clone, Copy, Default)]
pub struct OnePole {
    z: f32,
}

impl OnePole {
    /// The coefficient of a cutoff at `hz`.
    pub fn coeff(hz: f32, sr: f32) -> f32 {
        1.0 - (-std::f32::consts::TAU * hz.clamp(1.0, sr * 0.45) / sr).exp()
    }

    pub fn low(&mut self, x: f32, a: f32) -> f32 {
        self.z += (x - self.z) * a;
        if !self.z.is_finite() {
            self.z = 0.0;
        }
        self.z
    }
}

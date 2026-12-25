use std::f32::consts::TAU;

/// One biquad filter (RBJ cookbook), per channel state in transposed direct form II.
#[derive(Clone, Copy, Debug, Default)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    LowShelf,
    HighShelf,
    Peak,
    Low,
    High,
    Band,
}

impl Biquad {
    pub fn unity() -> Self {
        Self {
            b0: 1.0,
            ..Self::default()
        }
    }

    pub fn make(shape: Shape, freq: f32, q: f32, gain_db: f32, sr: f32) -> Self {
        let f = freq.clamp(10.0, sr * 0.45);
        let w = TAU * f / sr;
        let (sin, cos) = (w.sin(), w.cos());
        let q = q.max(0.1);
        let alpha = sin / (2.0 * q);
        let a = 10f32.powf(gain_db / 40.0);
        let (b0, b1, b2, a0, a1, a2) = match shape {
            Shape::Peak => (
                1.0 + alpha * a,
                -2.0 * cos,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cos,
                1.0 - alpha / a,
            ),
            Shape::LowShelf => {
                let s = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) - (a - 1.0) * cos + s),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                    a * ((a + 1.0) - (a - 1.0) * cos - s),
                    (a + 1.0) + (a - 1.0) * cos + s,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                    (a + 1.0) + (a - 1.0) * cos - s,
                )
            }
            Shape::HighShelf => {
                let s = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) + (a - 1.0) * cos + s),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                    a * ((a + 1.0) + (a - 1.0) * cos - s),
                    (a + 1.0) - (a - 1.0) * cos + s,
                    2.0 * ((a - 1.0) - (a + 1.0) * cos),
                    (a + 1.0) - (a - 1.0) * cos - s,
                )
            }
            Shape::Low => (
                (1.0 - cos) * 0.5,
                1.0 - cos,
                (1.0 - cos) * 0.5,
                1.0 + alpha,
                -2.0 * cos,
                1.0 - alpha,
            ),
            Shape::High => (
                (1.0 + cos) * 0.5,
                -(1.0 + cos),
                (1.0 + cos) * 0.5,
                1.0 + alpha,
                -2.0 * cos,
                1.0 - alpha,
            ),
            Shape::Band => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cos, 1.0 - alpha),
        };
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            ..Self::default()
        }
    }

    /// A first-order low or high pass (6 dB per octave), for the odd slopes of an EQ.
    pub fn first_order(high: bool, freq: f32, sr: f32) -> Self {
        let f = freq.clamp(10.0, sr * 0.45);
        let k = (std::f32::consts::PI * f / sr).tan();
        let norm = 1.0 / (1.0 + k);
        let (b0, b1) = if high {
            (norm, -norm)
        } else {
            (k * norm, k * norm)
        };
        Self {
            b0,
            b1,
            a1: (k - 1.0) * norm,
            ..Self::default()
        }
    }

    /// The new filter with the old one's memory, so a knob that turns does not click.
    pub fn retuned(self, new: Biquad) -> Biquad {
        Biquad {
            z1: self.z1,
            z2: self.z2,
            ..new
        }
    }

    /// The same filter with its memory cleared.
    pub fn cleared(self) -> Self {
        Self {
            z1: 0.0,
            z2: 0.0,
            ..self
        }
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    /// Gain in dB at `freq`.
    pub fn response_db(&self, freq: f32, sr: f32) -> f32 {
        let w = TAU * freq.clamp(1.0, sr * 0.5) / sr;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let nr = self.b0 + self.b1 * c1 + self.b2 * c2;
        let ni = -(self.b1 * s1 + self.b2 * s2);
        let dr = 1.0 + self.a1 * c1 + self.a2 * c2;
        let di = -(self.a1 * s1 + self.a2 * s2);
        let num = nr * nr + ni * ni;
        let den = (dr * dr + di * di).max(1e-20);
        10.0 * (num / den).max(1e-20).log10()
    }
}

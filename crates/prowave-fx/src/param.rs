/// One parameter of an effect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParamInfo {
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: &'static str,
    /// The slider moves in equal steps of the logarithm (frequencies, times).
    pub log: bool,
}

impl ParamInfo {
    /// The value at position `n` (0..=1) along the range (equal steps of the logarithm for
    /// a `log` parameter).
    pub fn from_norm(&self, n: f32) -> f32 {
        let n = if n.is_finite() {
            n.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if self.log && self.min > 0.0 {
            self.min * (self.max / self.min).powf(n)
        } else {
            self.min + (self.max - self.min) * n
        }
    }

    /// The position (0..=1) of `v` along the range; the inverse of [`ParamInfo::from_norm`].
    pub fn to_norm(&self, v: f32) -> f32 {
        let v = if v.is_finite() {
            v.clamp(self.min, self.max)
        } else {
            self.default
        };
        let n = if self.log && self.min > 0.0 {
            (v / self.min).ln() / (self.max / self.min).ln()
        } else {
            (v - self.min) / (self.max - self.min)
        };
        n.clamp(0.0, 1.0)
    }
}

/// A linear parameter.
pub const fn p(
    name: &'static str,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
) -> ParamInfo {
    ParamInfo {
        name,
        min,
        max,
        default,
        unit,
        log: false,
    }
}

/// A logarithmic parameter (frequencies, times).
pub const fn pl(
    name: &'static str,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
) -> ParamInfo {
    ParamInfo {
        name,
        min,
        max,
        default,
        unit,
        log: true,
    }
}

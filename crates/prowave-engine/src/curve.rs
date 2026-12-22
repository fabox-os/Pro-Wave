//! The shape of a stretch between two automation points: a single bend (`curve`), or two
//! Bezier handles (Logic: the two handles of an automation curve).
//!
//! Every shape goes from (0, 0) to (1, 1): `t` is the share of the stretch's time gone by and
//! the result is the share of the way from the first value to the second.

/// The two control handles of a Bezier stretch, in the stretch's own box: `x` is the share of
/// its time, `y` the share of the way from its first value to its second. Both are 0..=1, so
/// the curve never goes back in time nor past either value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Handles {
    /// The handle by the first point.
    pub x1: f32,
    pub y1: f32,
    /// The handle by the second point.
    pub x2: f32,
    pub y2: f32,
}

impl Handles {
    /// Handles that make a straight line.
    pub const LINE: Handles = Handles {
        x1: 1.0 / 3.0,
        y1: 1.0 / 3.0,
        x2: 2.0 / 3.0,
        y2: 2.0 / 3.0,
    };

    /// The handles with every number finite and in range.
    pub fn sanitized(self) -> Self {
        let ok = |v: f32, d: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { d };
        Self {
            x1: ok(self.x1, Self::LINE.x1),
            y1: ok(self.y1, Self::LINE.y1),
            x2: ok(self.x2, Self::LINE.x2),
            y2: ok(self.y2, Self::LINE.y2),
        }
    }

    /// The share of the way at share `t` of the time. Allocation free, a fixed number of
    /// steps (safe to call for every sample).
    pub fn shape(self, t: f32) -> f32 {
        let h = self.sanitized();
        let t = f64::from(t.clamp(0.0, 1.0));
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        let bez = |s: f64, a: f64, b: f64| {
            let u = 1.0 - s;
            3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
        };
        // x(s) never decreases, so halving the interval finds the s of this time.
        let (mut lo, mut hi) = (0.0f64, 1.0f64);
        for _ in 0..26 {
            let mid = 0.5 * (lo + hi);
            if bez(mid, f64::from(h.x1), f64::from(h.x2)) < t {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        bez(0.5 * (lo + hi), f64::from(h.y1), f64::from(h.y2)) as f32
    }
}

/// How far along a bent stretch the value is when a straight one would be at `t` (0..=1):
/// `curve` above 0 starts slowly, below 0 starts fast; -1..=1.
pub fn curve_shape(t: f32, curve: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c = if curve.is_finite() {
        curve.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    if c > 0.0 {
        t.powf(1.0 + 4.0 * c)
    } else if c < 0.0 {
        1.0 - (1.0 - t).powf(1.0 - 4.0 * c)
    } else {
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_on_the_line_are_a_straight_line() {
        for t in [0.0, 0.1, 0.25, 0.5, 0.9, 1.0] {
            assert!((Handles::LINE.shape(t) - t).abs() < 1e-4, "{t}");
        }
    }

    #[test]
    fn two_handles_make_an_s_curve_a_single_bend_cannot() {
        // Flat at both ends, steep in the middle.
        let s = Handles {
            x1: 0.6,
            y1: 0.0,
            x2: 0.4,
            y2: 1.0,
        };
        assert!(s.shape(0.2) < 0.1, "{}", s.shape(0.2));
        assert!((s.shape(0.5) - 0.5).abs() < 1e-3);
        assert!(s.shape(0.8) > 0.9, "{}", s.shape(0.8));
        // It never goes back.
        let mut last = 0.0;
        for i in 0..=200 {
            let v = s.shape(i as f32 / 200.0);
            assert!(v >= last - 1e-6, "{i}: {v} {last}");
            last = v;
        }
    }

    #[test]
    fn broken_handles_are_made_safe() {
        let h = Handles {
            x1: f32::NAN,
            y1: 7.0,
            x2: -3.0,
            y2: f32::INFINITY,
        }
        .sanitized();
        assert_eq!((h.y1, h.x2), (1.0, 0.0));
        assert!(h.x1.is_finite() && h.y2.is_finite());
    }
}

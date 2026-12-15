//! Fader and meter scales measured on a Logic Pro X screenshot (fractions of the travel, from the top).

/// Fader marks: (dB, fraction from the top). +6 dB is the top, 0 dB sits at 25.7 % of the travel.
/// Values below -6 dB are interpolated by eye from the capture, not measured.
pub const FADER_MARKS: [(f32, f32); 11] = [
    (6.0, 0.0),
    (3.0, 0.129),
    (0.0, 0.257),
    (-3.0, 0.386),
    (-6.0, 0.515),
    (-10.0, 0.60),
    (-15.0, 0.70),
    (-20.0, 0.77),
    (-30.0, 0.86),
    (-40.0, 0.93),
    (-60.0, 1.0),
];

/// Meter scale labels: (label in dB below 0, fraction from the top), read off the capture.
pub const METER_MARKS: [(u8, f32); 15] = [
    (0, 0.0),
    (3, 0.066),
    (6, 0.135),
    (9, 0.198),
    (12, 0.267),
    (15, 0.333),
    (18, 0.40),
    (21, 0.472),
    (24, 0.538),
    (30, 0.627),
    (35, 0.703),
    (40, 0.779),
    (45, 0.845),
    (50, 0.917),
    (60, 1.0),
];

/// 0 (bottom, -60 dB and below) to 1 (top, +6 dB).
pub fn db_to_frac(db: f32) -> f32 {
    if db >= FADER_MARKS[0].0 {
        return 1.0;
    }
    for w in FADER_MARKS.windows(2) {
        let ((hi, top), (lo, bottom)) = (w[0], w[1]);
        if db >= lo {
            return 1.0 - (top + (hi - db) / (hi - lo) * (bottom - top));
        }
    }
    0.0
}

pub fn frac_to_db(f: f32) -> f32 {
    let from_top = 1.0 - f.clamp(0.0, 1.0);
    for w in FADER_MARKS.windows(2) {
        let ((hi, top), (lo, bottom)) = (w[0], w[1]);
        if from_top <= bottom {
            return hi + (from_top - top) / (bottom - top) * (lo - hi);
        }
    }
    FADER_MARKS[FADER_MARKS.len() - 1].0
}

/// Meter fill for a level in dBFS: 0 at the bottom (-60 and below), 1 at the top (0 dBFS).
pub fn meter_frac(level_db: f32) -> f32 {
    let below = (-level_db).max(0.0);
    for w in METER_MARKS.windows(2) {
        let ((a, ta), (b, tb)) = (w[0], w[1]);
        if below <= b as f32 {
            let t = (below - a as f32) / (b - a) as f32;
            return 1.0 - (ta + t * (tb - ta));
        }
    }
    0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_db_is_a_quarter_down_the_travel() {
        assert!((db_to_frac(0.0) - 0.743).abs() < 1e-3);
        assert_eq!(db_to_frac(6.0), 1.0);
        assert_eq!(db_to_frac(-60.0), 0.0);
    }

    #[test]
    fn law_is_strictly_monotonic() {
        let mut last = f32::MAX;
        for k in (-600..=60).rev() {
            let f = db_to_frac(k as f32 / 10.0);
            assert!(f <= last + 1e-6, "{k}");
            last = f;
        }
    }

    #[test]
    fn round_trip_is_stable() {
        for k in 1..100 {
            let f = k as f32 / 100.0;
            assert!((db_to_frac(frac_to_db(f)) - f).abs() < 1e-3, "frac {f}");
        }
    }

    #[test]
    fn clamps_outside_the_scale() {
        assert_eq!(db_to_frac(12.0), 1.0);
        assert_eq!(db_to_frac(-90.0), 0.0);
        assert_eq!(frac_to_db(0.0), -60.0);
    }

    #[test]
    fn meter_fills_from_the_bottom() {
        assert_eq!(meter_frac(0.0), 1.0);
        assert_eq!(meter_frac(-60.0), 0.0);
        assert!((meter_frac(-24.0) - 0.462).abs() < 1e-3);
        assert!(meter_frac(-12.0) > meter_frac(-18.0));
    }
}

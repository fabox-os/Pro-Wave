//! What the raw numbers of the parameters mean. The curves are the measurements published with
//! the ConvertWithMoss project; they were not checked against Logic itself here.

/// An envelope time (0 to 127) in seconds: 10 s at the top, following the fourth power.
pub fn envelope_seconds(raw: i16) -> f32 {
    let x = f32::from(raw.clamp(0, 127)) / 127.0;
    10.0 * x * x * x * x
}

/// An LFO rate as a frequency in Hz. Values under 34 are note lengths, taken at 120 BPM; 34 is
/// "DC" (the LFO stands still), given as `None`.
pub fn lfo_rate_hz(raw: i16) -> Option<f32> {
    /// Note lengths as fractions of a whole note.
    const SYNC: [f32; 34] = [
        1.0 / 192.0,
        1.0 / 64.0,
        1.0 / 96.0,
        1.0 / 32.0,
        1.0 / 48.0,
        3.0 / 64.0,
        1.0 / 16.0,
        1.0 / 12.0,
        3.0 / 32.0,
        1.0 / 8.0,
        1.0 / 6.0,
        3.0 / 16.0,
        1.0 / 4.0,
        1.0 / 3.0,
        3.0 / 8.0,
        1.0 / 2.0,
        2.0 / 3.0,
        3.0 / 4.0,
        1.0,
        4.0 / 3.0,
        3.0 / 2.0,
        2.0,
        3.0,
        4.0,
        5.0,
        6.0,
        8.0,
        10.0,
        12.0,
        16.0,
        20.0,
        24.0,
        28.0,
        32.0,
    ];
    const RAW: [f32; 8] = [35.0, 48.0, 64.0, 80.0, 98.0, 110.0, 118.0, 127.0];
    const HZ: [f32; 8] = [0.12, 0.27, 0.68, 1.72, 4.8, 9.7, 15.5, 35.0];
    match raw {
        i16::MIN..=-1 => Some(4.8),
        // A whole note is two seconds at 120 BPM.
        0..=33 => Some(1.0 / (2.0 * SYNC[raw as usize])),
        34 => None,
        _ => {
            let value = f32::from(raw).min(RAW[7]);
            let i = (0..7).find(|&i| value <= RAW[i + 1]).unwrap_or(6);
            let t = (value - RAW[i]) / (RAW[i + 1] - RAW[i]);
            Some((HZ[i].ln() + t * (HZ[i + 1].ln() - HZ[i].ln())).exp())
        }
    }
}

/// A pitch modulation amount (-1000 to 1000) in cents (up to ±1200).
pub fn pitch_mod_cents(raw: i16) -> f32 {
    const RAW: [f32; 12] = [
        0.0, 50.0, 100.0, 250.0, 343.0, 500.0, 520.0, 572.0, 750.0, 896.0, 921.0, 1000.0,
    ];
    const CENTS: [f32; 12] = [
        0.0, 5.0, 11.0, 32.0, 50.0, 92.0, 100.0, 120.0, 240.0, 500.0, 600.0, 1200.0,
    ];
    let value = f32::from(raw).abs().min(1000.0);
    let i = (0..11).find(|&i| value <= RAW[i + 1]).unwrap_or(10);
    let t = (value - RAW[i]) / (RAW[i + 1] - RAW[i]);
    (CENTS[i] + t * (CENTS[i + 1] - CENTS[i])).copysign(f32::from(raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_times_follow_the_fourth_power() {
        assert_eq!(envelope_seconds(0), 0.0);
        assert!((envelope_seconds(127) - 10.0).abs() < 1e-6);
        assert!((envelope_seconds(53) - 0.303).abs() < 0.003);
        assert!((envelope_seconds(94) - 3.0).abs() < 0.03);
        assert_eq!(envelope_seconds(-5), 0.0);
    }

    #[test]
    fn lfo_rates_are_hz_note_lengths_or_still() {
        assert!((lfo_rate_hz(98).unwrap_or(0.0) - 4.8).abs() < 1e-3);
        assert!((lfo_rate_hz(127).unwrap_or(0.0) - 35.0).abs() < 1e-2);
        // A quarter note at 120 BPM is half a second.
        assert!((lfo_rate_hz(12).unwrap_or(0.0) - 2.0).abs() < 1e-3);
        assert_eq!(lfo_rate_hz(34), None);
        let between = lfo_rate_hz(56).unwrap_or(0.0);
        assert!(between > 0.27 && between < 0.68, "{between}");
    }

    #[test]
    fn pitch_amounts_are_fine_near_zero_and_an_octave_at_the_ends() {
        assert_eq!(pitch_mod_cents(0), 0.0);
        assert_eq!(pitch_mod_cents(520), 100.0);
        assert_eq!(pitch_mod_cents(-1000), -1200.0);
        assert!((pitch_mod_cents(75) - 8.0).abs() < 1e-4);
    }
}

//! The level of a bounce, as Logic's Normalize pop-up has it: Off, Overload Protection Only, On.

/// What happens to the level of the rendered signal before it is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Normalize {
    /// Written as rendered. Integer files clip what is over full scale.
    Off,
    /// Turned down only when a sample is over full scale, so nothing clips.
    #[default]
    OverloadProtection,
    /// Turned up or down so that the highest sample is at full scale.
    On,
}

/// The largest absolute sample; values that are not finite count as silence.
pub fn peak(samples: &[f32]) -> f32 {
    samples
        .iter()
        .filter(|s| s.is_finite())
        .fold(0.0, |m, s| m.max(s.abs()))
}

/// Scales `samples` as `mode` asks and returns the gain applied (1.0 when nothing changed).
/// All channels get the same gain. Silence is left alone.
pub fn normalize(samples: &mut [f32], mode: Normalize) -> f32 {
    let peak = peak(samples);
    let wanted = match mode {
        Normalize::Off => false,
        Normalize::OverloadProtection => peak > 1.0,
        Normalize::On => peak > 0.0,
    };
    if !wanted {
        return 1.0;
    }
    let gain = 1.0 / peak;
    for s in samples {
        *s *= gain;
    }
    gain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(peak_in: f32, mode: Normalize) -> (f32, f32) {
        let mut x = [0.0, peak_in / 2.0, -peak_in, f32::NAN];
        let gain = normalize(&mut x, mode);
        (peak(&x), gain)
    }

    #[test]
    fn off_never_changes_the_level() {
        assert_eq!(run(1.6, Normalize::Off), (1.6, 1.0));
        assert_eq!(run(0.1, Normalize::Off), (0.1, 1.0));
    }

    #[test]
    fn overload_protection_only_turns_down_what_is_over_full_scale() {
        let (peak, gain) = run(2.0, Normalize::OverloadProtection);
        assert_eq!((peak, gain), (1.0, 0.5));
        assert_eq!(run(0.25, Normalize::OverloadProtection), (0.25, 1.0));
        assert_eq!(run(1.0, Normalize::OverloadProtection), (1.0, 1.0));
    }

    #[test]
    fn on_brings_the_peak_to_full_scale_in_both_directions() {
        assert_eq!(run(0.25, Normalize::On), (1.0, 4.0));
        assert_eq!(run(4.0, Normalize::On), (1.0, 0.25));
    }

    #[test]
    fn silence_stays_silent() {
        let mut x = [0.0; 4];
        assert_eq!(normalize(&mut x, Normalize::On), 1.0);
        assert_eq!(x, [0.0; 4]);
    }
}

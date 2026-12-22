//! The step sequencer's clock: which step of the pattern starts at a position of the song.

/// The number (from the start of the song) of the step that has started at `beat`, with
/// every second step late by `swing` (0 to 1) of half a step.
pub fn step_at(beat: f64, step_beats: f64, swing: f64) -> i64 {
    let pos = beat / step_beats.max(1e-3);
    let n = pos.floor() as i64;
    let late = if n.rem_euclid(2) == 1 {
        swing.clamp(0.0, 1.0) * 0.5
    } else {
        0.0
    };
    if pos - (n as f64) < late {
        n - 1
    } else {
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swing_delays_every_second_step() {
        assert_eq!(step_at(0.24, 0.25, 0.0), 0);
        assert_eq!(step_at(0.25, 0.25, 0.0), 1);
        assert_eq!(step_at(0.30, 0.25, 0.5), 0);
        assert_eq!(step_at(0.32, 0.25, 0.5), 1);
        assert_eq!(step_at(0.50, 0.25, 0.5), 2);
    }
}

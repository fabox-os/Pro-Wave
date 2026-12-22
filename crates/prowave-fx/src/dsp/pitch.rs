use super::Line;
use std::f32::consts::PI;

/// The frequency ratio of a transposition in semitones.
pub fn ratio_of(semitones: f32) -> f32 {
    2f32.powf(semitones / 12.0)
}

/// Transposes by reading a delay line at a different speed: two heads, half a window apart,
/// crossfaded so that neither jumps while it is heard.
#[derive(Clone, Copy, Debug, Default)]
pub struct PitchShifter {
    phase: f32,
}

impl PitchShifter {
    /// The samples `base` samples behind in `line`, transposed by `ratio` (1 is unchanged),
    /// with a crossfade window of `window` samples. `base` is where the middle of the window
    /// sits.
    #[inline]
    pub fn read(&mut self, line: &Line, base: f32, ratio: f32, window: f32) -> f32 {
        if (ratio - 1.0).abs() < 1e-4 {
            return line.read(base);
        }
        let window = window.max(8.0);
        self.phase += (1.0 - ratio) / window;
        self.phase -= self.phase.floor();
        let mut out = 0.0;
        for head in [0.0, 0.5] {
            let x = self.phase + head;
            let x = x - x.floor();
            let gain = (x * PI).sin();
            let delay = base + (x - 0.5) * window;
            out += line.read(delay.max(1.0)) * gain * gain;
        }
        out
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
    }
}

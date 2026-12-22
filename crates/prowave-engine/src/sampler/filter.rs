//! The voice filter: a state-variable filter (the topology-preserving form, which stays stable
//! while its cutoff moves), low, high or band pass, one or two stages of 12 dB per octave.

use std::f32::consts::PI;

use super::settings::FilterMode;

/// Coefficients for one cutoff and resonance, shared by the two channels of a voice.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Coeffs {
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
}

impl Coeffs {
    /// `hz` is kept below the Nyquist frequency; `resonance` is 0 to 1.
    pub(crate) fn new(hz: f32, resonance: f32, sr: f32) -> Self {
        let hz = hz.clamp(20.0, sr * 0.45);
        let g = (PI * hz / sr).tan();
        let k = 2.0 - 1.94 * resonance.clamp(0.0, 1.0);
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

/// The memory of one stage of one channel.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Stage {
    ic1: f32,
    ic2: f32,
}

impl Stage {
    #[inline]
    pub(crate) fn process(&mut self, x: f32, c: &Coeffs, mode: FilterMode) -> f32 {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        if !(self.ic1.is_finite() && self.ic2.is_finite()) {
            *self = Stage::default();
            return 0.0;
        }
        match mode {
            FilterMode::LowPass => v2,
            FilterMode::BandPass => c.k * v1,
            FilterMode::HighPass => x - c.k * v1 - v2,
        }
    }
}

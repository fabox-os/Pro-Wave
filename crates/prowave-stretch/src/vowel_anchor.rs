//! Vowel Anchor: keeps the spectral envelope of a voice where it was when the Undertow engine
//! moves the pitch, so a voice shifted up does not sound smaller (Logic: Flex Pitch's formant
//! handling, and the Formant control of the pitch shifters).
//!
//! Each analysis frame's log magnitude is smoothed by liftering its cepstrum (keeping the
//! quefrencies under 2 ms), which gives the envelope. The envelope is then resampled along the
//! frequency axis by the pitch factor and the spectrum weighted by the ratio of the two, at
//! most +20 dB. Above the part the resampling fills, the spectrum is left as it is.
//!
//! Derived from Audacity's `lib-time-and-pitch` (GPL-2.0-or-later), ported to Rust and
//! modified for Pro Wave in November 2026; used here under GPL-3.0-or-later.

use crate::real_fft::{Cpx, RealFft};

/// The default liftering cutoff: 2 ms.
pub(crate) const CUTOFF_QUEFRENCY: f64 = 0.002;
/// The most a weight lifts a bin's amplitude: 100 times. The envelope is corrected by
/// 20 dB at most, which is all formants need and keeps noise from being blown up.
const MAX_WEIGHT: f32 = 100.0;

pub(crate) struct VowelAnchor {
    sample_rate: i32,
    cutoff_quefrency: f64,
    fft: RealFft,
    envelope: Vec<Cpx>,
    cepstrum: Vec<f32>,
    envelope_real: Vec<f32>,
    weights: Vec<f32>,
    resampled: Vec<f32>,
}

impl VowelAnchor {
    pub(crate) fn new(sample_rate: i32, cutoff_quefrency: f64, fft_size: usize) -> Self {
        let bins = fft_size / 2 + 1;
        VowelAnchor {
            sample_rate,
            cutoff_quefrency,
            fft: RealFft::new(fft_size),
            envelope: vec![Cpx::new(0.0, 0.0); bins],
            cepstrum: vec![0.0; fft_size],
            envelope_real: vec![0.0; bins],
            weights: vec![0.0; bins],
            resampled: vec![0.0; bins],
        }
    }

    /// Weights `spectrum` (`fft_size / 2 + 1` bins) so that its envelope moves by `factor` on
    /// the frequency axis. `power` is the squared magnitude of each bin.
    pub(crate) fn process(&mut self, power: &[f32], spectrum: &mut [Cpx], factor: f64) {
        if factor.is_nan() || factor <= 0.0 || self.cutoff_quefrency == 0.0 {
            return;
        }
        let fft_size = self.fft.size();
        let bins = fft_size / 2 + 1;

        // The log of the normalised magnitude (the window is taken to average 1).
        let normalizer = fast_log2(fft_size as f32);
        for (e, &p) in self.envelope.iter_mut().zip(&power[..bins]) {
            *e = Cpx::new(0.5 * fast_log2(p) - normalizer, 0.0);
        }
        // Its cosine transform: the cepstrum.
        self.fft.inverse(&self.envelope, &mut self.cepstrum);
        // Lifter it.
        let cutoff = (f64::from(self.sample_rate) * self.cutoff_quefrency * factor) as i64;
        let half = (fft_size / 2) as i64;
        if cutoff < half {
            let from = (cutoff + 1).max(0) as usize;
            let to = (fft_size as i64 - cutoff).max(0) as usize;
            if from < to {
                self.cepstrum[from..to].fill(0.0);
            }
        }
        // Back to the (smooth) envelope.
        self.fft.forward(&self.cepstrum, &mut self.envelope);
        let n = fft_size as f32;
        for (r, e) in self.envelope_real.iter_mut().zip(&self.envelope) {
            *r = (e.re / n).exp2();
        }
        for (w, &e) in self.weights.iter_mut().zip(&self.envelope_real) {
            *w = if e.is_normal() { 1.0 / e } else { 0.0 };
        }
        let filled = self.resample(fft_size, factor);
        for (w, &e) in self.weights.iter_mut().zip(&self.envelope_real) {
            *w = (e * *w).min(MAX_WEIGHT);
        }
        // Above the resampled part keep the spectrum as it is: it sounds clearer than zero.
        self.weights[filled..].fill(1.0);
        for (s, &w) in spectrum[..bins].iter_mut().zip(&self.weights) {
            *s *= Cpx::new(w, 0.0);
        }
    }

    /// Stretches `envelope_real` along the frequency axis by `factor`, zeroing what is left
    /// over; returns the first bin zeroed.
    fn resample(&mut self, fft_size: usize, factor: f64) -> usize {
        let size = fft_size / 2 + 1;
        let end = size.min((size as f64 * factor) as usize);
        for i in 0..end {
            let pos = i as f64 / factor;
            let int_pos = pos as i32;
            let frac = (f64::from(i as f32) / factor - f64::from(int_pos)) as f32;
            let k = positive_half_index(int_pos, fft_size as i32);
            let l = positive_half_index(int_pos + 1, fft_size as i32);
            self.resampled[i] = (1.0 - frac) * self.envelope_real[k] + frac * self.envelope_real[l];
        }
        self.envelope_real[..end].copy_from_slice(&self.resampled[..end]);
        self.envelope_real[end..size].fill(0.0);
        end
    }
}

/// The bin of the positive half of a symmetric spectrum of `full` bins that `index` maps to.
fn positive_half_index(index: i32, full: i32) -> usize {
    let mut i = if index >= 0 {
        index % full
    } else {
        full - (-index % full)
    };
    if i > full / 2 {
        i = full - i;
    }
    i as usize
}

/// The base-2 logarithm of `x` to about two decimal places, from its exponent bits and a
/// quadratic over the mantissa.
#[allow(clippy::excessive_precision)]
pub(crate) fn fast_log2(x: f32) -> f32 {
    let mut bits = x.to_bits() as i32;
    let mut log2 = (((bits >> 23) & 255) - 128) as f32;
    bits &= !(255 << 23);
    bits += 127 << 23;
    let m = f32::from_bits(bits as u32);
    log2 += ((-0.335_828_781_1_f32) * m + 2.0) * m - 0.658_717_593_166_67_f32;
    log2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positive_half_indices() {
        let got: Vec<usize> = (-3..=4).map(|i| positive_half_index(i, 4)).collect();
        assert_eq!(got, [1, 2, 1, 0, 1, 2, 1, 0]);
    }

    #[test]
    fn fast_log2_is_close() {
        for x in [0.001f32, 0.5, 1.0, 3.0, 1000.0, 4096.0] {
            assert!((fast_log2(x) - x.log2()).abs() < 0.01, "{x}");
        }
    }
}

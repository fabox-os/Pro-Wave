//! A real FFT of one size with its buffers made up front, so the Undertow engine and the Vowel
//! Anchor allocate nothing while they process. Neither direction is normalised, and the
//! spectrum holds `size / 2 + 1` bins with the DC and Nyquist bins real.

use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::sync::Arc;

pub(crate) type Cpx = Complex<f32>;

pub(crate) struct RealFft {
    size: usize,
    forward: Arc<dyn RealToComplex<f32>>,
    inverse: Arc<dyn ComplexToReal<f32>>,
    real: Vec<f32>,
    bins: Vec<Cpx>,
    scratch: Vec<Cpx>,
}

impl RealFft {
    pub(crate) fn new(size: usize) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let forward = planner.plan_fft_forward(size);
        let inverse = planner.plan_fft_inverse(size);
        let scratch_len = forward.get_scratch_len().max(inverse.get_scratch_len());
        RealFft {
            size,
            forward,
            inverse,
            real: vec![0.0; size],
            bins: vec![Cpx::new(0.0, 0.0); size / 2 + 1],
            scratch: vec![Cpx::new(0.0, 0.0); scratch_len],
        }
    }

    pub(crate) fn size(&self) -> usize {
        self.size
    }

    /// `time` (`size` samples) to `spectrum` (`size / 2 + 1` bins). `time` is left as it was.
    pub(crate) fn forward(&mut self, time: &[f32], spectrum: &mut [Cpx]) {
        self.real.copy_from_slice(time);
        // The sizes are right by construction, so the transform cannot fail.
        let _ = self
            .forward
            .process_with_scratch(&mut self.real, spectrum, &mut self.scratch);
        if let Some(last) = spectrum.last_mut() {
            last.im = 0.0;
        }
        if let Some(first) = spectrum.first_mut() {
            first.im = 0.0;
        }
    }

    /// `spectrum` to `time`, ignoring the imaginary parts of the DC and Nyquist bins.
    /// `spectrum` is left as it was.
    pub(crate) fn inverse(&mut self, spectrum: &[Cpx], time: &mut [f32]) {
        self.bins.copy_from_slice(spectrum);
        if let Some(first) = self.bins.first_mut() {
            first.im = 0.0;
        }
        if let Some(last) = self.bins.last_mut() {
            last.im = 0.0;
        }
        let _ = self
            .inverse
            .process_with_scratch(&mut self.bins, time, &mut self.scratch);
    }
}

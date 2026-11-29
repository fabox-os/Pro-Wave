//! Tide Vocoder: time stretching and pitch shifting by any factors, which may change while it
//! runs, with a phase-locked vocoder (Logic: the Polyphonic Flex Time mode and Flex Pitch).
//!
//! The input is resampled by the pitch factor (6-point Lagrange) into 4× overlapping Hann
//! frames. Each frame's spectrum is analysed for peaks; each peak's phase advances by its
//! measured frequency over the synthesis hop, and the bins around it are locked to it up to
//! the lowest bin between two peaks, which keeps chords and partials together instead of
//! smearing them. Stereo is processed as mid and side with the peaks of the mid, so the image
//! stays in place. Overlap-add with a running normalisation of the window gives the output.
//! When the pitch goes down, the bins the resampling mirrors in from above Nyquist get random
//! phases, so a mirrored harmonic series sounds like the noise it would be anyway.
//!
//! Push input with [`TideVocoder::feed`] ([`TideVocoder::samples_to_next_hop`] says how much
//! makes progress) and pull what is ready with [`TideVocoder::retrieve`]. Nothing allocates
//! after [`TideVocoder::new`].
//!
//! Ported from Audacity's `lib-time-and-pitch` (the StaffPad `TimeAndPitch` engine),
//! GPL-2.0-or-later, here under GPL-3.0-or-later.

use crate::formant_keeper::FormantKeeper;
use crate::real_fft::{Cpx, RealFft};
use crate::ring_block::RingBlock;
use crate::twister::Twister;

/// Analysis frames overlap 4 times.
const OVERLAP: i32 = 4;
/// 2π as the original has it: an `f32` constant used in `f64` sums.
const TWO_PI: f64 = std::f32::consts::TAU as f64;
const PI_F32: f32 = std::f32::consts::PI;

/// The pitch-and-time engine for one or two channels.
pub struct TideVocoder {
    fft_size: usize,
    reduce_imaging: bool,
    formants: Option<FormantKeeper>,
    channels: usize,
    max_block: usize,
    bins: usize,

    resample_read_pos: f64,
    available_out: i32,
    overlap_a: f64,
    analysis_hop_counter: i32,
    expected_phase_change: f64,
    time_stretch: f64,
    pitch_factor: f64,
    out_write_offset: i32,

    fft: RealFft,
    rng: Twister,
    resample_in: Vec<RingBlock>,
    analysis_in: Vec<RingBlock>,
    out: Vec<RingBlock>,
    normalization: RingBlock,

    frames: Vec<Vec<f32>>,
    spectrum: Vec<Vec<Cpx>>,
    norm: Vec<f32>,
    last_norm: Vec<f32>,
    phase: Vec<Vec<f32>>,
    last_phase: Vec<Vec<f32>>,
    phase_accum: Vec<Vec<f32>>,
    cos_window: Vec<f32>,
    sq_window: Vec<f32>,
    random_phases: Vec<f32>,

    exact_hop_a: f64,
    hop_a_err: f64,
    exact_hop_s: f64,
    next_exact_hop_s: f64,
    hop_s_err: f64,

    peaks: Vec<usize>,
    troughs: Vec<usize>,
}

impl TideVocoder {
    /// An engine with `fft_size`-sample frames (a power of two) for `channels` (1 or 2;
    /// more are treated as 2) channels, fed and drained at most `max_block` frames at a time.
    /// `formants`, when given, keeps the spectral envelope in place when the pitch moves.
    pub(crate) fn with_formants(
        fft_size: usize,
        reduce_imaging: bool,
        formants: Option<FormantKeeper>,
        channels: usize,
        max_block: usize,
    ) -> Self {
        let channels = channels.clamp(1, 2);
        let bins = fft_size / 2 + 1;
        let out_size = fft_size + 2 * max_block;
        let mut rng = Twister::new(0);
        let random_phases = (0..bins)
            .map(|_| rng.uniform_f32(-PI_F32, PI_F32))
            .collect();
        let cos_window: Vec<f32> = (0..fft_size)
            .map(|i| {
                let x = (TWO_PI * f64::from(i as f32) / f64::from(fft_size as f32)) as f32;
                -0.5 * x.cos() + 0.5
            })
            .collect();
        let sq_window = cos_window.iter().map(|w| w * w).collect();
        let mut v = TideVocoder {
            fft_size,
            reduce_imaging,
            formants,
            channels,
            max_block,
            bins,
            resample_read_pos: 0.0,
            available_out: 0,
            overlap_a: f64::from(OVERLAP),
            analysis_hop_counter: 0,
            expected_phase_change: TWO_PI / fft_size as f64,
            time_stretch: 1.0,
            pitch_factor: 1.0,
            out_write_offset: 0,
            fft: RealFft::new(fft_size),
            rng,
            resample_in: (0..channels)
                .map(|_| RingBlock::with_size(max_block + 6))
                .collect(),
            analysis_in: (0..channels)
                .map(|_| RingBlock::with_size(fft_size))
                .collect(),
            out: (0..channels)
                .map(|_| RingBlock::with_size(out_size))
                .collect(),
            normalization: RingBlock::with_size(out_size),
            frames: vec![vec![0.0; fft_size]; channels],
            spectrum: vec![vec![Cpx::new(0.0, 0.0); bins]; channels],
            norm: vec![0.0; bins],
            last_norm: vec![0.0; bins],
            phase: vec![vec![0.0; bins]; channels],
            last_phase: vec![vec![0.0; bins]; channels],
            phase_accum: vec![vec![0.0; bins]; channels],
            cos_window,
            sq_window,
            random_phases,
            exact_hop_a: 512.0,
            hop_a_err: 0.0,
            exact_hop_s: 0.0,
            next_exact_hop_s: 512.0,
            hop_s_err: 0.0,
            peaks: Vec::with_capacity(bins),
            troughs: Vec::with_capacity(bins),
        };
        v.reset();
        v
    }

    /// An engine without formant handling. See [`TideVocoder::with_formants`].
    pub fn new(fft_size: usize, channels: usize, max_block: usize) -> Self {
        Self::with_formants(fft_size, true, None, channels, max_block)
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn max_block(&self) -> usize {
        self.max_block
    }

    /// Roughly how many input frames until the next frame is analysed (one or two too many).
    /// At extreme ratios several analyses may be needed before output appears.
    pub fn samples_to_next_hop(&self) -> usize {
        (self.exact_hop_a.ceil() as i32 - self.analysis_hop_counter + 1).max(0) as usize
    }

    /// Output frames ready for [`TideVocoder::retrieve`].
    pub fn available(&self) -> usize {
        self.available_out.max(0) as usize
    }

    /// Discards everything buffered.
    pub fn reset(&mut self) {
        self.analysis_hop_counter = 0;
        self.available_out = 0;
        for r in self
            .resample_in
            .iter_mut()
            .chain(&mut self.analysis_in)
            .chain(&mut self.out)
        {
            r.reset();
        }
        self.normalization.reset();
        self.last_norm.fill(0.0);
        for v in self.last_phase.iter_mut().chain(&mut self.phase_accum) {
            v.fill(0.0);
        }
        self.out_write_offset = 0;
        self.hop_a_err = 0.0;
        self.hop_s_err = 0.0;
        self.exact_hop_s = 0.0;
        self.resample_read_pos = 0.0;
    }

    /// Sets the stretch (output length over input length) and the pitch factor (2 = an octave
    /// up). Takes effect from the next block; both must be above zero.
    pub fn set_factors(&mut self, time_stretch: f64, pitch_factor: f64) {
        if !(time_stretch > 0.0 && pitch_factor > 0.0) {
            return;
        }
        self.pitch_factor = pitch_factor;
        self.time_stretch = time_stretch * pitch_factor;
        self.overlap_a = f64::from(OVERLAP);
        let mut overlap_s = f64::from(OVERLAP);
        if self.time_stretch > 1.0 {
            self.overlap_a *= self.time_stretch;
        } else {
            overlap_s /= self.time_stretch;
        }
        self.exact_hop_a = self.fft_size as f64 / self.overlap_a;
        // The synthesis hop changes after the next block is drained, unless nothing ran yet.
        self.next_exact_hop_s = self.fft_size as f64 / overlap_s;
        if self.exact_hop_s == 0.0 {
            self.exact_hop_s = self.next_exact_hop_s;
        }
    }

    /// Latency in input frames.
    pub fn latency(&self) -> usize {
        self.fft_size - self.fft_size / OVERLAP as usize + 3
    }

    /// Latency in output frames for a stretch of `time_stretch` (stretch times pitch factor),
    /// the number of frames to drop at the start so the output lines up with the input.
    pub fn latency_for_stretch(&self, time_stretch: f32) -> usize {
        let coeff = if time_stretch < 1.0 {
            1.0 / 3.0
        } else {
            2.0 / 3.0
        };
        (self.latency() as f32 * (time_stretch * coeff + (1.0 - coeff))) as usize
    }

    /// Feeds `frames` frames of each channel in `input` (at most [`TideVocoder::max_block`]).
    pub fn feed(&mut self, input: &[&[f32]], frames: usize) {
        let frames = frames.min(self.max_block);
        for ch in 0..self.channels {
            let src = input.get(ch).or(input.first()).copied().unwrap_or(&[]);
            let n = frames.min(src.len());
            self.resample_in[ch].write_block(0, &src[..n]);
            self.resample_in[ch].clear_block(n as i32, frames - n);
            self.resample_in[ch].advance(frames as i32);
        }
        self.resample_read_pos -= frames as f64;

        if self.exact_hop_s == 0.0 {
            self.exact_hop_s = self.next_exact_hop_s;
        }
        let hop_s = (self.exact_hop_s + self.hop_s_err) as i32;
        let hop_a = (self.exact_hop_a + self.hop_a_err) as i32;

        let mut step = 0.0f64;
        let mut read_pos = self.resample_read_pos;
        while read_pos < 0.0 {
            let int_pos = read_pos.floor() as i32;
            let frac = (read_pos - f64::from(int_pos)) as f32;
            for ch in 0..self.channels {
                let mut smp = [0.0f32; 6];
                self.resample_in[ch].read_block(int_pos - 6, &mut smp);
                let s = if frac == 0.0 {
                    smp[2]
                } else {
                    lagrange6(&smp, frac)
                };
                self.analysis_in[ch].write_at_zero(s);
                self.analysis_in[ch].advance(1);
            }
            self.analysis_hop_counter += 1;
            step += 1.0;
            if self.analysis_hop_counter >= hop_a {
                self.analysis_hop_counter -= hop_a;
                self.hop_s_err += self.exact_hop_s - f64::from(hop_s);
                self.hop_a_err += self.exact_hop_a - f64::from(hop_a);
                for ch in 0..self.channels {
                    self.analysis_in[ch].read_block(-(self.fft_size as i32), &mut self.frames[ch]);
                }
                self.process_hop(hop_a, hop_s);
            }
            read_pos = self.resample_read_pos + step * self.pitch_factor;
        }
        self.resample_read_pos = read_pos;
    }

    /// Takes `frames` frames of each channel (at most [`TideVocoder::max_block`], and see
    /// [`TideVocoder::available`]) into `output`.
    pub fn retrieve(&mut self, output: &mut [&mut [f32]], frames: usize) {
        let frames = frames.min(self.max_block);
        const CURVE: f32 = 4.0 * 4.0;
        for ch in 0..self.channels {
            let Some(dst) = output.get_mut(ch) else {
                self.out[ch].clear_block(0, frames);
                self.out[ch].advance(frames as i32);
                continue;
            };
            let n = frames.min(dst.len());
            self.out[ch].take_block(0, &mut dst[..n]);
            self.out[ch].clear_block(n as i32, frames - n);
            // Approximates 1/x above 1 and fades to 0 near 0, so the start does not click.
            for (i, d) in dst[..n].iter_mut().enumerate() {
                let x = self.normalization.read(i as i32);
                *d *= x / (x * x + 1.0 / CURVE);
            }
            self.out[ch].advance(frames as i32);
        }
        self.normalization.clear_block(0, frames);
        self.normalization.advance(frames as i32);
        self.out_write_offset -= frames as i32;
        self.available_out -= frames as i32;
        self.exact_hop_s = self.next_exact_hop_s;
    }

    /// Analyses the frame in `frames`, moves it and adds it to the output.
    fn process_hop(&mut self, hop_a: i32, hop_s: i32) {
        let n = self.fft_size;
        if self.exact_hop_a != self.exact_hop_s {
            if self.channels == 2 {
                let (l, r) = self.frames.split_at_mut(1);
                lr_to_ms(&mut l[0], &mut r[0]);
            }
            for f in &mut self.frames {
                multiply(f, &self.cos_window);
                fft_shift(f);
            }
            for ch in 0..self.channels {
                self.fft.forward(&self.frames[ch], &mut self.spectrum[ch]);
            }
            // The mid (or only) channel's norms find the peaks.
            for (o, z) in self.norm.iter_mut().zip(&self.spectrum[0]) {
                *o = z.re * z.re + z.im * z.im;
            }
            for ch in 0..self.channels {
                for (o, z) in self.phase[ch].iter_mut().zip(&self.spectrum[ch]) {
                    *o = z.im.atan2(z.re);
                }
            }
            if let Some(keeper) = self.formants.as_mut() {
                keeper.process(&self.norm, &mut self.spectrum[0], 1.0 / self.pitch_factor);
            }
            if self.reduce_imaging && self.pitch_factor < 1.0 {
                self.reduce_imaging_bins();
            }
            self.time_stretch_phases(hop_a as f32, hop_s as f32);
            for acc in &mut self.phase_accum {
                for a in acc.iter_mut() {
                    *a = unwrap_phase(*a);
                }
            }
            for ch in 0..self.channels {
                rotate(
                    Some(&self.phase[ch]),
                    &self.phase_accum[ch],
                    &mut self.spectrum[ch],
                );
            }
            for ch in 0..self.channels {
                self.fft.inverse(&self.spectrum[ch], &mut self.frames[ch]);
            }
            let scale = 1.0 / n as f32;
            for f in &mut self.frames {
                for x in f.iter_mut() {
                    *x *= scale;
                }
            }
            if self.channels == 2 {
                let (l, r) = self.frames.split_at_mut(1);
                ms_to_lr(&mut l[0], &mut r[0]);
            }
            for f in &mut self.frames {
                fft_shift(f);
                multiply(f, &self.cos_window);
            }
        } else {
            // No stretch: only the window.
            for f in &mut self.frames {
                multiply(f, &self.sq_window);
            }
        }
        // Overlap-add, normalised for the window overlap.
        let gain = (self.time_stretch * (f64::from(8.0f32 / 3.0f32) / self.overlap_a)) as f32;
        for ch in 0..self.channels {
            self.out[ch].add_block(self.out_write_offset, &self.frames[ch], gain);
        }
        self.normalization
            .add_block(self.out_write_offset, &self.sq_window, gain);
        self.out_write_offset += hop_s;
        self.available_out += hop_s;
    }

    /// Advances the phases of the peaks by their frequency and locks the bins around each
    /// peak to it.
    fn time_stretch_phases(&mut self, a_a: f32, a_s: f32) {
        let alpha = a_s / a_a;
        let bins = self.bins;
        let norms = &self.norm;
        let last = &self.last_norm;
        self.peaks.clear();
        self.troughs.clear();
        let mut lowest = norms[0];
        let mut trough = 0usize;
        if last[0] >= norms[1] {
            self.peaks.push(0);
            self.troughs.push(0);
        }
        for i in 1..bins - 1 {
            if last[i] >= norms[i - 1] && last[i] >= norms[i + 1] {
                self.peaks.push(i);
                self.troughs.push(trough);
                trough = i;
                lowest = norms[i];
            } else if norms[i] < lowest {
                lowest = norms[i];
                trough = i;
            }
        }
        if last[bins - 1] > norms[bins - 2] {
            self.peaks.push(bins - 1);
            self.troughs.push(trough);
        }
        if self.peaks.is_empty() {
            // Use the loudest bin of the last frame.
            let mut max_idx = 0;
            let mut max = last[0];
            for (i, &v) in last.iter().enumerate().skip(1) {
                if v > max {
                    max = v;
                    max_idx = i;
                }
            }
            self.peaks.push(max_idx);
        }

        let exp_a = a_a * self.expected_phase_change as f32;
        let exp_s = a_s * self.expected_phase_change as f32;
        let channels = self.channels;
        let (p, pl, acc) = (&self.phase, &self.last_phase, &mut self.phase_accum);
        // Each peak's phase advances by its measured frequency.
        for &n in &self.peaks {
            let fnf = n as f32;
            let (fa, fs) = (fnf * exp_a, fnf * exp_s);
            for ch in 0..channels {
                acc[ch][n] = acc[ch][n] + alpha * unwrap_phase(p[ch][n] - pl[ch][n] - fa) + fs;
            }
        }
        // From the first peak down to bin 0.
        for n in (1..=self.peaks[0]).rev() {
            for ch in 0..channels {
                acc[ch][n - 1] = acc[ch][n] - alpha * unwrap_phase(p[ch][n] - p[ch][n - 1]);
            }
        }
        // Between two peaks, out from each to the lowest bin between them.
        let num_peaks = self.peaks.len();
        for i in 0..num_peaks.saturating_sub(1) {
            let mid = self.troughs[i + 1];
            for n in self.peaks[i]..mid {
                for ch in 0..channels {
                    acc[ch][n + 1] = acc[ch][n] + alpha * unwrap_phase(p[ch][n + 1] - p[ch][n]);
                }
            }
            let mut n = self.peaks[i + 1];
            while n > mid + 1 {
                for ch in 0..channels {
                    acc[ch][n - 1] = acc[ch][n] - alpha * unwrap_phase(p[ch][n] - p[ch][n - 1]);
                }
                n -= 1;
            }
        }
        // From the last peak up to the top.
        for n in self.peaks[num_peaks - 1]..bins - 1 {
            for ch in 0..channels {
                acc[ch][n + 1] = acc[ch][n] + alpha * unwrap_phase(p[ch][n + 1] - p[ch][n]);
            }
        }
        self.last_norm.copy_from_slice(&self.norm);
        for (l, c) in self.last_phase.iter_mut().zip(&self.phase) {
            l.copy_from_slice(c);
        }
    }

    /// Gives random phases to the bins the downward resampling mirrors in from above Nyquist.
    fn reduce_imaging_bins(&mut self) {
        const ALIGNMENT: f64 = 16.0;
        let begin =
            (((self.fft_size / 2) as f64 * self.pitch_factor + 1.0) / ALIGNMENT).ceil() * ALIGNMENT;
        let begin = begin as usize;
        if begin >= self.bins {
            return;
        }
        let n = self.bins - begin;
        rotate(
            None,
            &self.random_phases[..n],
            &mut self.spectrum[0][begin..],
        );
        // Turn the random phases round for a new sequence next time.
        let middle = self.rng.below(n as u32) as usize;
        self.random_phases[..n].rotate_left(middle);
    }
}

/// 6-point Lagrange interpolation between `smp[2]` and `smp[3]` at `t` in [0, 1).
#[inline]
fn lagrange6(smp: &[f32; 6], t: f32) -> f32 {
    let (ym2, ym1, y0, y1, y2, y3) = (smp[0], smp[1], smp[2], smp[3], smp[4], smp[5]);
    let ym1_y1 = ym1 + y1;
    let twentyfourth_ym2_y2 = 1.0f32 / 24.0 * (ym2 + y2);
    let c0 = y0;
    let c1 = 0.05f32 * ym2 - 0.5 * ym1 - 1.0f32 / 3.0 * y0 + y1 - 0.25 * y2 + 1.0f32 / 30.0 * y3;
    let c2 = 2.0f32 / 3.0 * ym1_y1 - 1.25 * y0 - twentyfourth_ym2_y2;
    let c3 = 5.0f32 / 12.0 * y0 - 7.0f32 / 12.0 * y1 + 7.0f32 / 24.0 * y2
        - 1.0f32 / 24.0 * (ym2 + ym1 + y3);
    let c4 = 0.25f32 * y0 - 1.0f32 / 6.0 * ym1_y1 + twentyfourth_ym2_y2;
    let c5 = 1.0f32 / 120.0 * (y3 - ym2) + 1.0f32 / 24.0 * (ym1 - y2) + 1.0f32 / 12.0 * (y1 - y0);
    let t2 = t * t;
    (c0 + c1 * t) + (c2 + c3 * t) * t2 + (c4 + c5 * t) * t2 * t2
}

/// Wraps a phase into [-π, π] (ties to even, as the original's SIMD rounding).
#[inline]
#[allow(clippy::excessive_precision, clippy::approx_constant)]
fn unwrap_phase(x: f32) -> f32 {
    x - (x * 0.159_154_943_09_f32).round_ties_even() * 6.283_185_307_f32
}

/// Swaps the halves of an even-sized frame, so the phase is measured at its centre.
fn fft_shift(v: &mut [f32]) {
    let half = v.len() / 2;
    let (a, b) = v.split_at_mut(half);
    a.swap_with_slice(b);
}

fn multiply(v: &mut [f32], w: &[f32]) {
    for (x, &k) in v.iter_mut().zip(w) {
        *x *= k;
    }
}

fn lr_to_ms(l: &mut [f32], r: &mut [f32]) {
    for (a, b) in l.iter_mut().zip(r.iter_mut()) {
        let (x, y) = (*a, *b);
        *a = 0.5 * (x + y);
        *b = 0.5 * (x - y);
    }
}

fn ms_to_lr(m: &mut [f32], s: &mut [f32]) {
    for (a, b) in m.iter_mut().zip(s.iter_mut()) {
        let (x, y) = (*a, *b);
        *a = x + y;
        *b = x - y;
    }
}

/// Turns each bin of `dst` by `new - old` (or by `new` without `old`).
fn rotate(old: Option<&[f32]>, new: &[f32], dst: &mut [Cpx]) {
    for (i, d) in dst.iter_mut().enumerate().take(new.len()) {
        let theta = match old {
            Some(o) => new[i] - o[i],
            None => new[i],
        };
        *d *= Cpx::new(theta.cos(), theta.sin());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwraps_into_one_turn() {
        for x in [-20.0f32, -3.0, 0.0, 3.0, 7.0, 100.0] {
            let u = unwrap_phase(x);
            assert!(u.abs() <= std::f32::consts::PI + 1e-5, "{x} -> {u}");
            assert!(((x - u) / std::f32::consts::TAU).fract().abs() < 1e-3);
        }
    }

    #[test]
    fn lagrange_hits_the_samples() {
        let s = [0.0, 1.0, 4.0, 9.0, 16.0, 25.0];
        assert!((lagrange6(&s, 0.0) - 4.0).abs() < 1e-6);
        // A parabola is exact: (2.5)^2.
        assert!((lagrange6(&s, 0.5) - 6.25).abs() < 1e-5);
    }
}

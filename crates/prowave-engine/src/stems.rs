//! Stem splitting by classic signal processing (Logic's Stem Splitter uses a trained model; this
//! does not). Each cell of a short-time spectrum is shared out between four stems by masks that
//! add up to one, so the stems added together give the input back:
//!
//! - **Drums**: what is short and wide in frequency (harmonic/percussive separation by median
//!   filtering);
//! - **Bass**: the sustained part below about 250 Hz;
//! - **Vocals**: the sustained part in the voice band that sits in the centre of the stereo image;
//! - **Other**: everything else.
//!
//! Its limits follow from that: a centred instrument lands in Vocals, the body of a kick drum
//! can land in Bass, and in a mono recording every sustained voice-band sound counts as centred.
//! Offline only.

use crate::lookout::Fft;

const N: usize = 4096;
const HOP: usize = N / 4;
const BINS: usize = N / 2 + 1;
/// Half the width of the median filters, in frames and in bins.
const HALF: usize = 8;
const SPAN: usize = 2 * HALF + 1;

/// The stems, in the order [`split`] returns them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stem {
    Vocals,
    Drums,
    Bass,
    Other,
}

impl Stem {
    pub const ALL: [Stem; 4] = [Stem::Vocals, Stem::Drums, Stem::Bass, Stem::Other];
}

/// The spectrum of one frame, bins 0 to N/2 of each side.
#[derive(Clone)]
struct Frame {
    left: Vec<(f32, f32)>,
    right: Vec<(f32, f32)>,
    level: Vec<f32>,
}

fn median(values: &mut [f32]) -> f32 {
    values.sort_unstable_by(f32::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

/// 1 below `from`, 0 above `to`, a half cosine between.
fn falling(hz: f32, from: f32, to: f32) -> f32 {
    let t = ((hz - from) / (to - from)).clamp(0.0, 1.0);
    0.5 + 0.5 * (std::f32::consts::PI * t).cos()
}

struct Splitter {
    fft: Fft,
    window: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Splitter {
    fn new() -> Self {
        let window = (0..N)
            .map(|i| {
                let x = i as f32 / N as f32;
                (0.5 - 0.5 * (std::f32::consts::TAU * x).cos()).sqrt()
            })
            .collect();
        Self {
            fft: Fft::new(N),
            window,
            re: vec![0.0; N],
            im: vec![0.0; N],
        }
    }

    /// The spectrum of one side of the input from `start`, which may be before the input.
    fn forward(&mut self, stereo: &[f32], side: usize, start: isize, out: &mut [(f32, f32)]) {
        for i in 0..N {
            let at = start + i as isize;
            let x = usize::try_from(at)
                .ok()
                .and_then(|at| stereo.get(2 * at + side))
                .copied()
                .filter(|x| x.is_finite())
                .unwrap_or(0.0);
            self.re[i] = x * self.window[i];
            self.im[i] = 0.0;
        }
        self.fft.process(&mut self.re, &mut self.im, false);
        for (b, bin) in out.iter_mut().enumerate() {
            *bin = (self.re[b], self.im[b]);
        }
    }

    /// Adds the masked spectrum, turned back into sound, to one side of `out` from `start`.
    fn inverse(
        &mut self,
        spectrum: &[(f32, f32)],
        mask: &[f32],
        start: isize,
        side: usize,
        out: &mut [f32],
    ) {
        for b in 0..BINS {
            let (re, im) = (spectrum[b].0 * mask[b], spectrum[b].1 * mask[b]);
            self.re[b] = re;
            self.im[b] = im;
            if b > 0 && b < N / 2 {
                self.re[N - b] = re;
                self.im[N - b] = -im;
            }
        }
        self.fft.process(&mut self.re, &mut self.im, true);
        // Four overlapping squared windows add up to 2; the inverse is not scaled.
        let scale = 1.0 / (2.0 * N as f32);
        for i in 0..N {
            let at = start + i as isize;
            if let Ok(at) = usize::try_from(at) {
                if let Some(x) = out.get_mut(2 * at + side) {
                    *x += self.re[i] * self.window[i] * scale;
                }
            }
        }
    }
}

/// The masks of Vocals, Drums and Bass for the frame `centre`, from the frames around it.
fn masks(around: &[&Frame], centre: &Frame, rate: f32, out: &mut [Vec<f32>; 3]) {
    let mut scratch = [0f32; SPAN];
    let [vocals, drums_mask, bass] = out;
    let bins = vocals
        .iter_mut()
        .zip(drums_mask.iter_mut())
        .zip(bass.iter_mut());
    for (b, ((vocals, drums_mask), bass)) in bins.enumerate() {
        // Steady over time: harmonic. Spread over frequency: percussive.
        let n = around.len().min(SPAN);
        for (s, f) in scratch.iter_mut().zip(around) {
            *s = f.level[b];
        }
        let harmonic = median(&mut scratch[..n]);
        let lo = b.saturating_sub(HALF);
        let hi = (b + HALF + 1).min(BINS);
        scratch[..hi - lo].copy_from_slice(&centre.level[lo..hi]);
        let percussive = median(&mut scratch[..hi - lo]);
        let (h2, p2) = (harmonic * harmonic, percussive * percussive);
        let drums = p2 / (h2 + p2 + 1e-12);
        let steady = 1.0 - drums;
        let hz = b as f32 * rate / N as f32;
        let low = falling(hz, 200.0, 300.0);
        let band = (1.0 - falling(hz, 120.0, 180.0)) * falling(hz, 7000.0, 9000.0);
        let (l, r) = (centre.left[b], centre.right[b]);
        let power = l.0 * l.0 + l.1 * l.1 + r.0 * r.0 + r.1 * r.1;
        let alike = (2.0 * (l.0 * r.0 + l.1 * r.1) / (power + 1e-12)).clamp(0.0, 1.0);
        let centred = alike * alike * alike * alike;
        *vocals = steady * (1.0 - low) * band * centred;
        *drums_mask = drums;
        *bass = steady * low;
    }
}

/// Splits interleaved stereo at `rate` into Vocals, Drums, Bass and Other (see [`Stem::ALL`]),
/// each the length of the input. `progress` hears 0 to 1 and stops the work by answering
/// `false`, giving `None`. Takes a while and about four times the input's memory.
pub fn split(
    stereo: &[f32],
    rate: u32,
    mut progress: impl FnMut(f32) -> bool,
) -> Option<[Vec<f32>; 4]> {
    let frames = stereo.len() / 2;
    let len = frames * 2;
    let mut stems: [Vec<f32>; 4] = std::array::from_fn(|_| vec![0.0; len]);
    if frames == 0 {
        return Some(stems);
    }
    let rate = rate.max(1) as f32;
    let mut splitter = Splitter::new();
    // Frame k starts at k·HOP - (N - HOP), so every sample is inside four frames.
    let count = (frames + N - HOP).div_ceil(HOP);
    let start_of = |k: usize| (k * HOP) as isize - (N - HOP) as isize;
    let empty = Frame {
        left: vec![(0.0, 0.0); BINS],
        right: vec![(0.0, 0.0); BINS],
        level: vec![0.0; BINS],
    };
    let mut ring: Vec<Frame> = vec![empty; SPAN];
    let mut mask: [Vec<f32>; 3] = std::array::from_fn(|_| vec![0.0; BINS]);
    for k in 0..count + HALF {
        if k < count {
            if k % 32 == 0 && !progress(k as f32 / count as f32) {
                return None;
            }
            let slot = &mut ring[k % SPAN];
            splitter.forward(stereo, 0, start_of(k), &mut slot.left);
            splitter.forward(stereo, 1, start_of(k), &mut slot.right);
            for b in 0..BINS {
                let (l, r) = (slot.left[b], slot.right[b]);
                let power = l.0 * l.0 + l.1 * l.1 + r.0 * r.0 + r.1 * r.1;
                slot.level[b] = (power / 2.0).sqrt();
            }
        }
        let Some(j) = k.checked_sub(HALF) else {
            continue;
        };
        let around: Vec<&Frame> = (j.saturating_sub(HALF)..(j + HALF + 1).min(count))
            .map(|i| &ring[i % SPAN])
            .collect();
        let centre = &ring[j % SPAN];
        masks(&around, centre, rate, &mut mask);
        for (stem, mask) in stems.iter_mut().zip(&mask) {
            splitter.inverse(&centre.left, mask, start_of(j), 0, stem);
            splitter.inverse(&centre.right, mask, start_of(j), 1, stem);
        }
    }
    // Other is what the three masks left, so the four add up to the input exactly.
    let (three, other) = stems.split_at_mut(3);
    for (i, x) in other[0].iter_mut().enumerate() {
        let input = stereo[i];
        let input = if input.is_finite() { input } else { 0.0 };
        *x = input - three.iter().map(|s| s[i]).sum::<f32>();
    }
    progress(1.0);
    Some(stems)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// Bass at 80 Hz and a voice-like tone at 1 kHz in the centre, a tone at 2.5 kHz hard
    /// left, and a short burst of noise in the centre every half second.
    fn mix(seconds: f32) -> Vec<f32> {
        let frames = (seconds * RATE as f32) as usize;
        let mut seed = 1u32;
        (0..frames)
            .flat_map(|i| {
                let t = i as f32 / RATE as f32;
                let tone = |hz: f32| (std::f32::consts::TAU * hz * t).sin();
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (seed >> 16) as f32 / 32_768.0 - 1.0;
                let click = if i % (RATE as usize / 2) < 240 {
                    0.6 * noise
                } else {
                    0.0
                };
                let centre = 0.25 * tone(80.0) + 0.2 * tone(1000.0) + click;
                [centre + 0.2 * tone(2500.0), centre]
            })
            .collect()
    }

    /// The amplitude of the `hz` tone on `side` over the middle of the sound.
    fn amount(stereo: &[f32], side: usize, hz: f32) -> f32 {
        let frames = stereo.len() / 2;
        // A second of whole cycles, between the bursts' seams.
        let range = frames / 4..frames / 4 + RATE as usize;
        let (mut c, mut s) = (0f64, 0f64);
        for i in range.clone() {
            let w = std::f64::consts::TAU * f64::from(hz) * i as f64 / f64::from(RATE);
            c += f64::from(stereo[2 * i + side]) * w.cos();
            s += f64::from(stereo[2 * i + side]) * w.sin();
        }
        (2.0 * (c * c + s * s).sqrt() / range.len() as f64) as f32
    }

    fn energy(stereo: &[f32], from: usize, to: usize) -> f32 {
        stereo[2 * from..2 * to].iter().map(|x| x * x).sum()
    }

    #[test]
    fn each_part_of_a_mix_goes_to_its_stem_and_the_stems_add_up_to_it() {
        let input = mix(3.0);
        let [vocals, drums, bass, other] = split(&input, RATE, |_| true).unwrap();
        for (i, &x) in input.iter().enumerate() {
            let sum = vocals[i] + drums[i] + bass[i] + other[i];
            assert!((sum - x).abs() < 1e-4, "sample {i}: {sum} != {x}");
        }
        assert!(amount(&bass, 0, 80.0) > 0.2, "{}", amount(&bass, 0, 80.0));
        assert!(amount(&vocals, 0, 1000.0) > 0.16);
        assert!(amount(&other, 0, 2500.0) > 0.16, "panned: not vocals");
        assert!(amount(&vocals, 0, 2500.0) < 0.03);
        assert!(amount(&drums, 0, 80.0) < 0.04);
        assert!(amount(&drums, 0, 1000.0) < 0.04);
        // The bursts are in the drum stem, the quiet between them is not.
        let burst = RATE as usize;
        let quiet = RATE as usize + 12_000;
        assert!(energy(&drums, burst, burst + 240) > 8.0 * energy(&drums, quiet, quiet + 240));
    }

    #[test]
    fn the_reconstruction_holds_at_the_edges_and_for_short_or_empty_input() {
        for frames in [0, 1, 100, N + 7] {
            let input: Vec<f32> = (0..2 * frames)
                .map(|i| ((i % 17) as f32 - 8.0) / 20.0)
                .collect();
            let stems = split(&input, RATE, |_| true).unwrap();
            for stem in &stems {
                assert_eq!(stem.len(), input.len());
            }
            for (i, &x) in input.iter().enumerate() {
                let sum: f32 = stems.iter().map(|s| s[i]).sum();
                assert!((sum - x).abs() < 1e-4, "{frames} frames, sample {i}");
            }
        }
    }

    #[test]
    fn a_stopped_split_gives_nothing() {
        assert!(split(&mix(1.0), RATE, |_| false).is_none());
    }
}

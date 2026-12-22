//! The reduction of floating point samples to 16 or 24 bit integers, with Pro Wave's own dither.
//!
//! - TPDF: two uniform random numbers make a triangular noise of ±1 step, added before
//!   rounding. The mean and the variance of the error then do not depend on the signal.
//! - Noise shaped: TPDF dither inside an error feedback loop, which moves the noise to the
//!   frequencies the ear hears least. At 44.1 and 48 kHz the filter is Wannamaker's 3-tap
//!   F-weighted one (J. Audio Eng. Soc. 40, 1992); elsewhere a first-order high pass.
//!
//! This is not Apogee's UV22HR and not POW-r: both are proprietary.
//!
//! The random numbers start from fixed seeds, so the same audio gives the same file.

/// The noise added when the resolution is reduced.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Dither {
    /// Plain rounding.
    None,
    #[default]
    Tpdf,
    /// TPDF with noise shaping.
    Shaped,
}

/// Wannamaker's 3-tap F-weighted error feedback filter.
const F_WEIGHTED: [f64; 3] = [1.623, -0.982, 0.109];
/// First-order shaping: the noise rises by 6 dB an octave.
const FIRST_ORDER: [f64; 3] = [1.0, 0.0, 0.0];
/// The largest error fed back, in steps: a clipped signal must not wind the loop up.
const ERROR_LIMIT: f64 = 4.0;

/// The dither of one channel, with its random numbers and its error history.
#[derive(Clone, Debug)]
pub struct Quantizer {
    dither: Dither,
    filter: [f64; 3],
    errors: [f64; 3],
    random: u64,
    scale: f64,
}

impl Quantizer {
    /// A quantizer to `bits` (16 or 24) for channel number `channel` of a signal at
    /// `sample_rate` Hz.
    pub fn new(dither: Dither, bits: u32, sample_rate: u32, channel: usize) -> Self {
        let filter = if (40_000..=50_000).contains(&sample_rate) {
            F_WEIGHTED
        } else {
            FIRST_ORDER
        };
        let bits = bits.clamp(2, 24);
        Self {
            dither,
            filter,
            errors: [0.0; 3],
            // Any odd constant times the channel number: the channels' noises are unrelated.
            random: 0x2545_F491_4F6C_DD1D
                ^ (channel as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15),
            scale: f64::from(1u32 << (bits - 1)),
        }
    }

    /// A uniform number in 0 to 1 (xorshift64*).
    fn uniform(&mut self) -> f64 {
        self.random ^= self.random >> 12;
        self.random ^= self.random << 25;
        self.random ^= self.random >> 27;
        (self.random.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// The next sample as an integer; full scale (±1.0) is the largest the bits can hold, and
    /// what is over it clips.
    pub fn next(&mut self, sample: f32) -> i32 {
        let x = if sample.is_finite() {
            f64::from(sample) * self.scale
        } else {
            0.0
        };
        let noise = match self.dither {
            Dither::None => 0.0,
            Dither::Tpdf | Dither::Shaped => self.uniform() - self.uniform(),
        };
        let wanted = if self.dither == Dither::Shaped {
            x - self
                .filter
                .iter()
                .zip(&self.errors)
                .map(|(c, e)| c * e)
                .sum::<f64>()
        } else {
            x
        };
        let rounded = (wanted + noise + 0.5).floor();
        if self.dither == Dither::Shaped {
            self.errors = [
                (rounded - wanted).clamp(-ERROR_LIMIT, ERROR_LIMIT),
                self.errors[0],
                self.errors[1],
            ];
        }
        rounded.clamp(-self.scale, self.scale - 1.0) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = 1 << 16;

    /// The error in steps of quantizing `signal` (given in steps) to 16 bits.
    fn errors(dither: Dither, signal: impl Fn(usize) -> f64) -> Vec<f64> {
        let mut q = Quantizer::new(dither, 16, 48_000, 0);
        (0..N)
            .map(|i| {
                let x = signal(i);
                f64::from(q.next((x / 32768.0) as f32)) - x
            })
            .collect()
    }

    fn mean(x: &[f64]) -> f64 {
        x.iter().sum::<f64>() / x.len() as f64
    }

    fn power(x: &[f64]) -> f64 {
        x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64
    }

    /// The mean power of `x` in the band `low` to `high` Hz at 48 kHz.
    fn band(x: &[f64], low: f64, high: f64) -> f64 {
        const SIZE: usize = 1024;
        let bin = 48_000.0 / SIZE as f64;
        let (a, b) = ((low / bin) as usize, (high / bin) as usize);
        let mut total = 0.0;
        for block in x.as_chunks::<SIZE>().0.iter().take(32) {
            for k in a..b {
                let (mut re, mut im) = (0.0, 0.0);
                for (i, v) in block.iter().enumerate() {
                    let w = std::f64::consts::TAU * (k * i) as f64 / SIZE as f64;
                    re += v * w.cos();
                    im -= v * w.sin();
                }
                total += re * re + im * im;
            }
        }
        total / (b - a) as f64
    }

    #[test]
    fn a_signal_below_one_step_is_lost_without_dither_and_kept_with_it() {
        let quiet = |_| 0.3;
        assert!(
            (mean(&errors(Dither::None, quiet)) + 0.3).abs() < 1e-6,
            "rounded away"
        );
        for dither in [Dither::Tpdf, Dither::Shaped] {
            let e = errors(dither, quiet);
            assert!(mean(&e).abs() < 0.02, "{dither:?} mean {}", mean(&e));
        }
    }

    #[test]
    fn tpdf_error_has_the_same_power_whatever_the_signal() {
        // Rounding (1/12) plus triangular noise of ±1 step (1/6) is 1/4 step².
        for offset in [0.0, 0.25, 0.5] {
            let e = errors(Dither::Tpdf, |_| 100.0 + offset);
            assert!((power(&e) - 0.25).abs() < 0.01, "{offset}: {}", power(&e));
        }
    }

    #[test]
    fn noise_shaping_moves_the_noise_up_in_frequency() {
        let ramp = |i: usize| (i as f64 * 0.0371).sin() * 1000.0;
        let flat = errors(Dither::Tpdf, ramp);
        let shaped = errors(Dither::Shaped, ramp);
        let gain = |low, high| 10.0 * (band(&shaped, low, high) / band(&flat, low, high)).log10();
        assert!(
            gain(100.0, 5_000.0) < -8.0,
            "lows {} dB",
            gain(100.0, 5_000.0)
        );
        assert!(
            gain(18_000.0, 23_000.0) > 6.0,
            "highs {} dB",
            gain(18_000.0, 23_000.0)
        );
    }

    #[test]
    fn exact_values_are_kept_without_dither_and_overs_clip() {
        let mut q = Quantizer::new(Dither::None, 16, 44_100, 0);
        for value in [-32768, -1, 0, 1, 12345, 32767] {
            assert_eq!(q.next(value as f32 / 32768.0), value);
        }
        assert_eq!(q.next(2.0), 32767);
        assert_eq!(q.next(-2.0), -32768);
        assert_eq!(q.next(f32::NAN), 0);
    }

    #[test]
    fn a_clipped_signal_does_not_wind_up_the_shaped_loop() {
        let mut q = Quantizer::new(Dither::Shaped, 16, 48_000, 0);
        for _ in 0..1000 {
            q.next(3.0);
        }
        // Back to silence: the output is near silence again within a few samples.
        let after: Vec<i32> = (0..64).map(|_| q.next(0.0)).collect();
        assert!(after[8..].iter().all(|v| v.abs() < 24), "{after:?}");
    }

    #[test]
    fn the_channels_have_unrelated_noise() {
        let mut a = Quantizer::new(Dither::Tpdf, 16, 48_000, 0);
        let mut b = Quantizer::new(Dither::Tpdf, 16, 48_000, 1);
        let same = (0..1000).filter(|_| a.next(0.0) == b.next(0.0)).count();
        // Two independent three-valued noises agree about 59 % of the time.
        assert!((500..700).contains(&same), "{same}");
    }
}

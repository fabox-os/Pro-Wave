//! What Limit Peaks does to a finished bounce before it is written: a ceiling for the
//! peaks.
//!
//! The ceiling is a look-ahead limiter whose detector looks for the peaks *between* the
//! samples as well (a 8-times oversampled estimate, the way a converter reconstructs the
//! wave), so a file that stays under it at -1 dB does not go over it on playback. The gain
//! comes down over the length of the look-ahead and goes back up at the release time, so
//! the limiter does not click. It delays the sound by [`TruePeakLimiter::latency`] frames;
//! the bounce takes that many frames off the start and runs the sound that long past the
//! end, so the file keeps its length and every sound its place.
//!
//! Prototype of the idea: the `dsp-limiter` crate of the LP-RS experiment (a brickwall
//! limiter with a true-peak detector). Its gain stepped down at once when a peak came into
//! the look-ahead; here it is ramped.

/// Samples of look-ahead the gain comes down over.
const LOOK_AHEAD: usize = 64;
/// The estimate's interpolator: taps for each of the eight phases.
const TAPS: usize = 48;
const PHASES: usize = 8;
/// The estimate of a peak comes after the peak: its interpolator is centred half its length
/// back.
const DETECTOR_LAG: usize = TAPS / 2;
/// The window the least gain is taken over (a peak is seen by the detector for this long).
const WINDOW: usize = LOOK_AHEAD + DETECTOR_LAG;
/// Frames the sound is delayed by.
const DELAY: usize = LOOK_AHEAD + DETECTOR_LAG;
/// How long the gain takes to come back, in seconds (to 63 % of the way).
const RELEASE_S: f64 = 0.1;

fn sinc(x: f32) -> f32 {
    if x.abs() < 1.0e-9 {
        1.0
    } else {
        let p = std::f32::consts::PI * x;
        p.sin() / p
    }
}

/// The eight branches of a Hann-windowed sinc interpolator, each of unity gain at 0 Hz.
fn branches() -> [[f32; TAPS]; PHASES] {
    let mut h = [[0.0f32; TAPS]; PHASES];
    for (p, branch) in h.iter_mut().enumerate() {
        let d = p as f32 / PHASES as f32;
        let mut sum = 0.0f32;
        for (k, tap) in branch.iter_mut().enumerate() {
            let t = k as f32 - (TAPS as f32 / 2.0 - 1.0) - d;
            let window = if t.abs() <= TAPS as f32 / 2.0 {
                0.5 * (1.0 + (std::f32::consts::PI * t / (TAPS as f32 / 2.0)).cos())
            } else {
                0.0
            };
            *tap = sinc(t) * window;
            sum += *tap;
        }
        for tap in branch.iter_mut() {
            *tap /= sum;
        }
    }
    h
}

/// A stereo limiter that holds the peaks, between the samples too, under a ceiling.
pub struct TruePeakLimiter {
    ceiling: f32,
    branches: [[f32; TAPS]; PHASES],
    /// The last samples of each channel, each kept twice so that they can be read in a row.
    history: [[f32; TAPS * 2]; 2],
    at: usize,
    /// The gain each estimate asks for, the last [`WINDOW`] of them.
    asked: [f32; WINDOW],
    asked_at: usize,
    /// The least of `asked` at each of the last [`LOOK_AHEAD`] frames, and their sum.
    least: [f32; LOOK_AHEAD],
    least_at: usize,
    least_sum: f64,
    /// The gain coming back up after a reduction.
    released: f32,
    rise: f32,
    delay: Box<[[f32; 2]; DELAY]>,
    delay_at: usize,
}

impl TruePeakLimiter {
    /// A limiter for `ceiling_db` (at most 0) at sample rate `rate`.
    pub fn new(ceiling_db: f32, rate: u32) -> Self {
        Self {
            ceiling: 10f32.powf(ceiling_db.min(0.0) / 20.0),
            branches: branches(),
            history: [[0.0; TAPS * 2]; 2],
            at: 0,
            asked: [1.0; WINDOW],
            asked_at: 0,
            least: [1.0; LOOK_AHEAD],
            least_at: 0,
            least_sum: LOOK_AHEAD as f64,
            released: 1.0,
            rise: (1.0 - (-1.0 / (RELEASE_S * f64::from(rate.max(1)))).exp()) as f32,
            delay: Box::new([[0.0; 2]; DELAY]),
            delay_at: 0,
        }
    }

    /// Frames the sound comes out after it went in.
    pub const fn latency() -> usize {
        DELAY
    }

    /// The largest value the detector sees at this frame: the samples, and what lies
    /// between them.
    fn estimate(&mut self, frame: [f32; 2]) -> f32 {
        self.at = (self.at + 1) % TAPS;
        let mut peak = 0.0f32;
        for (c, x) in frame.iter().enumerate() {
            self.history[c][self.at] = *x;
            self.history[c][self.at + TAPS] = *x;
            peak = peak.max(x.abs());
            // Newest first.
            let recent = self.history[c][self.at + 1..=self.at + TAPS].iter().rev();
            for branch in &self.branches {
                let y: f32 = recent.clone().zip(branch).map(|(h, t)| h * t).sum();
                peak = peak.max(y.abs());
            }
        }
        peak
    }

    /// Takes one frame in and gives the frame that went in [`Self::latency`] frames ago,
    /// with the gain that keeps it under the ceiling.
    pub fn process(&mut self, frame: [f32; 2]) -> [f32; 2] {
        let peak = self.estimate(frame);
        let ask = if peak > self.ceiling {
            self.ceiling / peak
        } else {
            1.0
        };
        self.asked[self.asked_at] = ask;
        self.asked_at = (self.asked_at + 1) % WINDOW;
        let least_now = self.asked.iter().fold(1.0f32, |m, v| m.min(*v));
        // The least over the window, averaged over the look-ahead: a ramp down to it that
        // reaches it where the peak is.
        self.least_sum += f64::from(least_now) - f64::from(self.least[self.least_at]);
        self.least[self.least_at] = least_now;
        self.least_at = (self.least_at + 1) % LOOK_AHEAD;
        let ramped = ((self.least_sum / LOOK_AHEAD as f64) as f32).min(1.0);
        // Back up slowly, but never above what the ramp allows.
        self.released = ramped.min(self.released + (1.0 - self.released) * self.rise);
        let gain = self.released;
        let old = self.delay[self.delay_at];
        self.delay[self.delay_at] = frame;
        self.delay_at = (self.delay_at + 1) % DELAY;
        [old[0] * gain, old[1] * gain]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn run(ceiling_db: f32, input: &[[f32; 2]]) -> Vec<[f32; 2]> {
        let mut l = TruePeakLimiter::new(ceiling_db, RATE);
        let mut out = Vec::with_capacity(input.len());
        for (i, f) in input
            .iter()
            .copied()
            .chain(std::iter::repeat_n([0.0; 2], TruePeakLimiter::latency()))
            .enumerate()
        {
            let y = l.process(f);
            if i >= TruePeakLimiter::latency() {
                out.push(y);
            }
        }
        out
    }

    /// The largest value of the wave between and at the samples of channel `c`, found with a
    /// much longer interpolator than the limiter's (16 points between the samples).
    fn true_peak(x: &[[f32; 2]]) -> f32 {
        let half = 48i64;
        let mut peak = 0.0f32;
        for n in 0..x.len() as i64 {
            for step in 0..16 {
                let at = n as f64 + f64::from(step) / 16.0;
                for c in 0..2 {
                    let mut y = 0.0f64;
                    for k in (n - half).max(0)..(n + half).min(x.len() as i64) {
                        let t = at - k as f64;
                        let s = if t.abs() < 1.0e-12 {
                            1.0
                        } else {
                            (std::f64::consts::PI * t).sin() / (std::f64::consts::PI * t)
                        };
                        let w =
                            0.5 * (1.0 + (std::f64::consts::PI * t / f64::from(half as i32)).cos());
                        y += f64::from(x[k as usize][c]) * s * w;
                    }
                    peak = peak.max(y.abs() as f32);
                }
            }
        }
        peak
    }

    fn db(x: f32) -> f32 {
        20.0 * x.log10()
    }

    fn sine(frames: usize, amp: f32, hz: f32, phase: f32) -> Vec<[f32; 2]> {
        (0..frames)
            .map(|i| {
                let v = (std::f32::consts::TAU * hz * i as f32 / RATE as f32 + phase).sin() * amp;
                [v, -v * 0.5]
            })
            .collect()
    }

    #[test]
    fn what_is_under_the_ceiling_passes_unchanged_and_in_place() {
        let input = sine(6000, 0.25, 440.0, 0.3);
        let out = run(-1.0, &input);
        assert_eq!(out.len(), input.len());
        for (a, b) in input.iter().zip(&out) {
            assert!((a[0] - b[0]).abs() < 1.0e-5 && (a[1] - b[1]).abs() < 1.0e-5);
        }
    }

    #[test]
    fn a_loud_sine_comes_out_under_the_ceiling_between_the_samples_too() {
        // A tone a quarter of the sample rate, whose peaks fall between the samples.
        let input = sine(9000, 1.4, RATE as f32 / 4.0, 0.7);
        for ceiling_db in [-0.1f32, -1.0, -6.0] {
            let out = run(ceiling_db, &input);
            let peak = true_peak(&out);
            assert!(
                db(peak) <= ceiling_db + 0.1,
                "ceiling {ceiling_db}: peak {} dB",
                db(peak)
            );
            // It is limited, not flattened: the samples are as far under the ceiling as they
            // were under the wave's peak between them (the tone is 1.4 at its peaks).
            let loud = out[4000..8000]
                .iter()
                .fold(0.0f32, |m, f| m.max(f[0].abs()));
            let sample_peak = input.iter().fold(0.0f32, |m, f| m.max(f[0].abs()));
            let want = sample_peak / 1.4 * 10f32.powf(ceiling_db / 20.0);
            assert!(
                (db(loud) - db(want)).abs() < 1.0,
                "{} dB, wanted {} dB",
                db(loud),
                db(want)
            );
        }
    }

    #[test]
    fn a_burst_of_noise_is_held_under_the_ceiling() {
        let mut seed = 12345u32;
        let mut r = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 8_388_608.0 - 1.0
        };
        let input: Vec<[f32; 2]> = (0..24_000)
            .map(|i| {
                let a = if (2000..2600).contains(&i) { 3.0 } else { 0.1 };
                [r() * a, r() * a]
            })
            .collect();
        let out = run(-1.0, &input);
        // White noise is the hardest sound for an estimate of the wave between the samples:
        // it has most of its sound near half the sample rate, where the interpolator is
        // weakest.
        assert!(
            db(true_peak(&out)) <= -1.0 + 0.5,
            "{} dB",
            db(true_peak(&out))
        );
        // Some time after the burst (the gain comes back over a tenth of a second) the quiet
        // noise is at its own level again.
        let level = |x: &[[f32; 2]]| x[20_000..23_000].iter().map(|f| f[0].abs()).sum::<f32>();
        assert!((level(&out) / level(&input) - 1.0).abs() < 0.05);
    }

    #[test]
    fn a_click_stays_on_its_frame() {
        let mut input = vec![[0.0f32; 2]; 3000];
        input[1500] = [1.8, 1.8];
        let out = run(-1.0, &input);
        let at = out
            .iter()
            .enumerate()
            .fold((0, 0.0f32), |m, (i, f)| {
                if f[0].abs() > m.1 {
                    (i, f[0].abs())
                } else {
                    m
                }
            })
            .0;
        assert_eq!(at, 1500);
    }

    #[test]
    fn silence_stays_silent_and_nothing_goes_wrong() {
        let out = run(-3.0, &vec![[0.0f32; 2]; 2000]);
        assert!(out.iter().all(|f| f[0] == 0.0 && f[1] == 0.0));
        let mut l = TruePeakLimiter::new(-1.0, RATE);
        for i in 0..5000 {
            let v = if i % 2 == 0 { 50.0 } else { -50.0 };
            let y = l.process([v, v]);
            assert!(y[0].is_finite() && y[0].abs() <= 1.0);
        }
    }
}

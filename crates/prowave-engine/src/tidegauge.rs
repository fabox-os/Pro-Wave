//! Tidegauge's measuring: how loud the mix is, the way a broadcaster counts it.
//!
//! Frames go in one at a time; the readings come out whenever the window asks for them:
//!
//! * momentary loudness (the last 400 ms) and short-term loudness (the last 3 s), in LUFS;
//! * integrated loudness of everything since the last reset, with the -70 LUFS and -10 LU gates;
//! * loudness range in LU (the spread between the quiet and the loud parts, -20 LU gate);
//! * the highest sample on each side, and the true peak (the signal between the samples);
//! * how alike the two sides are (+1 mono, 0 wide, -1 out of phase), and the points of the
//!   goniometer.
//!
//! The loudness follows ITU-R BS.1770-4 (K-weighting, 400 ms blocks overlapping by 75 %) and
//! EBU R128's gates and range, which are public standards. Memory stays the same however long
//! the measurement runs: the gated measures are kept in histograms of 0.1 LU steps.
//!
//! This runs on the UI thread, fed from the master tap ([`crate::Command::SetTidegaugeTap`]);
//! the audio thread only copies frames into a ring.
use std::f64::consts::PI;

/// Loudness shown for silence.
pub const FLOOR: f32 = -100.0;
/// Hops (100 ms each) in a 400 ms block and in a 3 s window.
const BLOCK_HOPS: usize = 4;
const WINDOW_HOPS: usize = 30;
/// The loudness histograms: 0.1 LU steps from -70 LUFS up to +10 LUFS.
const BINS: usize = 800;
const BIN_LU: f64 = 0.1;
const LOW_EDGE: f64 = -70.0;
/// Taps of the interpolator that finds the peaks between samples, and how many points it makes
/// between two samples.
const TAPS: usize = 12;
const STEPS: usize = 4;
/// Points the goniometer keeps.
pub const SCOPE_POINTS: usize = 1024;

/// What the window shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// Loudness of the last 400 ms and of the last 3 s, in LUFS ([`FLOOR`] before they exist).
    pub momentary: f32,
    pub short_term: f32,
    /// Loudness of everything gated in since the reset; `None` until something is loud enough.
    pub integrated: Option<f32>,
    /// Spread of the short-term loudness in LU; `None` until there is enough to tell.
    pub range: Option<f32>,
    /// Highest sample of each side, in dBFS.
    pub peak: [f32; 2],
    /// Highest level between the samples, in dBTP.
    pub true_peak: f32,
    /// Phase correlation of the two sides, -1 to +1.
    pub correlation: f32,
    /// Average level of each side over the last 600 ms, in dB: a full-scale sine reads 0, which
    /// is where the K-scales (K-12, K-14, K-20) put their own zero 12, 14 or 20 dB lower.
    pub rms: [f32; 2],
}

/// One biquad stage (transposed direct form II).
#[derive(Clone, Copy, Default)]
struct Stage {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Stage {
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// The K-weighting: a shelf that lifts the highs by about 4 dB, then a high-pass near 38 Hz.
fn k_weighting(rate: f64) -> [Stage; 2] {
    let shelf = {
        let (f0, gain_db, q) = (
            1_681.974_450_955_533,
            3.999_843_853_973_347,
            0.707_175_236_955_42,
        );
        let k = (PI * f0 / rate).tan();
        let vh = 10f64.powf(gain_db / 20.0);
        let vb = vh.powf(0.499_666_774_154_541_6);
        let a0 = 1.0 + k / q + k * k;
        Stage {
            b: [
                (vh + vb * k / q + k * k) / a0,
                2.0 * (k * k - vh) / a0,
                (vh - vb * k / q + k * k) / a0,
            ],
            a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
            z: [0.0; 2],
        }
    };
    let high_pass = {
        let (f0, q) = (38.135_470_876_024_44, 0.500_327_037_323_877_3);
        let k = (PI * f0 / rate).tan();
        let a0 = 1.0 + k / q + k * k;
        Stage {
            b: [1.0, -2.0, 1.0],
            a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
            z: [0.0; 2],
        }
    };
    [shelf, high_pass]
}

/// Loudness in LUFS of a mean square.
fn lufs(power: f64) -> f64 {
    -0.691 + 10.0 * power.log10()
}

/// Counts of blocks by loudness, with the energy they add up to, so a gate can be applied after
/// the fact.
struct Histogram {
    count: Vec<u64>,
    energy: Vec<f64>,
}

impl Histogram {
    fn new() -> Self {
        Self {
            count: vec![0; BINS],
            energy: vec![0.0; BINS],
        }
    }

    /// Adds a block of mean square `power`, unless it is under the absolute gate.
    fn add(&mut self, power: f64) {
        if power <= 0.0 {
            return;
        }
        let l = lufs(power);
        if l < LOW_EDGE {
            return;
        }
        let bin = (((l - LOW_EDGE) / BIN_LU) as usize).min(BINS - 1);
        self.count[bin] += 1;
        self.energy[bin] += power;
    }

    /// The first bin at or above `level` LUFS.
    fn bin_from(level: f64) -> usize {
        (((level - LOW_EDGE) / BIN_LU).ceil().max(0.0) as usize).min(BINS)
    }

    /// Mean energy and block count from bin `from` up.
    fn mean_from(&self, from: usize) -> Option<(f64, u64)> {
        let n: u64 = self.count[from..].iter().sum();
        (n > 0).then(|| (self.energy[from..].iter().sum::<f64>() / n as f64, n))
    }

    /// Loudness above the absolute gate and the relative gate `drop` LU under the loudness above
    /// the absolute one.
    fn gated(&self, drop: f64) -> Option<(f64, usize)> {
        let (mean, _) = self.mean_from(0)?;
        let from = Self::bin_from(lufs(mean) - drop);
        let (mean, _) = self.mean_from(from)?;
        Some((lufs(mean), from))
    }

    /// The loudness (bin centre) under which `fraction` of the blocks from bin `from` are.
    fn percentile(&self, from: usize, fraction: f64) -> f64 {
        let total: u64 = self.count[from..].iter().sum();
        let target = (total as f64 * fraction).ceil().max(1.0) as u64;
        let mut seen = 0;
        for (i, &c) in self.count.iter().enumerate().skip(from) {
            seen += c;
            if seen >= target {
                return LOW_EDGE + (i as f64 + 0.5) * BIN_LU;
            }
        }
        LOW_EDGE + BINS as f64 * BIN_LU
    }
}

/// Finds the peaks between samples: it makes [`STEPS`] - 1 points between each two samples by
/// windowed-sinc interpolation, which is plenty to read a peak to a fraction of a dB.
struct Between {
    history: [f32; TAPS],
}

impl Between {
    fn new() -> Self {
        Self {
            history: [0.0; TAPS],
        }
    }

    /// Takes a sample; returns the highest of the points between the one `TAPS / 2` samples ago
    /// and its successor (and that sample itself).
    fn push(&mut self, x: f32, taps: &[[f32; TAPS]; STEPS - 1]) -> f32 {
        self.history.copy_within(1.., 0);
        self.history[TAPS - 1] = x;
        let mut top = self.history[TAPS / 2 - 1].abs();
        for row in taps {
            let y: f32 = self.history.iter().zip(row).map(|(h, t)| h * t).sum();
            top = top.max(y.abs());
        }
        top
    }
}

/// The weights of the interpolator for each point between two samples.
fn between_taps() -> [[f32; TAPS]; STEPS - 1] {
    let mut out = [[0.0; TAPS]; STEPS - 1];
    for (step, row) in out.iter_mut().enumerate() {
        let f = (step + 1) as f64 / STEPS as f64;
        for (k, w) in row.iter_mut().enumerate() {
            // The point sits `f` after the sample at index TAPS / 2 - 1.
            let t = f - (k as f64 - (TAPS / 2 - 1) as f64);
            let sinc = if t.abs() < 1e-9 {
                1.0
            } else {
                (PI * t).sin() / (PI * t)
            };
            let window = 0.5 * (1.0 + (PI * t / (TAPS as f64 / 2.0)).cos());
            *w = (sinc * window) as f32;
        }
    }
    out
}

pub struct Tidegauge {
    rate: f64,
    filters: [[Stage; 2]; 2],
    hop_len: usize,
    hop_fill: usize,
    hop_sum: f64,
    /// Mean square of each of the last hops (both sides added), newest at `hop_at - 1`.
    hops: [f64; WINDOW_HOPS],
    hop_at: usize,
    hops_seen: usize,
    blocks: Histogram,
    windows: Histogram,
    peak: [f32; 2],
    true_peak: f32,
    between: [Between; 2],
    taps: [[f32; TAPS]; STEPS - 1],
    /// Running averages of l·l, r·r and l·r, with the weight each new sample gets.
    sums: [f64; 3],
    follow: f64,
    /// Running mean square of each side over about 600 ms, and the weight a new sample gets.
    squares: [f64; 2],
    rms_follow: f64,
    scope: Vec<[f32; 2]>,
    scope_at: usize,
    scope_every: usize,
    scope_skip: usize,
}

impl Tidegauge {
    pub fn new(rate: u32) -> Self {
        let rate = f64::from(rate.clamp(8_000, 384_000));
        let stage = k_weighting(rate);
        Self {
            rate,
            filters: [stage, stage],
            hop_len: (rate * 0.1).round() as usize,
            hop_fill: 0,
            hop_sum: 0.0,
            hops: [0.0; WINDOW_HOPS],
            hop_at: 0,
            hops_seen: 0,
            blocks: Histogram::new(),
            windows: Histogram::new(),
            peak: [0.0; 2],
            true_peak: 0.0,
            between: [Between::new(), Between::new()],
            taps: between_taps(),
            sums: [0.0; 3],
            follow: 1.0 - (-1.0 / (0.3 * rate)).exp(),
            squares: [0.0; 2],
            rms_follow: 1.0 - (-1.0 / (0.6 * rate)).exp(),
            scope: vec![[0.0; 2]; SCOPE_POINTS],
            scope_at: 0,
            scope_every: ((rate / 16_000.0) as usize).max(1),
            scope_skip: 0,
        }
    }

    /// Starts the measurement over: loudness, range and peaks.
    pub fn reset(&mut self) {
        let fresh = Self::new(self.rate as u32);
        *self = fresh;
    }

    /// Forgets the peaks only.
    pub fn reset_peaks(&mut self) {
        self.peak = [0.0; 2];
        self.true_peak = 0.0;
    }

    /// One frame of the mix (left, right).
    pub fn push(&mut self, l: f32, r: f32) {
        let (l, r) = (sane(l), sane(r));
        self.peak[0] = self.peak[0].max(l.abs());
        self.peak[1] = self.peak[1].max(r.abs());
        for (square, x) in self.squares.iter_mut().zip([l, r]) {
            *square += self.rms_follow * (f64::from(x) * f64::from(x) - *square);
        }
        let top = self.between[0]
            .push(l, &self.taps)
            .max(self.between[1].push(r, &self.taps));
        self.true_peak = self.true_peak.max(top);

        for (side, x) in [l, r].into_iter().enumerate() {
            let mut y = f64::from(x);
            for stage in self.filters[side].iter_mut() {
                y = stage.run(y);
            }
            self.hop_sum += y * y;
        }
        self.hop_fill += 1;
        if self.hop_fill >= self.hop_len {
            self.close_hop();
        }

        let (a, b) = (f64::from(l), f64::from(r));
        for (sum, v) in self.sums.iter_mut().zip([a * a, b * b, a * b]) {
            *sum += self.follow * (v - *sum);
        }
        self.scope_skip += 1;
        if self.scope_skip >= self.scope_every {
            self.scope_skip = 0;
            self.scope[self.scope_at] = [l, r];
            self.scope_at = (self.scope_at + 1) % SCOPE_POINTS;
        }
    }

    /// A tenth of a second is complete: it joins the blocks and windows that end here.
    fn close_hop(&mut self) {
        self.hops[self.hop_at] = self.hop_sum / self.hop_len as f64;
        self.hop_at = (self.hop_at + 1) % WINDOW_HOPS;
        self.hops_seen += 1;
        self.hop_sum = 0.0;
        self.hop_fill = 0;
        if self.hops_seen >= BLOCK_HOPS {
            let power = self.recent(BLOCK_HOPS);
            self.blocks.add(power);
        }
        if self.hops_seen >= WINDOW_HOPS {
            let power = self.recent(WINDOW_HOPS);
            self.windows.add(power);
        }
    }

    /// Mean square over the last `n` hops.
    fn recent(&self, n: usize) -> f64 {
        let mut sum = 0.0;
        for back in 1..=n {
            sum += self.hops[(self.hop_at + WINDOW_HOPS - back) % WINDOW_HOPS];
        }
        sum / n as f64
    }

    fn loudness_of(&self, n: usize) -> f32 {
        if self.hops_seen < n {
            return FLOOR;
        }
        let power = self.recent(n);
        if power <= 0.0 {
            return FLOOR;
        }
        (lufs(power) as f32).max(FLOOR)
    }

    pub fn reading(&self) -> Reading {
        let integrated = self.blocks.gated(10.0).map(|(l, _)| l as f32);
        let range = self.windows.gated(20.0).and_then(|(_, from)| {
            let (_, n) = self.windows.mean_from(from)?;
            (n >= 2).then(|| {
                (self.windows.percentile(from, 0.95) - self.windows.percentile(from, 0.10)) as f32
            })
        });
        let [ll, rr, lr] = self.sums;
        let correlation = if ll * rr > 1e-18 {
            (lr / (ll * rr).sqrt()).clamp(-1.0, 1.0) as f32
        } else {
            0.0
        };
        Reading {
            momentary: self.loudness_of(BLOCK_HOPS),
            short_term: self.loudness_of(WINDOW_HOPS),
            integrated,
            range,
            peak: [db(self.peak[0]), db(self.peak[1])],
            true_peak: db(self.true_peak),
            correlation,
            rms: self.squares.map(|m| {
                // A full-scale sine has a mean square of 1/2; that is the zero of the scale.
                if m > 1e-12 {
                    ((10.0 * (2.0 * m).log10()) as f32).max(FLOOR)
                } else {
                    FLOOR
                }
            }),
        }
    }

    /// The goniometer's points, oldest first, left and right as they were.
    pub fn scope(&self) -> impl Iterator<Item = [f32; 2]> + '_ {
        let (new, old) = self.scope.split_at(self.scope_at);
        old.iter().chain(new.iter()).copied()
    }
}

fn sane(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

fn db(x: f32) -> f32 {
    if x <= 1e-5 {
        FLOOR
    } else {
        (20.0 * x.log10()).max(FLOOR)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn feed(g: &mut Tidegauge, secs: f32, mut frame: impl FnMut(usize) -> (f32, f32)) {
        let n = (secs * g.rate as f32) as usize;
        for i in 0..n {
            let (l, r) = frame(i);
            g.push(l, r);
        }
    }

    fn sine(g: &Tidegauge, hz: f32, amp: f32) -> impl Fn(usize) -> f32 {
        let rate = g.rate as f32;
        move |i| amp * (2.0 * std::f32::consts::PI * hz * i as f32 / rate).sin()
    }

    #[test]
    fn a_full_scale_997_hz_sine_in_one_side_is_minus_three_lufs() {
        // The calibration point of BS.1770: -3.01 LUFS.
        for rate in [44_100, 48_000, 96_000] {
            let mut g = Tidegauge::new(rate);
            let s = sine(&g, 997.0, 1.0);
            feed(&mut g, 6.0, |i| (s(i), 0.0));
            let r = g.reading();
            assert!((r.momentary + 3.01).abs() < 0.1, "{rate}: {r:?}");
            assert!((r.short_term + 3.01).abs() < 0.1, "{rate}: {r:?}");
            let integrated = r.integrated.expect("loud enough");
            assert!((integrated + 3.01).abs() < 0.1, "{rate}: {r:?}");
        }
    }

    #[test]
    fn both_sides_are_three_decibels_louder_than_one() {
        let mut g = Tidegauge::new(48_000);
        let s = sine(&g, 997.0, 0.1);
        feed(&mut g, 5.0, |i| (s(i), s(i)));
        // -20 dBFS peak in both sides: -20 LUFS.
        let r = g.reading();
        assert!((r.momentary + 20.0).abs() < 0.15, "{r:?}");
    }

    #[test]
    fn a_full_scale_sine_reads_zero_on_the_rms_scale_and_square_waves_read_three_more() {
        let mut g = Tidegauge::new(48_000);
        let s = sine(&g, 997.0, 1.0);
        feed(&mut g, 4.0, |i| (s(i), 0.5 * s(i)));
        let r = g.reading();
        assert!(
            r.rms[0].abs() < 0.1 && (r.rms[1] + 6.02).abs() < 0.1,
            "{r:?}"
        );
        let mut g = Tidegauge::new(48_000);
        feed(&mut g, 4.0, |i| {
            if i % 100 < 50 {
                (1.0, -1.0)
            } else {
                (-1.0, 1.0)
            }
        });
        assert!((g.reading().rms[0] - 3.01).abs() < 0.1);
        g.reset();
        assert_eq!(g.reading().rms, [FLOOR, FLOOR]);
    }

    #[test]
    fn silence_has_no_integrated_loudness() {
        let mut g = Tidegauge::new(48_000);
        feed(&mut g, 4.0, |_| (0.0, 0.0));
        let r = g.reading();
        assert_eq!(r.integrated, None);
        assert_eq!(r.range, None);
        assert_eq!(r.momentary, FLOOR);
        assert_eq!(r.peak, [FLOOR, FLOOR]);
    }

    #[test]
    fn the_gates_ignore_the_quiet_parts() {
        let mut loud = Tidegauge::new(48_000);
        let mut both = Tidegauge::new(48_000);
        let s = sine(&loud, 440.0, 0.5);
        feed(&mut loud, 6.0, |i| (s(i), s(i)));
        feed(&mut both, 6.0, |i| (s(i), s(i)));
        // Then 8 s that is 40 dB down: under the relative gate.
        feed(&mut both, 8.0, |i| (s(i) * 0.01, s(i) * 0.01));
        let (a, b) = (
            loud.reading().integrated.expect("loud"),
            both.reading().integrated.expect("loud"),
        );
        assert!((a - b).abs() < 0.2, "{a} against {b}");
        // Nothing under -70 LUFS counts at all.
        let mut hush = Tidegauge::new(48_000);
        let s = sine(&hush, 440.0, 0.0001);
        feed(&mut hush, 5.0, |i| (s(i), s(i)));
        assert_eq!(hush.reading().integrated, None);
    }

    #[test]
    fn the_range_is_the_spread_between_loud_and_quiet_parts() {
        let mut g = Tidegauge::new(48_000);
        let s = sine(&g, 440.0, 1.0);
        // 20 s at -20 dB under 20 s at -30 dB: the second part is 10 LU down, and inside the
        // -20 LU gate.
        feed(&mut g, 20.0, |i| (s(i) * 0.1, s(i) * 0.1));
        feed(&mut g, 20.0, |i| (s(i) * 0.0316, s(i) * 0.0316));
        let range = g.reading().range.expect("enough to tell");
        assert!((range - 10.0).abs() < 1.0, "{range}");
        // A steady sound has none to speak of.
        let mut steady = Tidegauge::new(48_000);
        feed(&mut steady, 20.0, |i| (s(i) * 0.1, s(i) * 0.1));
        assert!(steady.reading().range.expect("enough") < 0.5);
    }

    #[test]
    fn the_true_peak_finds_what_lies_between_the_samples() {
        // A sine at a quarter of the rate, 45 degrees in: every sample is 0.7071 of the
        // amplitude but the wave itself reaches 1.0.
        let mut g = Tidegauge::new(48_000);
        feed(&mut g, 1.0, |i| {
            let v =
                (std::f32::consts::FRAC_PI_2 * (i % 4) as f32 + std::f32::consts::FRAC_PI_4).sin();
            (v, v)
        });
        let r = g.reading();
        assert!((r.peak[0] + 3.01).abs() < 0.05, "{r:?}");
        assert!(r.true_peak > -0.3 && r.true_peak < 0.3, "{r:?}");
        g.reset_peaks();
        assert_eq!(g.reading().true_peak, FLOOR);
    }

    #[test]
    fn the_correlation_tells_mono_from_out_of_phase() {
        let mut g = Tidegauge::new(48_000);
        let s = sine(&g, 300.0, 0.5);
        feed(&mut g, 2.0, |i| (s(i), s(i)));
        assert!(g.reading().correlation > 0.99);
        let mut g = Tidegauge::new(48_000);
        feed(&mut g, 2.0, |i| (s(i), -s(i)));
        assert!(g.reading().correlation < -0.99);
        // Two different pitches have little in common.
        let mut g = Tidegauge::new(48_000);
        let t = sine(&g, 457.0, 0.5);
        feed(&mut g, 4.0, |i| (s(i), t(i)));
        assert!(g.reading().correlation.abs() < 0.2);
    }

    #[test]
    fn reset_starts_over_and_bad_samples_are_ignored() {
        let mut g = Tidegauge::new(48_000);
        let s = sine(&g, 997.0, 0.5);
        feed(&mut g, 3.0, |i| (s(i), s(i)));
        assert!(g.reading().integrated.is_some());
        g.push(f32::NAN, f32::INFINITY);
        assert!(g.reading().peak[0].is_finite());
        g.reset();
        let r = g.reading();
        assert_eq!((r.integrated, r.momentary), (None, FLOOR));
        assert_eq!(g.scope().count(), SCOPE_POINTS);
    }
}

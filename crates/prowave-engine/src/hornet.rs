//! Hornet Compressor: Pro Wave's FET-style peak compressor, as an Audio FX slot effect.
//!
//! Logic Pro equivalent: the Vintage FET model of the Compressor. It behaves like the classic
//! studio FET limiters of the late 1960s: very fast, a little coloured, and at its best
//! pushed hard on vocals, drums and bass. Written from scratch for Pro Wave from the published
//! behaviour of such units (their control ranges and the way a feedback FET compressor
//! works), not from any other program's code.
//!
//! - **Input** drives the signal into a fixed threshold, as on the hardware: more Input, more
//!   compression. **Output** sets the level after it.
//! - **Attack** and **Release** are dials from 1 to 7, 7 the fastest: attack from 800 µs down
//!   to 20 µs, release from 1.1 s down to 50 ms.
//! - **Ratio** is 4:1, 8:1, 12:1, 20:1 or **All**, all the ratio buttons pressed at once: a
//!   very hard, wide-kneed limit with more colour, the famous aggressive setting. Lower
//!   ratios have a softer knee.
//! - The detector listens after the gain cell (feedback), follows the peaks of the waveform,
//!   and at fast settings ripples with low notes, which is where the gritty, exciting sound of
//!   these compressors comes from. The gain cell adds a little second harmonic that grows with
//!   the gain reduction, and the output stage rounds off peaks gently near full scale.
//! - **Mix** blends in the dry sound (parallel compression) and **Stereo Link** makes both
//!   channels take the larger gain reduction, for buses; off, the channels work alone.
//!
//! Everything is allocation free after it is made, adds no delay and is safe for any
//! parameter value.

/// Parameter numbers.
pub mod idx {
    pub const INPUT: usize = 0;
    pub const OUTPUT: usize = 1;
    pub const ATTACK: usize = 2;
    pub const RELEASE: usize = 3;
    pub const RATIO: usize = 4;
    pub const MIX: usize = 5;
    pub const LINK: usize = 6;
    pub const COUNT: usize = 7;
}

/// Where compression starts at the detector, in dBFS, with Input at 0 dB.
pub const THRESHOLD_DB: f32 = -18.0;
/// The Attack and Release dials run from 1 (slowest) to 7 (fastest).
pub const DIAL_MIN: f32 = 1.0;
pub const DIAL_MAX: f32 = 7.0;
/// The ratio settings, in the order of the Ratio selector.
pub const RATIO_NAMES: [&str; 5] = ["4:1", "8:1", "12:1", "20:1", "All"];

/// One ratio setting: how hard it limits above the threshold (gain reduction per dB over, at
/// the detector: ratio - 1), how wide its knee is in dB, how much it raises the threshold, and
/// how much colour the gain cell adds.
#[derive(Clone, Copy, Debug)]
struct Setting {
    slope: f32,
    knee: f32,
    threshold_shift: f32,
    colour: f32,
}

const SETTINGS: [Setting; 5] = [
    Setting {
        slope: 3.0,
        knee: 8.0,
        threshold_shift: 0.0,
        colour: 1.0,
    },
    Setting {
        slope: 7.0,
        knee: 6.0,
        threshold_shift: 0.0,
        colour: 1.0,
    },
    Setting {
        slope: 11.0,
        knee: 4.0,
        threshold_shift: 0.0,
        colour: 1.0,
    },
    Setting {
        slope: 19.0,
        knee: 3.0,
        threshold_shift: 0.0,
        colour: 1.0,
    },
    // All: about 40:1 with a knee as wide as 4:1's, starting a little earlier, and gritty.
    Setting {
        slope: 39.0,
        knee: 12.0,
        threshold_shift: -2.0,
        colour: 2.5,
    },
];

/// The second-harmonic colour of the gain cell at full colour (20 dB or more of reduction).
const COLOUR: f32 = 0.08;
/// Where the output stage starts to round off, in linear full scale.
const SOFT_START: f32 = 0.8;

/// The name of Ratio selector position `v`.
pub fn ratio_name(v: f32) -> &'static str {
    RATIO_NAMES[ratio_index(v)]
}

fn ratio_index(v: f32) -> usize {
    if v.is_finite() {
        (v.round().max(0.0) as usize).min(RATIO_NAMES.len() - 1)
    } else {
        0
    }
}

fn dial(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(DIAL_MIN, DIAL_MAX)
    } else {
        4.0
    }
}

/// The attack time of Attack dial position `v`, in microseconds: 800 µs at 1 to 20 µs at 7,
/// in equal steps of the logarithm.
pub fn attack_us(v: f32) -> f32 {
    800.0 * (20.0f32 / 800.0).powf((dial(v) - DIAL_MIN) / (DIAL_MAX - DIAL_MIN))
}

/// The release time of Release dial position `v`, in milliseconds: 1100 ms at 1 to 50 ms at 7,
/// in equal steps of the logarithm.
pub fn release_ms(v: f32) -> f32 {
    1100.0 * (50.0f32 / 1100.0).powf((dial(v) - DIAL_MIN) / (DIAL_MAX - DIAL_MIN))
}

/// The gain reduction (dB, 0 or more) the detector asks for at a detector level of `level_db`.
fn reduction_for(level_db: f32, s: &Setting) -> f32 {
    let over = level_db - (THRESHOLD_DB + s.threshold_shift);
    let half = 0.5 * s.knee;
    if over <= -half {
        0.0
    } else if over >= half {
        s.slope * over
    } else {
        let x = over + half;
        s.slope * x * x / (2.0 * s.knee)
    }
}

/// The steady output level (dBFS) for a steady input level `input_db` with parameters `pr`,
/// before Mix and the output stage's rounding: the curve the effect window draws. The feedback
/// loop settles where the detector's level `y` satisfies `y = input + Input - reduction(y)`.
pub fn static_out_db(input_db: f32, pr: &[f32]) -> f32 {
    let get = |i: usize, d: f32| pr.get(i).copied().filter(|v| v.is_finite()).unwrap_or(d);
    let x = input_db + get(idx::INPUT, 0.0).clamp(-24.0, 24.0);
    let s = &SETTINGS[ratio_index(get(idx::RATIO, 0.0))];
    // y + reduction(y) rises with y, so bisection finds the one point where it equals x.
    let (mut lo, mut hi) = (x - 200.0, x);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if mid + reduction_for(mid, s) > x {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    0.5 * (lo + hi) + get(idx::OUTPUT, 0.0).clamp(-24.0, 24.0)
}

/// The state of one Hornet Compressor.
#[derive(Clone, Debug)]
pub(crate) struct HornetState {
    input: f32,
    output: f32,
    setting: Setting,
    attack: f32,
    release: f32,
    mix: f32,
    link: bool,
    /// The gain reduction of each channel, in dB.
    reduction: [f32; 2],
    /// The colour stage's DC blocker, per channel: last input and output.
    dc: [(f32, f32); 2],
    dc_pole: f32,
}

impl HornetState {
    pub(crate) fn new(sr: f32) -> Self {
        let mut s = Self {
            input: 1.0,
            output: 1.0,
            setting: SETTINGS[0],
            attack: 1.0,
            release: 1.0,
            mix: 1.0,
            link: true,
            reduction: [0.0; 2],
            dc: [(0.0, 0.0); 2],
            dc_pole: 0.999,
        };
        let mut defaults = [0.0; crate::fx::MAX_FX_PARAMS];
        for (d, info) in defaults.iter_mut().zip(crate::fx::FxKind::FetComp.params()) {
            *d = info.default;
        }
        s.retune(&defaults, sr);
        s
    }

    pub(crate) fn reset(&mut self) {
        self.reduction = [0.0; 2];
        self.dc = [(0.0, 0.0); 2];
    }

    /// The larger gain reduction of the two channels, in dB.
    pub(crate) fn reduction_db(&self) -> f32 {
        self.reduction[0].max(self.reduction[1])
    }

    /// Moves the dials: `pr` are the parameters, `sr` the sample rate.
    pub(crate) fn retune(&mut self, pr: &[f32; crate::fx::MAX_FX_PARAMS], sr: f32) {
        let num = |v: f32, lo: f32, hi: f32, default: f32| {
            if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                default
            }
        };
        let sr = if sr.is_finite() && sr > 0.0 {
            sr
        } else {
            48_000.0
        };
        let db = |v: f32| 10f32.powf(v / 20.0);
        self.input = db(num(pr[idx::INPUT], -24.0, 24.0, 0.0));
        self.output = db(num(pr[idx::OUTPUT], -24.0, 24.0, 0.0));
        self.setting = SETTINGS[ratio_index(pr[idx::RATIO])];
        // One-pole smoothing: the share of the gap closed each sample.
        let coeff = |seconds: f32| 1.0 - (-1.0 / (seconds * sr)).exp();
        self.attack = coeff(attack_us(pr[idx::ATTACK]) * 1e-6);
        self.release = coeff(release_ms(pr[idx::RELEASE]) * 1e-3);
        self.mix = num(pr[idx::MIX], 0.0, 100.0, 100.0) * 0.01;
        self.link = num(pr[idx::LINK], 0.0, 1.0, 1.0) >= 0.5;
        // The DC blocker after the colour stage: a high pass at about 5 Hz.
        self.dc_pole = (-std::f32::consts::TAU * 5.0 / sr).exp();
    }

    /// One stereo sample through the compressor.
    #[inline]
    pub(crate) fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let dry = [l, r];
        let s = self.setting;
        // The gain cell uses the reduction found so far (the detector listens after it).
        let mut cell = [0.0f32; 2];
        let mut want = [0.0f32; 2];
        for ch in 0..2 {
            let g = 10f32.powf(-self.reduction[ch] / 20.0);
            cell[ch] = dry[ch] * self.input * g;
            let level = cell[ch].abs().max(1e-9);
            want[ch] = reduction_for(20.0 * level.log10(), &s);
        }
        if self.link {
            let m = want[0].max(want[1]);
            want = [m, m];
        }
        for (reduction, &want_ch) in self.reduction.iter_mut().zip(want.iter()) {
            let k = if want_ch > *reduction {
                self.attack
            } else {
                self.release
            };
            *reduction += (want_ch - *reduction) * k;
            if !reduction.is_finite() {
                *reduction = 0.0;
            }
        }
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            // The FET's even-order colour grows with the reduction.
            let amount = (self.reduction[ch] / 20.0).min(1.0) * COLOUR * s.colour;
            let y = cell[ch] + amount * cell[ch] * cell[ch];
            let (last_in, last_out) = self.dc[ch];
            let blocked = y - last_in + self.dc_pole * last_out;
            self.dc[ch] = (y, blocked);
            let wet = soft_limit(blocked * self.output);
            out[ch] = if self.mix >= 1.0 {
                wet
            } else {
                dry[ch] * (1.0 - self.mix) + wet * self.mix
            };
        }
        (out[0], out[1])
    }
}

/// The output stage: straight up to [`SOFT_START`], then rounding off smoothly towards full
/// scale (the slope stays continuous).
#[inline]
fn soft_limit(x: f32) -> f32 {
    let a = x.abs();
    if a <= SOFT_START {
        x
    } else {
        let room = 1.0 - SOFT_START;
        let y = SOFT_START + room * ((a - SOFT_START) / room).tanh();
        y.copysign(x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::{Fx, FxKind, MAX_FX_PARAMS};

    const SR: f32 = 48_000.0;

    fn params(set: &[(usize, f32)]) -> [f32; MAX_FX_PARAMS] {
        let mut p = FxKind::FetComp.defaults();
        for &(i, v) in set {
            p[i] = v;
        }
        p
    }

    fn fx(set: &[(usize, f32)]) -> Fx {
        Fx::new(FxKind::FetComp, params(set), false, SR)
    }

    fn sine(f: &mut Fx, hz: f32, amp: f32, secs: f32) -> Vec<f32> {
        let n = (secs * SR) as usize;
        (0..n)
            .map(|i| {
                let x = amp * (std::f32::consts::TAU * hz * i as f32 / SR).sin();
                f.process(x, x).0
            })
            .collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn dials_cover_the_published_ranges() {
        assert!((attack_us(1.0) - 800.0).abs() < 0.5);
        assert!((attack_us(7.0) - 20.0).abs() < 0.05);
        assert!((release_ms(1.0) - 1100.0).abs() < 0.5);
        assert!((release_ms(7.0) - 50.0).abs() < 0.05);
        assert!(attack_us(4.0) < attack_us(3.0));
        assert_eq!(ratio_name(0.0), "4:1");
        assert_eq!(ratio_name(4.0), "All");
        assert_eq!(ratio_name(f32::NAN), "4:1");
        assert_eq!(ratio_name(99.0), "All");
    }

    #[test]
    fn quiet_sound_passes_and_loud_sound_is_held_by_the_ratio() {
        // Well under the threshold: through untouched (up to the DC blocker).
        let mut f = fx(&[]);
        let out = sine(&mut f, 1000.0, 0.02, 0.5);
        let tail = &out[out.len() / 2..];
        assert!((rms(tail) / (0.02 / 2f32.sqrt()) - 1.0).abs() < 0.01);
        assert!(f.reduction_db() < 0.01);
        // 20 dB over at 4:1 and at 20:1: the static curve says where it lands.
        for (ratio, pos) in [(4.0, 0.0), (20.0, 3.0)] {
            let mut f = fx(&[(idx::RATIO, pos), (idx::ATTACK, 5.0), (idx::RELEASE, 5.0)]);
            let amp = 10f32.powf((THRESHOLD_DB + 20.0) / 20.0);
            let out = sine(&mut f, 1000.0, amp, 1.0);
            let peak = out[out.len() / 2..]
                .iter()
                .fold(0f32, |m, v| m.max(v.abs()));
            let got = 20.0 * peak.log10();
            let want = static_out_db(THRESHOLD_DB + 20.0, &params(&[(idx::RATIO, pos)]));
            assert!((got - want).abs() < 1.5, "{ratio}:1: {got} vs {want}");
            assert!(got < THRESHOLD_DB + 20.0 / ratio + 3.0, "{ratio}:1: {got}");
        }
    }

    #[test]
    fn more_input_means_more_compression() {
        let mut soft = fx(&[(idx::INPUT, 0.0)]);
        let mut hard = fx(&[(idx::INPUT, 12.0)]);
        sine(&mut soft, 500.0, 0.3, 0.5);
        sine(&mut hard, 500.0, 0.3, 0.5);
        assert!(hard.reduction_db() > soft.reduction_db() + 5.0);
    }

    #[test]
    fn fast_settings_add_colour_and_all_buttons_add_more() {
        // Second harmonic of a 100 Hz tone, compressed by about 10 dB, at the fastest dials.
        let h2 = |pos: f32| {
            let mut f = fx(&[
                (idx::RATIO, pos),
                (idx::ATTACK, 7.0),
                (idx::RELEASE, 7.0),
                (idx::INPUT, 10.0),
            ]);
            let out = sine(&mut f, 100.0, 0.25, 1.0);
            let tail = &out[out.len() / 2..];
            let goertzel = |hz: f32| {
                let k = 2.0 * (std::f32::consts::TAU * hz / SR).cos();
                let (mut s1, mut s2) = (0.0f32, 0.0f32);
                for &v in tail {
                    let s0 = v + k * s1 - s2;
                    s2 = s1;
                    s1 = s0;
                }
                (s1 * s1 + s2 * s2 - k * s1 * s2).sqrt()
            };
            goertzel(200.0) / goertzel(100.0)
        };
        let (four, all) = (h2(0.0), h2(4.0));
        assert!(four > 0.001, "4:1 colour {four}");
        assert!(four < 0.05, "4:1 colour {four}");
        assert!(all > four, "All {all} vs 4:1 {four}");
    }

    #[test]
    fn attack_and_release_follow_the_dials() {
        // A burst 20 dB over the threshold: the fast attack reaches most of its reduction
        // within a millisecond, the slow one does not; the fast release lets go sooner.
        let burst = |a: f32, r: f32| {
            let mut f = fx(&[(idx::ATTACK, a), (idx::RELEASE, r)]);
            let amp = 10f32.powf((THRESHOLD_DB + 20.0) / 20.0);
            let n_on = (0.3 * SR) as usize;
            let mut after_1ms = 0.0;
            let mut peak = 0.0f32;
            for i in 0..n_on {
                let x = amp * (std::f32::consts::TAU * 2000.0 * i as f32 / SR).sin();
                f.process(x, x);
                if i == (0.001 * SR) as usize {
                    after_1ms = f.reduction_db();
                }
                peak = peak.max(f.reduction_db());
            }
            for _ in 0..(0.2 * SR) as usize {
                f.process(0.0, 0.0);
            }
            (after_1ms / peak, f.reduction_db() / peak)
        };
        let (fast_on, fast_left) = burst(7.0, 7.0);
        let (slow_on, slow_left) = burst(1.0, 1.0);
        assert!(fast_on > 0.8, "fast attack {fast_on}");
        assert!(slow_on < fast_on, "slow attack {slow_on}");
        assert!(fast_left < 0.1, "fast release {fast_left}");
        assert!(slow_left > 0.5, "slow release {slow_left}");
    }

    #[test]
    fn link_and_mix() {
        // Only the left is loud: linked, the right is turned down with it; alone, it is not.
        let run = |link: f32| {
            let mut f = fx(&[(idx::LINK, link)]);
            let mut right = 0.0f32;
            for i in 0..(0.5 * SR) as usize {
                let x = 0.5 * (std::f32::consts::TAU * 1000.0 * i as f32 / SR).sin();
                let y = 0.01 * (std::f32::consts::TAU * 1000.0 * i as f32 / SR).sin();
                right = right.max(f.process(x, y).1.abs());
            }
            right
        };
        assert!(run(1.0) < 0.5 * run(0.0));
        // Mix at 0: the dry sound only.
        let mut f = fx(&[(idx::MIX, 0.0), (idx::INPUT, 20.0)]);
        for i in 0..1000 {
            let x = 0.5 * (i as f32 * 0.05).sin();
            let (l, _) = f.process(x, x);
            assert!((l - x).abs() < 1e-6);
        }
    }

    #[test]
    fn wild_values_and_signals_stay_finite() {
        let mut p = [f32::NAN; MAX_FX_PARAMS];
        p[idx::INPUT] = f32::INFINITY;
        let mut f = Fx::new(FxKind::FetComp, p, false, SR);
        for x in [0.0, 1e30, -1e30, f32::MIN_POSITIVE, 3.0, -3.0, 0.0] {
            let (l, r) = f.process(x, -x);
            assert!(
                l.is_finite() && r.is_finite() && l.abs() <= 1.0 && r.abs() <= 1.0,
                "{x}"
            );
        }
        // A second of silence stays silent.
        let mut f = fx(&[]);
        for _ in 0..SR as usize {
            let (l, r) = f.process(0.0, 0.0);
            assert!(l == 0.0 && r == 0.0);
        }
    }
}

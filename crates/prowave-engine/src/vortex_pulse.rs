//! Vortex Pulse: a compression sustainer pedal, as an Audio FX slot effect.
//!
//! Logic Pro equivalent: the compressor pedals of the Pedalboard. A hard-knee, fixed-threshold,
//! high-ratio compressor built around a voltage-controlled amplifier (VCA), the way the
//! compression sustainer pedals of the 1980s were:
//!
//! - an input buffer, then the **VCA** with a pole at 8.8 kHz on its output;
//! - an active treble cut and boost, the **Tone** stage (flat at the centre);
//! - **Level**, the output volume, and a class-A output buffer;
//! - a **feedback detector**: a full-wave rectifier on the VCA's output (through a 339 Hz high
//!   pass, so low notes compress less than high ones) pulls a 4.7 µF control capacitor down
//!   whenever a half-cycle passes about 0.7 V. **Attack** sets how fast that capacitor is
//!   charged back up, which is the release, and how quickly the compressor lets go;
//!   **Sustain** sets where the capacitor's charge is clamped, which is the idle gain and so
//!   how much it compresses.
//! - **VCA** chooses the original part (`1986`) or the later one (`Later`), which has a little
//!   more gain and headroom.
//!
//! The four knobs are pot positions from 0 to 10, as on the pedal (noon is 5), so published
//! clock-face settings carry over. The pedal is mono: the two channels are two pedals, each
//! with its own detector. A full-scale signal is one volt, and the output can rise above it
//! when Level is high.
//!
//! Derived from a GPL-2.0-or-later program (GPL-2.0-or-later, 2026), ported to Rust and modified
//! for Pro Wave in November 2026; used here under GPL-3.0-or-later. The sample loop follows the
//! original's computation step by step, and the tests compare it with the original's output.
//!
//! Everything is allocation free, adds no delay and is safe for any parameter value.

/// Parameter numbers.
pub mod idx {
    pub const LEVEL: usize = 0;
    pub const TONE: usize = 1;
    pub const ATTACK: usize = 2;
    pub const SUSTAIN: usize = 3;
    pub const VCA: usize = 4;
    pub const COUNT: usize = 5;
}

/// The names of the VCA switch's two positions.
pub const VCA_NAMES: [&str; 2] = ["1986", "Later"];
/// The knobs run from 0 to this, like the pedal's pots.
pub const POT_MAX: f32 = 10.0;

/// The VCA's gain slope against the control capacitor's voltage, in dB per volt.
const G_SLOPE: f64 = 5.714285714285714;
/// The capacitor voltage at the bottom of the Sustain range, where the VCA has its lowest gain.
const C8_MIN: f64 = 4.85982869379015;
/// The share of the new value in each step of the pots' smoothing (about 20 ms).
const SMOOTH_NEW: f64 = 0.0010000000000000009;
const SMOOTH_OLD: f64 = 0.999;

/// Gain reduction at which the meter is full, in dB.
pub const METER_FULL_DB: f32 = 24.0;

/// The filter constants for one sample rate.
#[derive(Clone, Copy, Debug, Default)]
struct Rate {
    sr: f64,
    // The input high pass (7 Hz), the VCA's input high pass (16 Hz), its output low pass
    // (8.8 kHz), the sidechain high pass (339 Hz), the level stage's high pass (56 Hz).
    c1: f64,
    c2: f64,
    c3: f64,
    c5: f64,
    c6: f64,
    c7: f64,
    c9: f64,
    c10: f64,
    c11: f64,
    c12: f64,
    c13: f64,
    c14: f64,
    c15: f64,
    c16: f64,
    c17: f64,
    c18: f64,
    c19: f64,
}

impl Rate {
    fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.clamp(1.0, 192_000.0);
        let c1 = 1.0 / (22.502_250_225_022_504 / sr).tan();
        let c4 = (50.000_000_000_000_01 / sr).tan();
        let c5 = 1.0 / c4;
        let c8 = 1.0 / (27_777.777_777_777_78 / sr).tan();
        let c11 = 1.0 / (1_063.829_787_234_042_7 / sr).tan();
        let c16 = 1.0 / (177.304_964_539_007_1 / sr).tan();
        Rate {
            sr,
            c1,
            c2: 1.0 - c1,
            c3: 1.0 / (c1 + 1.0),
            c5,
            c6: 1.0 - c5,
            c7: 1.0 / (c5 + 1.0),
            c9: 1.0 - c8,
            c10: 1.0 / (c8 + 1.0),
            c11,
            c12: 1.0 - c11,
            c13: 1.0 / (c11 + 1.0),
            c14: 212_765.957_446_808_52 / sr,
            c15: 925.925_925_925_925_9 / sr,
            c16,
            c17: 1.0 - c16,
            c18: 1.0 / (c16 + 1.0),
            c19: 0.833_333_333_333_333_4 / c4,
        }
    }
}

/// What the four pots do to the circuit, worked out once a sample for both channels, and kept
/// while the pot does not move.
#[derive(Clone, Copy, Debug, Default)]
struct Cache {
    sus_key: u64,
    /// The control capacitor's clamp, from Sustain.
    ceil: f64,
    att_key: u64,
    /// The resistance the capacitor charges through, from Attack.
    ratt: f64,
    lvl_key: u64,
    /// The level stage's gain, from Level.
    lvl: f64,
    tone_key: u64,
    /// The tone stage's two coefficients.
    t11: f64,
    k: f64,
}

impl Cache {
    /// Nothing worked out yet: every key is a bit pattern no pot value has (a NaN), so the
    /// first sample computes everything, even for a pot at exactly 0.
    fn empty() -> Self {
        Cache {
            sus_key: u64::MAX,
            att_key: u64::MAX,
            lvl_key: u64::MAX,
            tone_key: u64::MAX,
            ..Cache::default()
        }
    }
}

/// One channel's filters and control capacitor.
#[derive(Clone, Copy, Debug, Default)]
struct Chan {
    vec0: f64,
    rec6: f64,
    vec1: f64,
    rec5: f64,
    vec2: f64,
    rec4: f64,
    rec3: f64,
    /// The control capacitor's voltage.
    c8: f64,
    rec12: f64,
    vec3: f64,
    rec10: f64,
    vec4: f64,
    rec8: f64,
}

/// The state of one Vortex Pulse.
#[derive(Clone, Debug)]
pub(crate) struct VortexState {
    rate: Rate,
    /// The targets of the four pots (already scaled by the smoothing's share), and the
    /// smoothed values the circuit sees.
    target: [f64; 4],
    smooth: [f64; 4],
    /// The VCA switch: the later part.
    later: bool,
    cache: Cache,
    ch: [Chan; 2],
    /// The first `retune` puts the pots where they are set and the pedal idle, instead of
    /// moving them up from zero.
    fresh: bool,
}

/// `x` squared twice.
#[inline]
fn pow4(x: f64) -> f64 {
    (x * x) * (x * x)
}

/// The pot position 0..10 as a 0..1 travel.
#[inline]
fn travel(pot: f64) -> f64 {
    (0.1 * pot).clamp(0.0, 1.0)
}

/// `std::max` of the original: `b` when `a < b`, else `a` (so a NaN `b` is dropped).
#[inline]
fn max(a: f64, b: f64) -> f64 {
    if a < b {
        b
    } else {
        a
    }
}

/// `std::min` of the original: `b` when `b < a`, else `a`.
#[inline]
fn min(a: f64, b: f64) -> f64 {
    if b < a {
        b
    } else {
        a
    }
}

impl VortexState {
    pub(crate) fn new(sr: f32) -> Self {
        VortexState {
            rate: Rate::new(f64::from(sr)),
            target: [0.0; 4],
            smooth: [0.0; 4],
            later: false,
            cache: Cache::empty(),
            ch: [Chan::default(); 2],
            fresh: true,
        }
    }

    /// The capacitor's clamp for a smoothed Sustain.
    fn ceiling(sustain: f64) -> f64 {
        0.000_192_719_486_081_370_46 * (2e4 * travel(sustain) + 2.2e4) + 0.62
    }

    /// Back to the idle state: filters empty, the capacitor charged to its clamp.
    pub(crate) fn reset(&mut self) {
        let ceil = Self::ceiling(self.smooth[0]);
        self.ch = [Chan {
            c8: ceil,
            ..Chan::default()
        }; 2];
        self.cache = Cache::empty();
    }

    /// The larger gain reduction of the two channels, in dB: how far the capacitor is below
    /// its clamp, at the VCA's slope.
    pub(crate) fn reduction_db(&self) -> f32 {
        let ceil = Self::ceiling(self.smooth[0]);
        let drop = ceil - self.ch[0].c8.min(self.ch[1].c8);
        (G_SLOPE * drop).max(0.0) as f32
    }

    /// Moves the pots and the switch: `pr` are the parameters, `sr` the sample rate.
    pub(crate) fn retune(&mut self, pr: &[f32; crate::fx::MAX_FX_PARAMS], sr: f32) {
        let pot = |v: f32, default: f64| {
            if v.is_finite() {
                f64::from(v).clamp(0.0, f64::from(POT_MAX))
            } else {
                default
            }
        };
        let sr = f64::from(sr);
        if sr.is_finite() && sr > 0.0 && (sr - self.rate.sr).abs() > 1e-9 && sr <= 192_000.0 {
            self.rate = Rate::new(sr);
        }
        // Sustain, Attack, Level, Tone: the order of the original's sliders.
        let values = [
            pot(pr[idx::SUSTAIN], 5.0),
            pot(pr[idx::ATTACK], 5.0),
            pot(pr[idx::LEVEL], 5.0),
            pot(pr[idx::TONE], 5.0),
        ];
        for (t, v) in self.target.iter_mut().zip(values) {
            *t = SMOOTH_NEW * v;
        }
        self.later = pr[idx::VCA].is_finite() && f64::from(pr[idx::VCA]) > 0.5;
        if self.fresh {
            self.fresh = false;
            for (s, t) in self.smooth.iter_mut().zip(self.target) {
                *s = t * 1000.0;
            }
            self.reset();
        }
    }

    /// One stereo sample through the two pedals.
    #[inline]
    pub(crate) fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        // The pots, smoothed, and what they set (shared by the two channels).
        for (s, t) in self.smooth.iter_mut().zip(self.target) {
            *s = t + SMOOTH_OLD * *s;
        }
        let [sus, att, lvl, tone] = self.smooth;
        let c = &mut self.cache;
        if sus.to_bits() != c.sus_key {
            c.sus_key = sus.to_bits();
            c.ceil = Self::ceiling(sus);
        }
        if att.to_bits() != c.att_key {
            c.att_key = att.to_bits();
            let open = 1.0 - travel(att);
            c.ratt = 2.5e5 * ((open * open) * open) + 2.2e4;
        }
        if lvl.to_bits() != c.lvl_key {
            c.lvl_key = lvl.to_bits();
            c.lvl = travel(lvl).powf(2.7);
        }
        if tone.to_bits() != c.tone_key {
            c.tone_key = tone.to_bits();
            let t6 = max(0.0005, min(0.9995, 0.1 * tone));
            let t7 = 1.0 - t6;
            let t8 = 1.0 / t6 + 1.0 / t7;
            let t9 = 0.235 * t8;
            let t10 = t9 + 0.5 / t6 + 1.0;
            c.t11 = 1.0 / (self.rate.c15 * (t8 / t10)).tan();
            c.k = (t9 + 0.5 / t7 + 1.0) / t10 + -1.0;
        }
        let trim = if self.later { 2.0 } else { 0.0 };
        let rate = self.rate;
        let cache = self.cache;
        let later = self.later;
        let [a, b] = &mut self.ch;
        (
            channel(&rate, &cache, later, trim, a, f64::from(l)) as f32,
            channel(&rate, &cache, later, trim, b, f64::from(r)) as f32,
        )
    }
}

/// One channel through the circuit.
#[inline]
fn channel(rate: &Rate, cache: &Cache, later: bool, trim: f64, s: &mut Chan, x: f64) -> f64 {
    let r = rate;
    // The input buffer: a high pass at 7 Hz, then the op-amp's limit.
    let rec6 = -(r.c3 * (r.c2 * s.rec6 - r.c1 * (x - s.vec0)));
    s.vec0 = x;
    s.rec6 = rec6;
    let t1 = rec6
        / (pow4(0.277_777_777_777_777_8 * rec6.abs()) + 1.0)
            .sqrt()
            .sqrt();
    // The VCA's input high pass, then the VCA: its gain follows the capacitor's last voltage
    // (the control path is not instantaneous).
    let rec5 = -(r.c7 * (r.c6 * s.rec5 - r.c5 * (t1 - s.vec1)));
    s.vec1 = t1;
    s.rec5 = rec5;
    // 10^(dB/20), as one exponential (the original's `pow(10, x)`, a little faster).
    let gain = (0.05 * std::f64::consts::LN_10 * (trim + G_SLOPE * (s.c8 + -C8_MIN) + 18.0)).exp();
    let t2 = rec5 * gain;
    let t3 = t2.abs();
    let t4 = if later {
        t2 / (pow4(0.25 * t3) + 1.0).sqrt().sqrt()
    } else {
        t2 / (pow4(0.277_777_777_777_777_8 * t3) + 1.0).sqrt().sqrt()
    };
    // The VCA's output: the I/V converter's pole at 8.8 kHz.
    let rec4 = -(r.c10 * (r.c9 * s.rec4 - (t4 + s.vec2)));
    let rec4_before = s.rec4;
    s.vec2 = t4;
    s.rec4 = rec4;
    // The sidechain: a high pass at 339 Hz, then the rectifier pulling the capacitor down
    // while it is charged back through the Attack pot, and clamped at the Sustain voltage.
    let rec3 = -(r.c13 * (r.c12 * s.rec3 - r.c11 * (rec4 - rec4_before)));
    s.rec3 = rec3;
    let side = 0.955 * rec3;
    let pull = min(0.005, 0.004_255_319_148_936_17 * max(0.0, side + -0.7))
        + min(0.005, 0.004_255_319_148_936_17 * max(0.0, -0.7 - side));
    s.c8 = min(
        cache.ceil,
        max(0.0, s.c8 + r.c14 * ((9.0 - s.c8) / cache.ratt - pull)),
    );
    // The tone stage: a shelf, flat at the centre of the pot.
    let rec12 = -((s.rec12 * (1.0 - cache.t11) - (rec4 + rec4_before)) / (cache.t11 + 1.0));
    s.rec12 = rec12;
    let t12 = rec4 + (rec4 - rec12) * cache.k;
    // The level stage's high pass at 56 Hz and the Level pot.
    let rec10 = -(r.c18 * (r.c17 * s.rec10 - r.c16 * (t12 - s.vec3)));
    s.vec3 = t12;
    s.rec10 = rec10;
    let t13 = rec10 * cache.lvl;
    // The output stage: a high pass at 16 Hz, and the buffer's limit.
    let rec8 = r.c7 * (r.c19 * (t13 - s.vec4) - r.c6 * s.rec8);
    s.vec4 = t13;
    s.rec8 = rec8;
    rec8 / (pow4(0.256_410_256_410_256_44 * rec8.abs()) + 1.0)
        .sqrt()
        .sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::{Fx, FxKind, MAX_FX_PARAMS};

    const SR: f32 = 48_000.0;

    fn params(set: &[(usize, f32)]) -> [f32; MAX_FX_PARAMS] {
        let mut p = FxKind::VortexPulse.defaults();
        for &(i, v) in set {
            p[i] = v;
        }
        p
    }

    fn fx(set: &[(usize, f32)]) -> Fx {
        Fx::new(FxKind::VortexPulse, params(set), false, SR)
    }

    /// The steady output peak for a sine of `hz` and `amp` after `secs`.
    fn steady_peak(f: &mut Fx, hz: f32, amp: f32, secs: f32) -> f32 {
        let n = (secs * SR) as usize;
        let mut peak = 0.0f32;
        for i in 0..n {
            let x = amp * (std::f32::consts::TAU * hz * i as f32 / SR).sin();
            let (y, _) = f.process(x, x);
            if i > n * 3 / 4 {
                peak = peak.max(y.abs());
            }
        }
        peak
    }

    fn db(x: f32) -> f32 {
        20.0 * x.max(1e-9).log10()
    }

    #[test]
    fn the_switch_and_pots_have_the_pedals_ranges() {
        let p = FxKind::VortexPulse.params();
        assert_eq!(p.len(), idx::COUNT);
        for i in [idx::LEVEL, idx::TONE, idx::ATTACK, idx::SUSTAIN] {
            assert_eq!((p[i].min, p[i].max, p[i].default), (0.0, 10.0, 5.0));
        }
        assert_eq!((p[idx::VCA].min, p[idx::VCA].max), (0.0, 1.0));
        assert_eq!(VCA_NAMES, ["1986", "Later"]);
    }

    #[test]
    fn it_holds_the_output_near_a_fixed_level_whatever_goes_in() {
        // A feedback compressor: 20 dB more in is only a few dB more out.
        let mut quiet = fx(&[(idx::LEVEL, 10.0)]);
        let mut loud = fx(&[(idx::LEVEL, 10.0)]);
        let a = db(steady_peak(&mut quiet, 440.0, 0.05, 1.5));
        let b = db(steady_peak(&mut loud, 440.0, 0.5, 1.5));
        assert!((b - a) < 6.0, "20 dB in gave {} dB out", b - a);
        assert!(b > a, "{a} {b}");
    }

    #[test]
    fn sustain_raises_the_gain_and_the_compression() {
        let out = |sustain: f32| {
            let mut f = fx(&[(idx::SUSTAIN, sustain), (idx::LEVEL, 10.0)]);
            db(steady_peak(&mut f, 440.0, 0.02, 1.5))
        };
        let (low, mid, high) = (out(0.0), out(5.0), out(10.0));
        assert!(low < mid && mid < high, "{low} {mid} {high}");
        // About 22 dB between the ends, as the circuit's range.
        assert!((high - low) > 12.0, "{}", high - low);
    }

    #[test]
    fn the_later_vca_has_more_gain() {
        let out = |vca: f32| {
            let mut f = fx(&[(idx::VCA, vca), (idx::LEVEL, 10.0), (idx::SUSTAIN, 2.0)]);
            db(steady_peak(&mut f, 440.0, 0.01, 1.5))
        };
        let gap = out(1.0) - out(0.0);
        assert!((gap - 2.0).abs() < 0.6, "{gap} dB");
    }

    #[test]
    fn tone_is_flat_at_the_centre_and_tilts_the_treble() {
        let out = |tone: f32, hz: f32| {
            let mut f = fx(&[(idx::TONE, tone), (idx::LEVEL, 10.0), (idx::SUSTAIN, 0.0)]);
            db(steady_peak(&mut f, hz, 0.01, 1.2))
        };
        let tilt = |tone: f32| out(tone, 6000.0) - out(tone, 300.0);
        assert!(tilt(0.0) < tilt(5.0) - 3.0, "{} {}", tilt(0.0), tilt(5.0));
        assert!(tilt(10.0) > tilt(5.0) + 3.0, "{} {}", tilt(10.0), tilt(5.0));
    }

    #[test]
    fn attack_trades_attack_against_release() {
        // A burst, then silence: with Attack at 0 the capacitor charges slowly, so the gain
        // comes back slowly; at 10 it is back quickly.
        let recovery = |attack: f32| {
            let mut f = fx(&[(idx::ATTACK, attack), (idx::SUSTAIN, 8.0)]);
            for i in 0..(0.4 * SR) as usize {
                let x = 0.6 * (std::f32::consts::TAU * 440.0 * i as f32 / SR).sin();
                f.process(x, x);
            }
            let held = f.reduction_db();
            for _ in 0..(0.3 * SR) as usize {
                f.process(0.0, 0.0);
            }
            (held, f.reduction_db())
        };
        let (held_slow, left_slow) = recovery(0.0);
        let (held_fast, left_fast) = recovery(10.0);
        assert!(
            held_slow > 3.0 && held_fast > 3.0,
            "{held_slow} {held_fast}"
        );
        assert!(left_slow / held_slow > left_fast / held_fast + 0.2);
    }

    #[test]
    fn bass_is_compressed_less_than_treble() {
        // The sidechain's 339 Hz high pass: the same level at 80 Hz holds the gain up more.
        let reduction = |hz: f32| {
            let mut f = fx(&[(idx::SUSTAIN, 8.0)]);
            for i in 0..(1.0 * SR) as usize {
                let x = 0.3 * (std::f32::consts::TAU * hz * i as f32 / SR).sin();
                f.process(x, x);
            }
            f.reduction_db()
        };
        assert!(reduction(80.0) < reduction(2000.0) - 3.0);
    }

    #[test]
    fn the_two_channels_are_two_pedals() {
        let mut f = fx(&[(idx::SUSTAIN, 8.0), (idx::LEVEL, 10.0)]);
        let (mut left, mut right) = (0.0f32, 0.0f32);
        for i in 0..(1.0 * SR) as usize {
            let t = std::f32::consts::TAU * 440.0 * i as f32 / SR;
            let (l, r) = f.process(0.5 * t.sin(), 0.01 * t.sin());
            if i > (0.75 * SR) as usize {
                left = left.max(l.abs());
                right = right.max(r.abs());
            }
        }
        // Each is compressed on its own: the quiet one is brought up, not left 34 dB down.
        assert!(db(left) - db(right) < 20.0, "{} {}", db(left), db(right));
    }

    #[test]
    fn idle_start_and_reset_do_not_swell_or_click() {
        let mut f = fx(&[]);
        // Silence in is silence out, and the gain reduction is nil.
        for _ in 0..4800 {
            assert_eq!(f.process(0.0, 0.0), (0.0, 0.0));
        }
        assert!(f.reduction_db() < 1e-6);
        let mut v = VortexState::new(SR);
        v.retune(&params(&[]), SR);
        for _ in 0..2000 {
            v.process(0.4, -0.4);
        }
        assert!(v.reduction_db() > 0.5);
        v.reset();
        assert!(v.reduction_db() < 1e-6);
    }

    #[test]
    fn moving_a_pot_glides_and_never_jumps() {
        let mut f = fx(&[(idx::SUSTAIN, 2.0), (idx::LEVEL, 10.0)]);
        let tone = |i: usize| 0.2 * (std::f32::consts::TAU * 300.0 * i as f32 / SR).sin();
        for i in 0..24_000 {
            f.process(tone(i), tone(i));
        }
        f.set_param(idx::LEVEL, 0.0);
        // The level falls over about 20 ms, without a step.
        let mut last = f.process(tone(24_000), tone(24_000)).0.abs();
        let mut biggest = 0.0f32;
        for i in 24_001..26_000 {
            let y = f.process(tone(i), tone(i)).0.abs();
            biggest = biggest.max((y - last).abs());
            last = y;
        }
        assert!(biggest < 0.2, "{biggest}");
    }

    #[test]
    fn every_setting_and_signal_stays_finite_and_bounded() {
        for &(level, tone, attack, sustain, vca) in &[
            (10.0, 10.0, 0.0, 10.0, 1.0),
            (0.0, 0.0, 10.0, 0.0, 0.0),
            (10.0, 0.0, 10.0, 10.0, 0.0),
            (f32::NAN, f32::INFINITY, -4.0, 99.0, f32::NAN),
        ] {
            let mut f = fx(&[
                (idx::LEVEL, level),
                (idx::TONE, tone),
                (idx::ATTACK, attack),
                (idx::SUSTAIN, sustain),
                (idx::VCA, vca),
            ]);
            for i in 0..20_000 {
                let x = match i % 5000 {
                    0..=1000 => 4.0 * (i as f32 * 0.05).sin(),
                    1001..=2000 => 1e-6,
                    2001..=2002 => 1e30,
                    _ => 0.5 * (i as f32 * 0.3).sin(),
                };
                let (l, r) = f.process(x, -x);
                assert!(l.is_finite() && r.is_finite() && l.abs() < 10.0 && r.abs() < 10.0);
            }
        }
    }

    #[test]
    fn it_follows_the_sample_rate() {
        // The same pedal at 44.1 and 96 kHz compresses to about the same level.
        let level = |sr: f32| {
            let mut f = Fx::new(
                FxKind::VortexPulse,
                params(&[(idx::LEVEL, 10.0)]),
                false,
                sr,
            );
            let mut peak = 0.0f32;
            let n = (1.5 * sr) as usize;
            for i in 0..n {
                let x = 0.3 * (std::f32::consts::TAU * 440.0 * i as f32 / sr).sin();
                let y = f.process(x, x).0;
                if i > n * 3 / 4 {
                    peak = peak.max(y.abs());
                }
            }
            db(peak)
        };
        let (a, b) = (level(44_100.0), level(96_000.0));
        assert!((a - b).abs() < 1.5, "{a} {b}");
    }
}

//! Whitecap: a transient shaper, as an Audio FX slot effect.
//!
//! Logic Pro equivalent: the idea of Enveloper (the Dynamics group). It makes the front of each
//! sound (the crest of the wave, the whitecap) sharper or softer, and the tail that follows
//! longer or shorter, without a threshold to set: it works the same on a quiet sound as on a
//! loud one. The code is written from scratch.
//!
//! - **Attack:** -100 % softens the front of every sound, +100 % makes it snap.
//! - **Sustain:** -100 % cuts the tail short (a drier, tighter sound), +100 % lets it ring.
//! - **Speed:** how long a "front" is. 50 % suits drums; lower is for slower sounds, higher for
//!   very short clicks.
//! - **Mix / Output:** blend with the untouched sound, and the level after it.
//!
//! How it works: two followers watch the loudest of the two sides, a fast one and a slow one. While
//! a sound is starting, the fast one is above the slow one (that gap, in decibels, is the
//! front); while it dies away, the fast one falls below the slow one (that gap is the tail). The
//! gap is scaled by Attack or Sustain and applied as gain, smoothed so it never clicks and held
//! to 12 dB either way. Because only the *gap* matters, a quiet hit and a loud one are shaped
//! alike, and a steady sound (no gap) is left alone. Both sides get the same gain, so the stereo
//! image does not move. It adds no delay. With Attack and Sustain at zero the sound passes
//! through unchanged.
//!
//! Everything is allocation free and safe for any parameter value.

/// Parameter numbers.
pub mod idx {
    pub const ATTACK: usize = 0;
    pub const SUSTAIN: usize = 1;
    pub const SPEED: usize = 2;
    pub const MIX: usize = 3;
    pub const OUTPUT: usize = 4;
    pub const COUNT: usize = 5;
}

/// The most gain, in dB, that the front or the tail may get or lose.
const LIMIT_DB: f32 = 12.0;
/// The follower times at the middle Speed (50 %), in seconds.
const FAST_ATTACK: f32 = 0.001;
const FAST_RELEASE: f32 = 0.012;
const SLOW_ATTACK: f32 = 0.020;
const SLOW_RELEASE: f32 = 0.180;
/// How quickly the gain follows what the followers say, in seconds.
const GAIN_SMOOTH: f32 = 0.0003;
/// Under this level the sound is silence to the followers.
const FLOOR: f32 = 1e-6;

/// The one-pole coefficient for a time constant of `secs`.
fn pole(secs: f32, sr: f32) -> f32 {
    1.0 - (-1.0 / (secs.max(1e-5) * sr.max(1.0))).exp()
}

/// The state of one Whitecap.
#[derive(Clone, Debug)]
pub(crate) struct WhitecapState {
    fast: f32,
    slow: f32,
    /// The gain now, as a factor.
    gain: f32,
    /// Follower and gain coefficients, from the sample rate and Speed.
    fast_up: f32,
    fast_down: f32,
    slow_up: f32,
    slow_down: f32,
    smooth: f32,
    /// Attack and Sustain as fractions (-1 to 1), the blend and the output factor.
    attack: f32,
    sustain: f32,
    mix: f32,
    output: f32,
}

impl WhitecapState {
    pub(crate) fn new() -> Self {
        Self {
            fast: 0.0,
            slow: 0.0,
            gain: 1.0,
            fast_up: 0.0,
            fast_down: 0.0,
            slow_up: 0.0,
            slow_down: 0.0,
            smooth: 1.0,
            attack: 0.0,
            sustain: 0.0,
            mix: 1.0,
            output: 1.0,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.fast = 0.0;
        self.slow = 0.0;
        self.gain = 1.0;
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
        self.attack = num(pr[idx::ATTACK], -100.0, 100.0, 0.0) * 0.01;
        self.sustain = num(pr[idx::SUSTAIN], -100.0, 100.0, 0.0) * 0.01;
        // 50 % is the times above; each 50 % either way halves or doubles them.
        let speed = num(pr[idx::SPEED], 0.0, 100.0, 50.0);
        let scale = 2f32.powf((50.0 - speed) / 50.0);
        self.fast_up = pole(FAST_ATTACK * scale, sr);
        self.fast_down = pole(FAST_RELEASE * scale, sr);
        self.slow_up = pole(SLOW_ATTACK * scale, sr);
        self.slow_down = pole(SLOW_RELEASE * scale, sr);
        self.smooth = pole(GAIN_SMOOTH, sr);
        self.mix = num(pr[idx::MIX], 0.0, 100.0, 100.0) * 0.01;
        self.output = 10f32.powf(num(pr[idx::OUTPUT], -24.0, 12.0, 0.0) / 20.0);
    }

    /// One stereo sample through the whole effect.
    #[inline]
    pub(crate) fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let level = l.abs().max(r.abs());
        let level = if level.is_finite() { level } else { 0.0 };
        // The sound is still climbing (the front of a hit): its tail is not shaped yet.
        let rising = level > self.fast;
        let (up, down) = (self.fast_up, self.fast_down);
        self.fast += (level - self.fast) * if level > self.fast { up } else { down };
        let (up, down) = (self.slow_up, self.slow_down);
        self.slow += (level - self.slow) * if level > self.slow { up } else { down };
        // The gap between the followers, in dB: positive at the front of a sound, negative in
        // its tail, nothing in a steady sound or in silence.
        let gap = if self.slow < FLOOR && self.fast < FLOOR {
            0.0
        } else {
            20.0 * ((self.fast + FLOOR) / (self.slow + FLOOR)).log10()
        };
        let wanted = if gap > 0.0 {
            self.attack * gap
        } else if rising {
            0.0
        } else {
            // A tail: positive Sustain lifts it (gap is negative, so the sign flips).
            -self.sustain * gap
        }
        .clamp(-LIMIT_DB, LIMIT_DB);
        let target = 10f32.powf(wanted / 20.0);
        self.gain += (target - self.gain) * self.smooth;
        let (wl, wr) = (l * self.gain, r * self.gain);
        let blend = |dry: f32, wet: f32| (dry + (wet - dry) * self.mix) * self.output;
        (blend(l, wl), blend(r, wr))
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::fx::{Fx, FxKind};

    const SR: f32 = 48_000.0;

    fn fx(set: &[(usize, f32)]) -> Fx {
        let mut p = FxKind::Transient.defaults();
        for (i, v) in set {
            p[*i] = *v;
        }
        Fx::new(FxKind::Transient, p, false, SR)
    }

    /// Hits every half second: a burst of noise that dies away (time constant 60 ms), three
    /// seconds in all. `scale` makes it quieter or louder.
    fn hits(scale: f32) -> Vec<f32> {
        let mut state = 12_345u32;
        let n = (3.0 * SR) as usize;
        (0..n)
            .map(|i| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let noise = (state >> 8) as f32 / 8_388_608.0 - 1.0;
                let since = (i as f32 / SR) % 0.5;
                scale * noise * (-since / 0.06).exp()
            })
            .collect()
    }

    fn run(e: &mut Fx, x: &[f32]) -> Vec<f32> {
        x.iter().map(|&v| e.process(v, v).0).collect()
    }

    /// The RMS of `x` from `from` to `to` seconds after each hit, over the last two seconds.
    fn rms_after_hits(x: &[f32], from: f32, to: f32) -> f32 {
        let (mut sum, mut count) = (0.0f64, 0usize);
        for hit in 2..6 {
            let start = ((hit as f32 * 0.5 + from) * SR) as usize;
            let end = ((hit as f32 * 0.5 + to) * SR) as usize;
            for v in &x[start..end.min(x.len())] {
                sum += f64::from(*v) * f64::from(*v);
                count += 1;
            }
        }
        ((sum / count as f64) as f32).sqrt()
    }

    fn db(x: f32) -> f32 {
        20.0 * x.max(1e-9).log10()
    }

    #[test]
    fn with_attack_and_sustain_at_zero_the_sound_passes_through_unchanged() {
        let mut e = fx(&[]);
        let x = hits(0.5);
        let out = run(&mut e, &x);
        assert_eq!(out, x);
    }

    #[test]
    fn attack_sharpens_or_softens_the_front_and_leaves_the_tail() {
        let x = hits(0.5);
        let front = |y: &[f32]| rms_after_hits(y, 0.0, 0.01);
        let tail = |y: &[f32]| rms_after_hits(y, 0.20, 0.40);
        let mut plain = fx(&[]);
        let base = run(&mut plain, &x);
        let mut sharp = fx(&[(idx::ATTACK, 100.0)]);
        let sharper = run(&mut sharp, &x);
        let mut soft = fx(&[(idx::ATTACK, -100.0)]);
        let softer = run(&mut soft, &x);
        assert!(
            db(front(&sharper) / front(&base)) > 2.0,
            "front {}",
            db(front(&sharper) / front(&base))
        );
        assert!(
            db(front(&softer) / front(&base)) < -2.0,
            "front {}",
            db(front(&softer) / front(&base))
        );
        assert!(
            db(tail(&sharper) / tail(&base)).abs() < 1.0,
            "tail {}",
            db(tail(&sharper) / tail(&base))
        );
        assert!(
            db(tail(&softer) / tail(&base)).abs() < 1.0,
            "tail {}",
            db(tail(&softer) / tail(&base))
        );
    }

    #[test]
    fn sustain_lengthens_or_shortens_the_tail_and_leaves_the_front() {
        let x = hits(0.5);
        let front = |y: &[f32]| rms_after_hits(y, 0.0, 0.01);
        let tail = |y: &[f32]| rms_after_hits(y, 0.20, 0.40);
        let mut plain = fx(&[]);
        let base = run(&mut plain, &x);
        let mut long = fx(&[(idx::SUSTAIN, 100.0)]);
        let longer = run(&mut long, &x);
        let mut short = fx(&[(idx::SUSTAIN, -100.0)]);
        let shorter = run(&mut short, &x);
        assert!(
            db(tail(&longer) / tail(&base)) > 2.0,
            "tail {}",
            db(tail(&longer) / tail(&base))
        );
        assert!(
            db(tail(&shorter) / tail(&base)) < -2.0,
            "tail {}",
            db(tail(&shorter) / tail(&base))
        );
        assert!(
            db(front(&longer) / front(&base)).abs() < 1.5,
            "front {}",
            db(front(&longer) / front(&base))
        );
        assert!(
            db(front(&shorter) / front(&base)).abs() < 1.5,
            "front {}",
            db(front(&shorter) / front(&base))
        );
    }

    #[test]
    fn a_quiet_hit_and_a_loud_one_are_shaped_alike() {
        let gain = |scale: f32| {
            let x = hits(scale);
            let mut e = fx(&[(idx::ATTACK, 100.0)]);
            let y = run(&mut e, &x);
            db(rms_after_hits(&y, 0.0, 0.01) / rms_after_hits(&x, 0.0, 0.01))
        };
        let (loud, quiet) = (gain(0.8), gain(0.02));
        assert!(
            (loud - quiet).abs() < 0.5,
            "loud {loud} dB, quiet {quiet} dB"
        );
    }

    #[test]
    fn a_steady_sound_is_left_alone_and_the_gain_is_held_to_twelve_decibels() {
        let tone: Vec<f32> = (0..96_000)
            .map(|i| 0.3 * (std::f32::consts::TAU * 440.0 * i as f32 / SR).sin())
            .collect();
        let mut e = fx(&[(idx::ATTACK, 100.0), (idx::SUSTAIN, 100.0)]);
        let out = run(&mut e, &tone);
        let steady = db(rms_tail(&out) / rms_tail(&tone));
        assert!(steady.abs() < 0.5, "steady tone changed by {steady} dB");
        // A click out of silence at full settings stays within the limit (plus the smoothing).
        let mut click = vec![0.0f32; 48_000];
        click[24_000] = 0.5;
        let mut e = fx(&[(idx::ATTACK, 100.0), (idx::SUSTAIN, 100.0)]);
        let out = run(&mut e, &click);
        let top = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(top <= 0.5 * 10f32.powf(LIMIT_DB / 20.0) + 1e-4, "{top}");
        assert!(out.iter().all(|v| v.is_finite()));
    }

    fn rms_tail(x: &[f32]) -> f32 {
        let tail = &x[x.len() / 2..];
        (tail.iter().map(|v| v * v).sum::<f32>() / tail.len() as f32).sqrt()
    }

    #[test]
    fn mix_output_silence_and_bad_input_behave() {
        let x = hits(0.5);
        let mut dry = fx(&[
            (idx::ATTACK, 100.0),
            (idx::SUSTAIN, -100.0),
            (idx::MIX, 0.0),
        ]);
        assert_eq!(run(&mut dry, &x), x);
        let mut loud = fx(&[(idx::OUTPUT, 6.0)]);
        let out = run(&mut loud, &x);
        assert!((db(rms_tail(&out) / rms_tail(&x)) - 6.0).abs() < 0.1);
        let mut e = fx(&[(idx::ATTACK, 100.0)]);
        for _ in 0..2_000 {
            assert_eq!(e.process(0.0, 0.0), (0.0, 0.0));
        }
        let (l, r) = e.process(f32::NAN, f32::INFINITY);
        let _ = (l, r);
        e.reset();
        assert_eq!(e.process(0.0, 0.0), (0.0, 0.0));
    }
}

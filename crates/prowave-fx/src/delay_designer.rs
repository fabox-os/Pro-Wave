//! Delay Designer: up to 26 taps of one delay line, each with its own time, level, pan, pitch
//! and filter (Logic: Delay Designer). The taps are the effect's *bank*: [`TAP_FIELDS`] numbers
//! each, in the order of [`Tap`].
// The channel (or line) number indexes several arrays at once.
#![allow(clippy::needless_range_loop)]

use crate::dsp::{db_to_gain, ratio_of, Biquad, Line, PitchShifter, Shape, Smooth};
use crate::{p, ParamInfo, Processor};

pub mod idx {
    pub const DRY: usize = 0;
    pub const WET: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const FEEDBACK_TAP: usize = 3;
    pub const SPREAD: usize = 4;
    pub const TRANSPOSE: usize = 5;
    pub const SYNC: usize = 6;
    pub const REF_TEMPO: usize = 7;
    pub const GRID: usize = 8;
}

pub const PARAMS: [ParamInfo; 9] = [
    p("Dry", 0.0, 100.0, 100.0, "%"),
    p("Wet", 0.0, 100.0, 50.0, "%"),
    p("Feedback", 0.0, 100.0, 20.0, "%"),
    p("Feedback Tap", 1.0, 26.0, 1.0, ""),
    p("Spread", 0.0, 100.0, 100.0, "%"),
    p("Transpose", -24.0, 24.0, 0.0, "st"),
    p("Sync", 0.0, 1.0, 0.0, ""),
    p("Ref Tempo", 20.0, 400.0, 120.0, "BPM"),
    p("Grid", 0.0, 12.0, 2.0, ""),
];

pub const MAX_TAPS: usize = 26;
pub const TAP_FIELDS: usize = 8;
pub const MAX_BANK: usize = MAX_TAPS * TAP_FIELDS;
/// The latest a tap can be, in ms.
pub const MAX_TIME_MS: f32 = 10_000.0;

/// One tap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tap {
    pub time_ms: f32,
    pub level_db: f32,
    /// -1 (left) to 1 (right).
    pub pan: f32,
    /// Semitones.
    pub pitch: f32,
    pub high_pass: f32,
    pub low_pass: f32,
    /// 0..1.
    pub resonance: f32,
    pub mute: bool,
}

impl Default for Tap {
    fn default() -> Self {
        Tap {
            time_ms: 250.0,
            level_db: -6.0,
            pan: 0.0,
            pitch: 0.0,
            high_pass: 20.0,
            low_pass: 20_000.0,
            resonance: 0.0,
            mute: false,
        }
    }
}

impl Tap {
    /// The tap in `fields` ([`TAP_FIELDS`] numbers), every number put into its range.
    pub fn read(fields: &[f32]) -> Tap {
        let d = Tap::default();
        let get = |i: usize, fallback: f32, lo: f32, hi: f32| {
            fields
                .get(i)
                .copied()
                .filter(|x| x.is_finite())
                .map_or(fallback, |x| x.clamp(lo, hi))
        };
        Tap {
            time_ms: get(0, d.time_ms, 1.0, MAX_TIME_MS),
            level_db: get(1, d.level_db, -60.0, 6.0),
            pan: get(2, d.pan, -1.0, 1.0),
            pitch: get(3, d.pitch, -24.0, 24.0),
            high_pass: get(4, d.high_pass, 20.0, 20_000.0),
            low_pass: get(5, d.low_pass, 20.0, 20_000.0),
            resonance: get(6, d.resonance, 0.0, 1.0),
            mute: get(7, 0.0, 0.0, 1.0) >= 0.5,
        }
    }

    pub fn fields(&self) -> [f32; TAP_FIELDS] {
        [
            self.time_ms,
            self.level_db,
            self.pan,
            self.pitch,
            self.high_pass,
            self.low_pass,
            self.resonance,
            f32::from(u8::from(self.mute)),
        ]
    }
}

/// The taps of a bank.
pub fn taps(bank: &[f32]) -> impl Iterator<Item = Tap> + '_ {
    bank.as_chunks::<TAP_FIELDS>()
        .0
        .iter()
        .take(MAX_TAPS)
        .map(|c| Tap::read(c))
}

/// A bank of `taps` (at most [`MAX_TAPS`]).
pub fn bank_of(taps: &[Tap]) -> Vec<f32> {
    taps.iter()
        .take(MAX_TAPS)
        .flat_map(|t| t.fields())
        .collect()
}

/// The taps of a new Delay Designer.
pub fn default_bank() -> Vec<f32> {
    let tap = |time_ms: f32, level_db: f32, pan: f32| Tap {
        time_ms,
        level_db,
        pan,
        ..Tap::default()
    };
    bank_of(&[
        tap(250.0, -6.0, -0.6),
        tap(500.0, -10.0, 0.6),
        tap(750.0, -14.0, 0.0),
    ])
}

#[derive(Debug, Clone, Default)]
struct Voice {
    tap: Tap,
    high: [Biquad; 2],
    low: [Biquad; 2],
    shift: [PitchShifter; 2],
    delay: f32,
    gain: [f32; 2],
    ratio: f32,
    filtered: [bool; 2],
}

#[derive(Debug, Clone)]
pub struct DelayDesigner {
    sr: f32,
    bpm: f32,
    v: [f32; 9],
    lines: [Line; 2],
    voices: Vec<Voice>,
    count: usize,
    feedback_delay: Smooth,
    feedback: Smooth,
    dry: Smooth,
    wet: Smooth,
}

/// The crossfade window of the pitch shifter, in seconds.
const WINDOW: f32 = 0.06;

impl DelayDesigner {
    pub fn new(sr: f32) -> Self {
        let line = || Line::new((MAX_TIME_MS * 0.001 * sr) as usize + (WINDOW * sr) as usize + 8);
        let smooth = |ms: f32| {
            let mut s = Smooth::default();
            s.time(ms, sr);
            s
        };
        let mut d = Self {
            sr,
            bpm: 120.0,
            v: std::array::from_fn(|i| PARAMS[i].default),
            lines: [line(), line()],
            voices: vec![Voice::default(); MAX_TAPS],
            count: 0,
            feedback_delay: smooth(80.0),
            feedback: smooth(20.0),
            dry: smooth(10.0),
            wet: smooth(10.0),
        };
        d.set_bank(&default_bank());
        let v = d.v;
        d.set(&v);
        d
    }

    /// How tap times stretch: with Sync on they were set at Ref Tempo and follow the song.
    fn stretch(&self) -> f32 {
        if self.v[idx::SYNC] >= 0.5 {
            self.v[idx::REF_TEMPO] / self.bpm.clamp(20.0, 999.0)
        } else {
            1.0
        }
    }

    fn retune(&mut self) {
        let sr = self.sr;
        let stretch = self.stretch();
        let spread = self.v[idx::SPREAD] / 100.0;
        let transpose = self.v[idx::TRANSPOSE];
        for voice in self.voices.iter_mut().take(self.count) {
            let t = voice.tap;
            voice.delay = (t.time_ms * stretch).min(MAX_TIME_MS) * 0.001 * sr;
            let pan = t.pan * spread;
            let level = if t.mute { 0.0 } else { db_to_gain(t.level_db) };
            voice.gain = [level * (1.0 - pan).min(1.0), level * (1.0 + pan).min(1.0)];
            voice.ratio = ratio_of((t.pitch + transpose).clamp(-36.0, 36.0));
            let q = 0.707 + 9.0 * t.resonance;
            voice.filtered = [t.high_pass > 20.5, t.low_pass < 19_900.0];
            for ch in 0..2 {
                voice.high[ch] =
                    voice.high[ch].retuned(Biquad::make(Shape::High, t.high_pass, q, 0.0, sr));
                voice.low[ch] =
                    voice.low[ch].retuned(Biquad::make(Shape::Low, t.low_pass, q, 0.0, sr));
            }
        }
        let fb = (self.v[idx::FEEDBACK_TAP].round() as usize)
            .clamp(1, MAX_TAPS)
            .min(self.count.max(1));
        if self.count > 0 {
            self.feedback_delay.aim(self.voices[fb - 1].delay.max(1.0));
            self.feedback.aim(self.v[idx::FEEDBACK] / 100.0 * 0.98);
        } else {
            self.feedback.aim(0.0);
        }
        self.dry.aim(self.v[idx::DRY] / 100.0);
        self.wet.aim(self.v[idx::WET] / 100.0);
    }
}

impl Processor for DelayDesigner {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.v.iter_mut().zip(v) {
            *slot = *x;
        }
        self.retune();
    }

    fn set_bank(&mut self, bank: &[f32]) {
        let mut count = 0;
        for (voice, tap) in self.voices.iter_mut().zip(taps(bank)) {
            voice.tap = tap;
            count += 1;
        }
        self.count = count;
        self.retune();
    }

    fn set_tempo(&mut self, bpm: f32) {
        if (bpm - self.bpm).abs() > 1e-3 {
            self.bpm = bpm;
            self.retune();
        }
    }

    fn process(&mut self, l: f32, r: f32, _key: Option<(f32, f32)>) -> (f32, f32) {
        let window = WINDOW * self.sr;
        let feedback_delay = self.feedback_delay.next().max(1.0);
        let feedback = self.feedback.next();
        let input = [l, r];
        for ch in 0..2 {
            // Read before this sample goes in: one less keeps the period exact.
            let back = self.lines[ch].read(feedback_delay - 1.0);
            self.lines[ch].push(input[ch] + back * feedback);
        }
        let mut wet = [0.0f32; 2];
        for voice in self.voices.iter_mut().take(self.count) {
            for ch in 0..2 {
                // The line was just written: a tap of t samples reads t samples back.
                let mut x = voice.shift[ch].read(&self.lines[ch], voice.delay, voice.ratio, window);
                if voice.filtered[0] {
                    x = voice.high[ch].tick(x);
                }
                if voice.filtered[1] {
                    x = voice.low[ch].tick(x);
                }
                wet[ch] += x * voice.gain[ch];
            }
        }
        let (dry, level) = (self.dry.next(), self.wet.next());
        (l * dry + wet[0] * level, r * dry + wet[1] * level)
    }

    fn reset(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        for v in self.voices.iter_mut() {
            v.high = v.high.map(Biquad::cleared);
            v.low = v.low.map(Biquad::cleared);
            v.shift.iter_mut().for_each(PitchShifter::reset);
        }
        for s in [
            &mut self.feedback_delay,
            &mut self.feedback,
            &mut self.dry,
            &mut self.wet,
        ] {
            s.reset();
        }
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{sine, tone, with};

    fn fx(set: &[(usize, f32)], taps: &[Tap]) -> DelayDesigner {
        let mut s = vec![(idx::DRY, 0.0), (idx::WET, 100.0), (idx::FEEDBACK, 0.0)];
        s.extend_from_slice(set);
        let mut d = with(DelayDesigner::new(48_000.0), &PARAMS, &s);
        d.set_bank(&bank_of(taps));
        d.reset();
        d
    }

    fn impulse(d: &mut DelayDesigner, n: usize) -> Vec<(f32, f32)> {
        (0..n)
            .map(|i| {
                let x = if i == 0 { 1.0 } else { 0.0 };
                d.process(x, x, None)
            })
            .collect()
    }

    fn tap(time_ms: f32, level_db: f32, pan: f32) -> Tap {
        Tap {
            time_ms,
            level_db,
            pan,
            ..Tap::default()
        }
    }

    #[test]
    fn each_tap_sounds_at_its_time_level_and_side() {
        let mut d = fx(&[], &[tap(100.0, 0.0, -1.0), tap(300.0, -6.0, 1.0)]);
        let out = impulse(&mut d, 20_000);
        assert!((out[4_800].0 - 1.0).abs() < 1e-3 && out[4_800].1.abs() < 1e-3);
        assert!((out[14_400].1 - 0.501).abs() < 0.01 && out[14_400].0.abs() < 1e-3);
        let loud = out.iter().filter(|o| o.0.abs() + o.1.abs() > 0.01).count();
        assert_eq!(loud, 2);
    }

    #[test]
    fn feedback_repeats_the_chosen_tap() {
        let mut d = fx(
            &[(idx::FEEDBACK, 50.0), (idx::FEEDBACK_TAP, 1.0)],
            &[tap(100.0, 0.0, 0.0)],
        );
        let out = impulse(&mut d, 20_000);
        assert!((out[4_800].0 - 1.0).abs() < 1e-3);
        // 100 ms after the echo comes its repeat at half of 0.98.
        assert!((out[9_600].0 - 0.49).abs() < 0.01, "{}", out[9_600].0);
    }

    #[test]
    fn a_tap_transposes_and_filters() {
        let run = |t: Tap, hz: f32| {
            let mut d = fx(&[], &[t]);
            sine(hz, 1.0, 0.5, 48_000.0)
                .into_iter()
                .map(|x| d.process(x, x, None).0)
                .skip(24_000)
                .collect::<Vec<_>>()
        };
        let mut t = tap(100.0, 0.0, 0.0);
        t.pitch = 12.0;
        let up = run(t, 400.0);
        assert!(tone(&up, 800.0, 48_000.0) > 0.25);
        assert!(tone(&up, 400.0, 48_000.0) < 0.05);
        let mut t = tap(100.0, 0.0, 0.0);
        t.low_pass = 500.0;
        assert!(tone(&run(t, 5_000.0), 5_000.0, 48_000.0) < 0.02);
    }

    #[test]
    fn sync_stretches_the_times_with_the_tempo() {
        let mut d = fx(
            &[(idx::SYNC, 1.0), (idx::REF_TEMPO, 120.0)],
            &[tap(500.0, 0.0, 0.0)],
        );
        d.set_tempo(60.0);
        d.reset();
        let out = impulse(&mut d, 50_000);
        assert!((out[48_000].0 - 1.0).abs() < 1e-3);
    }

    #[test]
    fn a_damaged_bank_is_read_safely() {
        let mut d = DelayDesigner::new(48_000.0);
        d.set_bank(&[f32::NAN; 400]);
        assert_eq!(d.count, MAX_TAPS);
        d.set_bank(&[1.0; 5]);
        assert_eq!(d.count, 0);
        let (l, _) = d.process(0.5, 0.5, None);
        assert!(l.is_finite());
    }
}

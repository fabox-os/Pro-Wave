//! Vintage Clav (the D6): a string struck against the frets by a tangent under each key,
//! damped by yarn when the key comes up, heard by two pickups (near the neck and near the
//! bridge) through the rocker switches.
use crate::delay::Delay;
use crate::dsp::{db_gain, drive, note_hz, Noise};
use crate::expression::Tilt;
use crate::filter::{OnePole, Svf, SvfCoefs};
use crate::param::{amount, choice, knob, params, toggle, ParamSpec, Settings};
use crate::voices::{each, Keys, Performance};
use crate::{Clock, Instrument, NoteExpression};

pub const PICKUPS: &[&str] = &["Neck", "Bridge", "Both In Phase", "Both Out of Phase"];

params! {
    PICKUP => choice("Pickup", "Pickups", PICKUPS, 2),
    BRILLIANT => toggle("Brilliant", "Tone", true),
    TREBLE => toggle("Treble", "Tone", false),
    MEDIUM => toggle("Medium", "Tone", false),
    SOFT => toggle("Soft", "Tone", false),
    HARDNESS => amount("Hardness", "String", 0.6),
    DECAY => knob("Decay", "String", 0.2, 8.0, 3.0, "s"),
    DAMP => amount("Damper", "String", 0.6),
    MUTE => amount("Mute", "String", 0.0),
    CLICK => amount("Key Click", "String", 0.4),
    DRIVE => amount("Distortion", "Output", 0.1),
    VOLUME => knob("Volume", "Output", -40.0, 6.0, -4.0, "dB"),
}

pub fn specs() -> &'static [ParamSpec] {
    SPECS
}

const VOICES: usize = 16;
/// Where the pickups sit, as a fraction of the string from the bridge.
const NECK: f32 = 0.28;
const BRIDGE: f32 = 0.085;

struct Voice {
    line: Delay,
    loop_filter: OnePole,
    /// The string's period in samples.
    period: f32,
    /// Gain per trip round the loop.
    feedback: f32,
    damping: bool,
    /// Samples of the tangent's blow left to feed in.
    strike: u32,
    strike_len: u32,
    strike_gain: f32,
    click: f32,
    level: f32,
    active: bool,
    note: u8,
    expr: NoteExpression,
    tilt: Tilt,
}

impl Voice {
    fn new(sr: f32) -> Self {
        Self {
            line: Delay::new((sr / 20.0) as usize + 8),
            loop_filter: OnePole::default(),
            period: 100.0,
            feedback: 0.0,
            damping: false,
            strike: 0,
            strike_len: 1,
            strike_gain: 0.0,
            click: 0.0,
            level: 0.0,
            active: false,
            note: 0,
            expr: NoteExpression::default(),
            tilt: Tilt::default(),
        }
    }
}

pub struct Clav {
    s: Settings,
    sr: f32,
    keys: Keys,
    voices: Vec<Voice>,
    noise: Noise,
    high: Svf,
    treble: OnePole,
    medium: Svf,
    soft: OnePole,
    perf: Performance,
    tuning: f32,
}

impl Clav {
    pub fn new(values: Vec<f32>, sr: f32) -> Self {
        Self {
            s: Settings::new(specs(), values),
            sr,
            keys: Keys::new(VOICES),
            voices: (0..VOICES).map(|_| Voice::new(sr)).collect(),
            noise: Noise::new(11),
            high: Svf::default(),
            treble: OnePole::default(),
            medium: Svf::default(),
            soft: OnePole::default(),
            perf: Performance::default(),
            tuning: 440.0,
        }
    }

    /// The gain per period for a note of `hz` to fade 60 dB in `seconds`.
    fn loop_gain(hz: f32, seconds: f32) -> f32 {
        (-6.9 / (seconds.max(0.01) * hz)).exp()
    }

    fn release(&mut self, i: usize) {
        let damp = self.s.get(DAMP);
        if let Some(v) = self.voices.get_mut(i) {
            if v.active && !v.damping {
                v.damping = true;
                let hz = self.sr / v.period;
                v.feedback = Self::loop_gain(hz, 0.6 - 0.57 * damp);
                v.click = self.s.get(CLICK) * 0.5;
            }
        }
    }

    fn tone(&mut self, x: f32) -> f32 {
        let mut y = x;
        if self.s.on(SOFT) {
            y = self.soft.low(y, OnePole::coeff(900.0, self.sr)) * 1.6;
        }
        if self.s.on(MEDIUM) {
            let c = SvfCoefs::new(1_000.0, 0.3, self.sr);
            y += self.medium.tick(y, &c).band * 0.8;
        }
        if self.s.on(TREBLE) {
            y += (y - self.treble.low(y, OnePole::coeff(2_000.0, self.sr))) * 1.2;
        }
        if self.s.on(BRILLIANT) {
            let c = SvfCoefs::new(350.0, 0.0, self.sr);
            y = self.high.tick(y, &c).high * 1.3;
        }
        y
    }
}

impl Instrument for Clav {
    fn note_on(&mut self, pitch: u8, vel: u8) {
        let i = self.keys.press(pitch);
        let vel = f32::from(vel.clamp(1, 127)) / 127.0;
        let hz = note_hz(f32::from(pitch), self.tuning);
        let decay = self.s.get(DECAY) * (1.0 - self.s.get(MUTE) * 0.93);
        let hardness = self.s.get(HARDNESS);
        let click = self.s.get(CLICK);
        let sr = self.sr;
        let Some(v) = self.voices.get_mut(i) else {
            return;
        };
        v.period = (sr / hz).max(2.0);
        v.line.clear();
        v.loop_filter = OnePole::default();
        // Long low strings ring longer than short high ones.
        let key = (110.0 / hz).powf(0.25);
        v.feedback = Self::loop_gain(hz, decay * key);
        // A harder, faster blow is a shorter pulse.
        v.strike_len = ((v.period * (0.45 - 0.35 * hardness * (0.4 + 0.6 * vel))) as u32).max(2);
        v.strike = v.strike_len;
        v.strike_gain = vel.powf(1.3);
        v.click = click * vel;
        v.damping = false;
        v.active = true;
        v.level = 1.0;
        v.note = pitch;
        v.expr = NoteExpression::default();
        v.tilt = Tilt::default();
    }

    fn note_off(&mut self, pitch: u8) {
        for i in each(self.keys.lift(pitch)) {
            self.release(i);
        }
    }

    fn all_notes_off(&mut self) {
        for i in each(self.keys.clear()) {
            self.release(i);
        }
    }

    fn control(&mut self, number: u8, value: u16) {
        if let Some(down) = self.perf.take(number, value) {
            for i in each(self.keys.pedal(down)) {
                self.release(i);
            }
        }
    }

    fn express(&mut self, pitch: u8, e: NoteExpression) {
        for v in self.voices.iter_mut() {
            if v.note == pitch && v.active {
                v.expr = e;
            }
        }
    }

    fn set_param(&mut self, index: usize, value: f32) {
        self.s.set(index, value);
    }

    fn clock(&mut self, clock: &Clock) {
        self.tuning = clock.tuning_hz;
    }

    fn render(&mut self) -> (f32, f32) {
        let pickup = self.s.choice(PICKUP);
        let hardness = self.s.get(HARDNESS);
        let loop_coeff = OnePole::coeff(2_000.0 + 12_000.0 * hardness, self.sr);
        let bend = (-self.perf.bend * 2.0 / 12.0).exp2();
        let mut mix = 0.0;
        for i in 0..VOICES {
            let v = &mut self.voices[i];
            if !v.active {
                continue;
            }
            let period = v.period * bend * (-v.expr.bend / 12.0).exp2();
            let mut x = 0.0;
            if v.strike > 0 {
                let t = 1.0 - v.strike as f32 / v.strike_len as f32;
                x = (t * std::f32::consts::PI).sin() * v.strike_gain;
                v.strike -= 1;
            }
            // The lowpass in the loop delays by under a sample; the line is that much shorter.
            let back = v.line.read(period - 1.0 - (1.0 - loop_coeff) / loop_coeff);
            let y = x + v.loop_filter.low(back, loop_coeff) * v.feedback;
            v.line.push(y);
            let at = |p: f32| y - v.line.read(period * p * 2.0);
            let neck = at(NECK);
            let bridge = at(BRIDGE);
            let mut out = match pickup {
                0 => neck,
                1 => bridge * 1.4,
                2 => (neck + bridge) * 0.7,
                _ => (neck - bridge) * 0.9,
            };
            if v.click > 1e-3 {
                out += self.noise.next() * v.click * 0.3;
                v.click *= (-6.9 / (0.006 * self.sr)).exp();
            }
            v.level += (y.abs() - v.level) * 0.002;
            if v.strike == 0 && v.level < 2e-5 && v.click <= 1e-3 {
                v.active = false;
                self.keys.free(i);
            }
            mix += v.tilt.tick(out, v.expr, self.sr) * v.expr.gain();
        }
        let y = self.tone(mix * 0.45);
        let y = drive(y, self.s.get(DRIVE)) * db_gain(self.s.get(VOLUME));
        let y = crate::dsp::safe(y);
        (y, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{brightness, level_at, peak_hz, render, rms, SR};

    fn clav(changes: &[(usize, f32)]) -> Clav {
        let mut v: Vec<f32> = specs().iter().map(|p| p.default).collect();
        for (i, x) in changes {
            v[*i] = *x;
        }
        Clav::new(v, SR)
    }

    fn play(c: &mut Clav, pitch: u8, frames: usize) -> Vec<f32> {
        c.note_on(pitch, 100);
        render(c, frames)
    }

    #[test]
    fn a_string_sounds_at_its_pitch() {
        for (note, hz) in [(45, 110.0), (57, 220.0), (69, 440.0)] {
            let x = play(&mut clav(&[]), note, 24_000);
            let found = peak_hz(&x, hz * 0.8, hz * 1.2);
            assert!((found / hz - 1.0).abs() < 0.01, "{note}: {found}");
        }
    }

    #[test]
    fn releasing_the_key_damps_the_string() {
        let mut held = clav(&[]);
        let mut let_go = clav(&[]);
        let _ = play(&mut held, 57, 9_600);
        let _ = play(&mut let_go, 57, 9_600);
        let_go.note_off(57);
        render(&mut held, 14_400);
        render(&mut let_go, 14_400);
        assert!(rms(&render(&mut let_go, 4_800)) < rms(&render(&mut held, 4_800)) * 0.1);
    }

    #[test]
    fn the_pickups_hear_different_harmonics() {
        // At a quarter of the string from the bridge the fourth harmonic has a node, so the
        // neck pickup hears it far less than the bridge pickup does.
        let neck = play(&mut clav(&[(PICKUP, 0.0), (BRILLIANT, 0.0)]), 45, 24_000);
        let bridge = play(&mut clav(&[(PICKUP, 1.0), (BRILLIANT, 0.0)]), 45, 24_000);
        let ratio = |x: &[f32]| level_at(x, 440.0) / level_at(x, 110.0).max(1e-9);
        assert!(ratio(&bridge) > ratio(&neck) * 1.5 || ratio(&neck) > ratio(&bridge) * 1.5);
        let out = play(&mut clav(&[(PICKUP, 3.0)]), 45, 24_000);
        let in_phase = play(&mut clav(&[(PICKUP, 2.0)]), 45, 24_000);
        let diff: Vec<f32> = out.iter().zip(&in_phase).map(|(a, b)| a - b).collect();
        assert!(rms(&diff) > rms(&in_phase) * 0.3);
    }

    #[test]
    fn the_switches_change_the_tone_and_mute_shortens_the_note() {
        let bright = play(&mut clav(&[]), 45, 9_600);
        let soft = play(&mut clav(&[(BRILLIANT, 0.0), (SOFT, 1.0)]), 45, 9_600);
        assert!(brightness(&soft, 2_000.0) < brightness(&bright, 2_000.0) * 0.6);
        let mut muted = clav(&[(MUTE, 1.0)]);
        let mut open = clav(&[]);
        let _ = play(&mut muted, 45, 48_000);
        let _ = play(&mut open, 45, 48_000);
        assert!(rms(&render(&mut muted, 4_800)) < rms(&render(&mut open, 4_800)) * 0.2);
    }
}

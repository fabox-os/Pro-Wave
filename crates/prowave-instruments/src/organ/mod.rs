//! Vintage B3: 91 tone wheels that always turn, shared by every key through nine drawbars,
//! with key click, single-triggered percussion, the scanner vibrato and chorus, tube drive
//! and the Leslie.
mod leslie;
mod params;
#[cfg(test)]
mod tests;

pub use params::*;

use crate::delay::Delay;
use crate::dsp::{db_gain, drive, note_hz, sine, wrap, Noise, Smooth};
use crate::param::Settings;
use crate::voices::Performance;
use crate::{Clock, Instrument};
use leslie::{Leslie, Speeds};

/// The wheels of the generator: MIDI notes 24 to 114.
const WHEELS: usize = 91;
const LOWEST: i32 = 24;
/// Semitones above the key of each drawbar (16' to 1').
const OFFSETS: [i32; DRAWBARS] = [-12, 7, 0, 12, 19, 24, 28, 31, 36];

/// The wheel a drawbar of the key `pitch` sounds, folding the ends back an octave as the
/// organ does.
pub fn wheel(pitch: u8, bar: usize) -> usize {
    let mut note = i32::from(pitch) + OFFSETS[bar.min(DRAWBARS - 1)];
    while note < LOWEST {
        note += 12;
    }
    while note >= LOWEST + WHEELS as i32 {
        note -= 12;
    }
    (note - LOWEST) as usize
}

/// The level of a drawbar at position `n` (0 to 8), about 3 dB a step.
pub fn bar_level(n: f32) -> f32 {
    if n < 0.5 {
        0.0
    } else {
        db_gain((n.round().min(8.0) - 8.0) * 3.0)
    }
}

pub struct Organ {
    s: Settings,
    sr: f32,
    /// The keys that are down (the organ has no voices: every key opens wheels).
    down: [bool; 128],
    sustained: [bool; 128],
    pedal: bool,
    phase: [f32; WHEELS],
    /// The level each wheel sounds at, moving towards `wanted`.
    level: [f32; WHEELS],
    wanted: [f32; WHEELS],
    /// Whether a wheel may be sounding.
    live: bool,
    perc_env: f32,
    perc_wheel: usize,
    perc_phase: f32,
    click_env: f32,
    noise: Noise,
    scanner: Delay,
    scanner_phase: f32,
    leslie: Leslie,
    volume: Smooth,
    perf: Performance,
    tuning: f32,
    /// Quiet samples left before the effects' tails are over.
    tail: u32,
    hz: [f32; WHEELS],
}

impl Organ {
    pub fn new(values: Vec<f32>, sr: f32) -> Self {
        let s = Settings::new(specs(), values);
        let volume = Smooth::new(db_gain(s.get(VOLUME)), sr);
        let mut organ = Self {
            s,
            sr,
            down: [false; 128],
            sustained: [false; 128],
            pedal: false,
            phase: std::array::from_fn(|i| (i as f32 * 0.618_034).fract()),
            level: [0.0; WHEELS],
            wanted: [0.0; WHEELS],
            live: false,
            perc_env: 0.0,
            perc_wheel: 0,
            perc_phase: 0.0,
            click_env: 0.0,
            noise: Noise::new(3),
            scanner: Delay::new((sr * 0.01) as usize),
            scanner_phase: 0.0,
            leslie: Leslie::new(sr),
            volume,
            perf: Performance::default(),
            tuning: 440.0,
            tail: 0,
            hz: [0.0; WHEELS],
        };
        organ.retune();
        organ
    }

    fn retune(&mut self) {
        for (i, hz) in self.hz.iter_mut().enumerate() {
            *hz = note_hz((LOWEST + i as i32) as f32, self.tuning);
        }
    }

    fn sounding(&self, key: usize) -> bool {
        self.down[key] || self.sustained[key]
    }

    /// Opens the wheels of the keys that sound, through the drawbars.
    fn contacts(&mut self) {
        let mut wanted = [0.0f32; WHEELS];
        let perc = self.s.on(PERC_ON);
        for key in 0..128u8 {
            if !self.sounding(usize::from(key)) {
                continue;
            }
            for bar in 0..DRAWBARS {
                // With percussion on, the 1' drawbar is out of use.
                if perc && bar == DRAWBARS - 1 {
                    continue;
                }
                let level = bar_level(self.s.get(BAR1 + bar));
                wanted[wheel(key, bar)] += level;
            }
        }
        self.wanted = wanted;
        self.live = true;
        self.tail = (self.sr * 3.0) as u32;
    }

    fn speeds(&self) -> Speeds {
        // The modulation wheel switches the rotors to tremolo, as on a real controller.
        let choice = if self.perf.wheel > 0.5 {
            2
        } else {
            self.s.choice(ROTOR)
        };
        let (horn, drum) = match choice {
            1 => (self.s.get(HORN_SLOW), self.s.get(BASS_SLOW)),
            2 => (self.s.get(HORN_FAST), self.s.get(BASS_FAST)),
            _ => (0.0, 0.0),
        };
        Speeds {
            horn,
            drum,
            accel: self.s.get(ACCEL),
        }
    }

    /// The rates of the horn and the drum now, in Hz.
    pub fn rotor_rates(&self) -> (f32, f32) {
        self.leslie.rates()
    }

    /// The vibrato and chorus scanner.
    fn scan(&mut self, x: f32) -> f32 {
        self.scanner.push(x);
        let mode = self.s.choice(VIBRATO);
        if mode == 0 {
            return x;
        }
        self.scanner_phase = wrap(self.scanner_phase + 6.9 / self.sr);
        let depth = [0.0003, 0.0006, 0.0009][(mode - 1) % 3];
        let delay = (0.001 + depth * sine(self.scanner_phase)) * self.sr;
        let moved = self.scanner.read(delay);
        if mode > 3 {
            (x + moved) * 0.6
        } else {
            moved
        }
    }

    fn release_key(&mut self, key: usize) {
        self.sustained[key] = false;
        self.contacts();
    }
}

impl Instrument for Organ {
    fn note_on(&mut self, pitch: u8, _vel: u8) {
        let key = usize::from(pitch & 127);
        let first = !(0..128).any(|k| self.down[k]);
        self.down[key] = true;
        self.sustained[key] = false;
        self.click_env = self.s.get(CLICK);
        if self.s.on(PERC_ON) && first {
            let offset = if self.s.choice(PERC_HARM) == 0 {
                12.0
            } else {
                19.0
            };
            let note = f32::from(pitch) + offset;
            self.perc_wheel = ((note as i32 - LOWEST).clamp(0, WHEELS as i32 - 1)) as usize;
            self.perc_env = if self.s.choice(PERC_LEVEL) == 0 {
                1.0
            } else {
                0.5
            };
        }
        self.contacts();
    }

    fn note_off(&mut self, pitch: u8) {
        let key = usize::from(pitch & 127);
        if !self.down[key] {
            return;
        }
        self.down[key] = false;
        if self.pedal {
            self.sustained[key] = true;
        } else {
            self.click_env = self.s.get(CLICK) * 0.3;
        }
        self.contacts();
    }

    fn all_notes_off(&mut self) {
        self.down = [false; 128];
        self.sustained = [false; 128];
        self.pedal = false;
        self.contacts();
    }

    fn control(&mut self, number: u8, value: u16) {
        if let Some(down) = self.perf.take(number, value) {
            self.pedal = down;
            if !down {
                for key in 0..128 {
                    if self.sustained[key] {
                        self.release_key(key);
                    }
                }
            }
        }
    }

    fn set_param(&mut self, index: usize, value: f32) {
        if self.s.set(index, value) && (index <= BAR9 || index == PERC_ON) {
            self.contacts();
        }
    }

    fn clock(&mut self, clock: &Clock) {
        if clock.tuning_hz != self.tuning {
            self.tuning = clock.tuning_hz;
            self.retune();
        }
    }

    fn render(&mut self) -> (f32, f32) {
        let mut dry = 0.0;
        if self.live || self.perc_env > 0.0 {
            let bend = (self.perf.bend * 2.0 / 12.0).exp2();
            let mut live = false;
            for i in 0..WHEELS {
                // A contact closes and opens in under a millisecond.
                self.level[i] += (self.wanted[i] - self.level[i]) * (200.0 / self.sr).min(1.0);
                self.phase[i] = wrap(self.phase[i] + self.hz[i] * bend / self.sr);
                if self.level[i] > 1e-5 || self.wanted[i] > 0.0 {
                    live = true;
                    dry += sine(self.phase[i]) * self.level[i];
                }
            }
            self.live = live;
            dry *= 0.18;
            if self.perc_env > 1e-4 {
                let decay = if self.s.choice(PERC_SPEED) == 0 {
                    0.25
                } else {
                    0.8
                };
                self.perc_env *= (-6.9 / (decay * self.sr)).exp();
                self.perc_phase = wrap(self.perc_phase + self.hz[self.perc_wheel] / self.sr);
                dry += sine(self.perc_phase) * self.perc_env * 0.3;
            } else {
                self.perc_env = 0.0;
            }
        } else if self.tail == 0 {
            return (0.0, 0.0);
        }
        if self.click_env > 1e-3 {
            dry += self.noise.next() * self.click_env * 0.2;
            self.click_env *= (-6.9 / (0.008 * self.sr)).exp();
        }
        if !self.live {
            self.tail = self.tail.saturating_sub(1);
        }
        let x = self.scan(dry);
        let x = drive(x, self.s.get(DRIVE));
        let (l, r) = if self.s.on(LESLIE_ON) {
            let speed = self.speeds();
            self.leslie.tick(x, speed, self.s.get(SPREAD))
        } else {
            (x, x)
        };
        let gain = self.volume.next(db_gain(self.s.get(VOLUME)));
        (crate::dsp::safe(l * gain), crate::dsp::safe(r * gain))
    }
}

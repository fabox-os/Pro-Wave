//! One note of the ensemble: several players, each a little out of tune with its own
//! vibrato, with the articulation that shapes it.
use crate::dsp::{note_hz, pulse, saw, sine, wrap, Noise};
use crate::env::{Adsr, AdsrTimes};
use crate::expression::NoteExpression;
use crate::filter::{Svf, SvfCoefs};

pub const MAX_PLAYERS: usize = 8;

/// The shape an articulation gives a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Play {
    #[default]
    Sustain,
    Legato,
    Staccato,
    Spiccato,
    Pizzicato,
    Tremolo,
    Marcato,
    Sforzando,
    Muted,
    Fall,
}

impl Play {
    /// The articulation by its name in the list.
    pub fn named(name: &str) -> Play {
        match name {
            "Legato" => Play::Legato,
            "Staccato" => Play::Staccato,
            "Spiccato" => Play::Spiccato,
            "Pizzicato" => Play::Pizzicato,
            "Tremolo" => Play::Tremolo,
            "Marcato" => Play::Marcato,
            "Sforzando" => Play::Sforzando,
            "Muted" => Play::Muted,
            "Fall" => Play::Fall,
            _ => Play::Sustain,
        }
    }

    /// Whether the note ends by itself, however long the key is held.
    pub fn short(self) -> bool {
        matches!(self, Play::Staccato | Play::Spiccato | Play::Pizzicato)
    }

    /// The envelope, from the attack and release dials.
    pub fn times(self, attack: f32, release: f32, sr: f32) -> AdsrTimes {
        let (a, d, s, r) = match self {
            Play::Staccato => (0.012, 0.22, 0.0, 0.12),
            Play::Spiccato => (0.004, 0.11, 0.0, 0.08),
            Play::Pizzicato => (0.002, 0.7, 0.0, 0.3),
            Play::Marcato => (0.015, 0.25, 0.65, release),
            Play::Sforzando => (0.01, 0.18, 0.35, release),
            _ => (attack, 0.2, 1.0, release),
        };
        AdsrTimes::new(a, d, s, r, sr)
    }
}

/// What the dials give every note.
#[derive(Clone, Copy)]
pub struct Ensemble {
    pub horns: bool,
    pub players: usize,
    pub detune: f32,
    pub vib_rate: f32,
    pub vib_depth: f32,
    pub brightness: f32,
    pub expression: f32,
    pub tuning: f32,
    pub bend: f32,
    /// Semitones the section is shifted (none: it plays the keys as written).
    pub sample_rate: f32,
}

#[derive(Clone, Copy, Default)]
pub struct Voice {
    pub note: u8,
    pub pitch: f32,
    pub velocity: f32,
    pub play: Play,
    pub env: Adsr,
    pub age: f32,
    pub released: f32,
    phase: [f32; MAX_PLAYERS],
    vib: [f32; MAX_PLAYERS],
    filter: Svf,
    coefs: SvfCoefs,
    dt: [f32; MAX_PLAYERS],
    swell: f32,
    pub expr: NoteExpression,
}

impl Voice {
    pub fn start(&mut self, note: u8, velocity: f32, play: Play, noise: &mut Noise, legato: bool) {
        if !(legato && self.env.active()) {
            self.pitch = f32::from(note);
            self.age = 0.0;
            self.env.start();
            for i in 0..MAX_PLAYERS {
                self.phase[i] = noise.unit();
                self.vib[i] = noise.unit();
            }
            self.filter = Svf::default();
        }
        self.note = note;
        self.velocity = velocity;
        self.play = play;
        self.expr = NoteExpression::default();
        self.released = 0.0;
    }

    pub fn release(&mut self) {
        if self.released <= 0.0 {
            self.released = self.age.max(1e-3);
        }
        self.env.release();
    }

    /// Works out pitches and the filter for the next few samples.
    pub fn control(&mut self, e: &Ensemble, block: f32) {
        let glide = if self.play == Play::Legato { 0.12 } else { 1.0 };
        self.pitch += (f32::from(self.note) - self.pitch) * glide;
        let fade_in = (self.age / 0.4).min(1.0);
        let mut bend = e.bend + self.expr.bend;
        if self.play == Play::Fall && self.released > 0.0 {
            bend -= ((self.age - self.released) * 14.0).min(7.0);
        }
        if e.horns {
            // A brass note starts just under the pitch.
            bend -= 0.5 * (-self.age * 30.0).exp();
        }
        for i in 0..e.players {
            let spread = if e.players == 1 {
                0.0
            } else {
                i as f32 / (e.players - 1) as f32 * 2.0 - 1.0
            };
            self.vib[i] =
                wrap(self.vib[i] + e.vib_rate * (1.0 + spread * 0.08) * block / e.sample_rate);
            let vib = sine(self.vib[i]) * e.vib_depth * 0.35 * fade_in;
            let note = self.pitch + bend + vib + spread * e.detune / 100.0;
            self.dt[i] = (note_hz(note, e.tuning) / e.sample_rate).min(0.45);
        }
        let hz = note_hz(self.pitch, e.tuning);
        let loud = self.velocity * e.expression;
        let brightness = (e.brightness + self.expr.timbre * 0.5).clamp(0.0, 1.0);
        let cutoff = if e.horns {
            // Brass gets brighter as it gets louder.
            let swell = self.env.level * (0.35 + 0.65 * loud);
            hz * 1.2 + 200.0 + 10_000.0 * swell * swell * swell * (0.3 + brightness)
        } else {
            let base = 1_000.0 + 7_000.0 * brightness * (0.5 + 0.5 * loud);
            if self.play == Play::Pizzicato {
                hz * 2.0 + base * (-self.age * 9.0).exp()
            } else {
                base + hz
            }
        };
        self.coefs = SvfCoefs::new(cutoff, if e.horns { 0.3 } else { 0.1 }, e.sample_rate);
        self.swell = if self.play == Play::Sforzando {
            // Loud, then soft, then swelling.
            1.0 + 1.2 * (-self.age * 12.0).exp() + 0.5 * (self.age / 1.5).min(1.0) - 0.3
        } else {
            1.0
        };
    }

    pub fn tick(&mut self, e: &Ensemble, times: &AdsrTimes, noise: &mut Noise) -> (f32, f32) {
        let env = self.env.next(times);
        self.age += 1.0 / e.sample_rate;
        let (mut l, mut r) = (0.0, 0.0);
        for i in 0..e.players {
            self.phase[i] = wrap(self.phase[i] + self.dt[i]);
            let x = if e.horns {
                saw(self.phase[i], self.dt[i]) * 0.7 + pulse(self.phase[i], self.dt[i], 0.35) * 0.3
            } else {
                saw(self.phase[i], self.dt[i])
            };
            let pan = if e.players == 1 {
                0.0
            } else {
                i as f32 / (e.players - 1) as f32 * 2.0 - 1.0
            };
            l += x * (1.0 - pan * 0.6);
            r += x * (1.0 + pan * 0.6);
        }
        let norm = 1.0 / (e.players as f32).sqrt();
        let mut mono = (l + r) * 0.5 * norm;
        let side = (l - r) * 0.5 * norm;
        // Bow hair or breath.
        let air = noise.next();
        let burst = (-self.age * 25.0).exp();
        mono += air
            * match self.play {
                Play::Spiccato => 0.5 * burst,
                Play::Pizzicato => 0.2 * burst,
                Play::Tremolo => 0.06,
                _ => 0.015 + 0.08 * burst,
            };
        let mut gain = env * self.velocity.max(0.05) * e.expression * self.swell * self.expr.gain();
        if self.play == Play::Tremolo {
            // The bow goes back and forth.
            gain *= 0.55 + 0.45 * sine(wrap(self.age * 11.0)).abs();
        }
        let out = self.filter.tick(mono, &self.coefs);
        let filtered = if self.play == Play::Muted {
            out.band * 1.4
        } else {
            out.low
        };
        (
            (filtered + side * 0.6) * gain,
            (filtered - side * 0.6) * gain,
        )
    }
}

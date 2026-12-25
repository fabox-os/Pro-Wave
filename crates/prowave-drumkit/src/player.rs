//! Playing the takes and mixing the microphones, one frame at a time.

use std::f32::consts::FRAC_PI_4;

use crate::model::{map_key, KitSettings, MicSettings, Piece, PieceSettings, PIECES};
use crate::room::Room;
use crate::synth::{self, Strike};

/// Strikes that can sound at once.
pub const VOICES: usize = 32;
const LAYERS: usize = 3;
const TAKES: usize = 2;
/// How long the room and delays run on after the last strike, in seconds.
const TAIL_SECONDS: f32 = 4.0;
/// The distance of each piece from the overheads, in metres, and its direction (-1 left).
const PLACE: [(f32, f32); PIECES] = [
    (1.35, 0.0),
    (0.95, -0.15),
    (0.85, -0.55),
    (0.75, -0.3),
    (0.8, 0.2),
    (1.0, 0.55),
    (0.55, -0.75),
    (0.6, 0.7),
];
const SPEED_OF_SOUND: f32 = 343.0;

/// A short mono delay line.
struct Delay {
    buf: Vec<f32>,
    at: usize,
}

impl Delay {
    fn new(frames: usize) -> Self {
        Self {
            buf: vec![0.0; frames.max(2)],
            at: 0,
        }
    }

    fn run(&mut self, x: f32, delay: usize) -> f32 {
        let n = self.buf.len();
        self.buf[self.at] = x;
        let out = self.buf[(self.at + n - delay.min(n - 1)) % n];
        self.at = (self.at + 1) % n;
        out
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    active: bool,
    piece: usize,
    articulation: usize,
    /// Velocity layer times the takes, plus the round-robin take.
    take: usize,
    pos: f64,
    gain: f32,
    /// The damping envelope and its per-frame fall.
    env: f32,
    fall: f32,
    age: u32,
}

/// The gains one piece has in the mix, worked out when a setting changes.
#[derive(Clone, Copy, Default)]
struct Gains {
    close_l: f32,
    close_r: f32,
    over_l: f32,
    over_r: f32,
    over_delay: usize,
    bleed_l: f32,
    bleed_r: f32,
    rate: f64,
    room: f32,
}

/// A kit: its takes, settings, voices and microphones.
pub struct AcousticKit {
    sr: f32,
    settings: KitSettings,
    /// `takes[piece][articulation][layer][take]`.
    takes: Vec<Vec<[[Vec<f32>; TAKES]; LAYERS]>>,
    voices: [Voice; VOICES],
    gains: [Gains; PIECES],
    over: [Delay; PIECES],
    bleed: [Delay; 2],
    bleed_low: [f32; 2],
    over_low: [f32; 2],
    room: Room,
    hits: [usize; PIECES],
    idle: u32,
    master: [f32; 4],
}

fn db(v: f32) -> f32 {
    if v <= -59.9 {
        0.0
    } else {
        10f32.powf(v / 20.0)
    }
}

impl AcousticKit {
    /// Synthesizes the kit at `sample_rate` Hz. Takes a moment and allocates: not on the audio
    /// thread.
    pub fn new(settings: &KitSettings, sample_rate: f32) -> Self {
        let sr = if sample_rate.is_finite() {
            sample_rate.clamp(8_000.0, 96_000.0)
        } else {
            48_000.0
        };
        let settings = settings.clamped();
        let takes = Piece::ALL
            .iter()
            .map(|&piece| {
                let model = usize::from(settings.pieces[piece.index()].model);
                (0..piece.articulations())
                    .map(|articulation| {
                        std::array::from_fn(|layer| {
                            std::array::from_fn(|take| {
                                synth::render(
                                    &Strike {
                                        piece,
                                        articulation,
                                        model,
                                        layer,
                                        take,
                                    },
                                    sr,
                                )
                            })
                        })
                    })
                    .collect()
            })
            .collect();
        let mut kit = Self {
            sr,
            settings,
            takes,
            voices: [Voice::default(); VOICES],
            gains: [Gains::default(); PIECES],
            over: std::array::from_fn(|_| Delay::new((0.012 * sr) as usize)),
            bleed: std::array::from_fn(|_| Delay::new((0.004 * sr) as usize)),
            bleed_low: [0.0; 2],
            over_low: [0.0; 2],
            room: Room::new(sr),
            hits: [0; PIECES],
            idle: 0,
            master: [0.0; 4],
        };
        kit.update();
        kit
    }

    /// The sample rate the takes were made at.
    pub fn sample_rate(&self) -> f32 {
        self.sr
    }

    pub fn settings(&self) -> &KitSettings {
        &self.settings
    }

    /// New settings for piece `index`, put into range. Allocation free. A new model is not heard
    /// until the kit is rebuilt.
    pub fn set_piece(&mut self, index: usize, s: PieceSettings) {
        if let Some(p) = self.settings.pieces.get_mut(index) {
            *p = s.clamped();
            self.update();
        }
    }

    /// New microphone settings, put into range. Allocation free.
    pub fn set_mics(&mut self, mics: MicSettings) {
        self.settings.mics = mics.clamped();
        self.update();
    }

    fn update(&mut self) {
        let mics = self.settings.mics;
        self.room.set_size(mics.room_size);
        self.master = [
            db(mics.close_db),
            db(mics.overhead_db),
            db(mics.room_db),
            db(mics.bleed_db),
        ];
        let close: [(f32, f32); PIECES] = std::array::from_fn(|i| {
            let p = &self.settings.pieces[i];
            let level = if p.mute { 0.0 } else { db(p.level_db) };
            let angle = (p.pan + 1.0) * FRAC_PI_4;
            (level * angle.cos(), level * angle.sin())
        });
        let total = close.iter().fold((0.0, 0.0), |t, c| (t.0 + c.0, t.1 + c.1));
        let height = mics.overhead_height;
        for (i, g) in self.gains.iter_mut().enumerate() {
            let p = &self.settings.pieces[i];
            let (distance, side) = PLACE[i];
            let distance = distance + height * 0.8;
            let angle = ((side * (1.0 - 0.3 * height)).clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
            let near = if p.mute { 0.0 } else { 1.0 / distance.max(0.3) };
            *g = Gains {
                close_l: close[i].0,
                close_r: close[i].1,
                over_l: near * angle.cos(),
                over_r: near * angle.sin(),
                over_delay: (distance / SPEED_OF_SOUND * self.sr) as usize,
                // What the other pieces' microphones hear of this one.
                bleed_l: if p.mute {
                    0.0
                } else {
                    (total.0 - close[i].0) / 7.0
                },
                bleed_r: if p.mute {
                    0.0
                } else {
                    (total.1 - close[i].1) / 7.0
                },
                rate: f64::from(p.tune / 12.0).exp2(),
                room: if p.mute { 0.0 } else { 1.0 },
            };
        }
    }

    /// How many strikes are sounding.
    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    /// Strikes the piece `key` plays at `velocity` (nothing for other keys).
    pub fn note_on(&mut self, key: u8, velocity: u8) {
        let Some((piece, articulation)) = map_key(key) else {
            return;
        };
        let i = piece.index();
        let vel = f32::from(velocity.clamp(1, 127)) / 127.0;
        // A closed or pedalled hi-hat stops the open one.
        if piece == Piece::HiHat && articulation < 2 {
            let cut = (-6.9078 / (0.06 * self.sr)).exp();
            for v in self
                .voices
                .iter_mut()
                .filter(|v| v.active && v.piece == i && v.articulation == 2)
            {
                v.fall = cut;
            }
        }
        let slot = self
            .voices
            .iter()
            .position(|v| !v.active)
            .or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, v)| v.age)
                    .map(|(k, _)| k)
            })
            .unwrap_or(0);
        let take = self.hits[i] % TAKES;
        self.hits[i] = self.hits[i].wrapping_add(1);
        let damping = self.settings.pieces[i].damping;
        // Undamped takes ring as synthesized; damping shortens them down to a tenth of a second.
        let fall = if damping > 0.01 {
            let t60 = 0.08 * (1.0 / damping).powf(2.0).min(40.0) + 0.05;
            (-6.9078 / (t60 * self.sr)).exp()
        } else {
            1.0
        };
        let layer = layer_of(vel);
        // Between the layers' own levels, velocity still moves the level a little.
        let centre = [0.25, 0.6, 0.9][layer];
        self.voices[slot] = Voice {
            active: true,
            piece: i,
            articulation,
            take: take + layer * TAKES,
            pos: 0.0,
            gain: (vel / centre).clamp(0.3, 1.4),
            env: 1.0,
            fall,
            age: 0,
        };
        self.idle = (TAIL_SECONDS * self.sr) as u32;
    }

    /// Cuts every strike (a short fade).
    pub fn all_notes_off(&mut self) {
        let cut = (-6.9078 / (0.03 * self.sr)).exp();
        for v in self.voices.iter_mut().filter(|v| v.active) {
            v.fall = cut;
        }
    }

    /// One frame of the four microphones mixed, `(left, right)`. Does not allocate.
    pub fn render(&mut self) -> (f32, f32) {
        if self.idle == 0 {
            return (0.0, 0.0);
        }
        self.idle -= 1;
        let mut dry = [0.0f32; PIECES];
        for v in self.voices.iter_mut().filter(|v| v.active) {
            let (layer, take) = (v.take / TAKES, v.take % TAKES);
            let data = self.takes[v.piece]
                .get(v.articulation)
                .map(|a| a[layer][take].as_slice())
                .unwrap_or(&[]);
            let k = v.pos as usize;
            if k + 1 >= data.len() || v.env < 1e-3 {
                v.active = false;
                continue;
            }
            let f = (v.pos - k as f64) as f32;
            dry[v.piece] += (data[k] + (data[k + 1] - data[k]) * f) * v.gain * v.env;
            v.env *= v.fall;
            v.pos += self.gains[v.piece].rate;
            v.age = v.age.saturating_add(1);
        }
        let [close_master, over_master, room_master, bleed_master] = self.master;
        let (mut close, mut over, mut bleed, mut room) =
            ((0.0f32, 0.0f32), (0.0f32, 0.0f32), (0.0, 0.0), 0.0f32);
        for ((&x, g), line) in dry.iter().zip(&self.gains).zip(&mut self.over) {
            close.0 += x * g.close_l;
            close.1 += x * g.close_r;
            let far = line.run(x, g.over_delay);
            over.0 += far * g.over_l;
            over.1 += far * g.over_r;
            bleed.0 += x * g.bleed_l;
            bleed.1 += x * g.bleed_r;
            room += x * g.room;
        }
        // Bleed arrives a few milliseconds later and darker.
        let late = (0.0025 * self.sr) as usize;
        let k = 1.0 - (-std::f32::consts::TAU * 2_500.0 / self.sr).exp();
        let b = [
            self.bleed[0].run(bleed.0, late),
            self.bleed[1].run(bleed.1, late),
        ];
        for (low, x) in self.bleed_low.iter_mut().zip(b) {
            *low += (x - *low) * k;
        }
        // Overheads are high passed at about 200 Hz.
        let k = 1.0 - (-std::f32::consts::TAU * 200.0 / self.sr).exp();
        let mut o = [over.0, over.1];
        for (low, x) in self.over_low.iter_mut().zip(&mut o) {
            *low += (*x - *low) * k;
            *x -= *low;
        }
        let (rl, rr) = self.room.process(room * 0.25);
        let l = close.0 * close_master
            + o[0] * over_master
            + rl * room_master
            + self.bleed_low[0] * bleed_master;
        let r = close.1 * close_master
            + o[1] * over_master
            + rr * room_master
            + self.bleed_low[1] * bleed_master;
        (
            if l.is_finite() {
                l.clamp(-4.0, 4.0)
            } else {
                0.0
            },
            if r.is_finite() {
                r.clamp(-4.0, 4.0)
            } else {
                0.0
            },
        )
    }
}

/// The velocity layer of a velocity from 0 to 1.
fn layer_of(vel: f32) -> usize {
    if vel < 0.4 {
        0
    } else if vel < 0.78 {
        1
    } else {
        2
    }
}

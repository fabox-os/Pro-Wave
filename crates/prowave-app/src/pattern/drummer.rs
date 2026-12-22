//! Drummer regions: the style, kit pieces and settings, and the notes they make.
use super::{drums, Rng};
use crate::model::Note;
// ------------------------------------------------------------------------- drummer

/// The styles a Drummer region plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrumStyle {
    Rock,
    Pop,
    Funk,
    Jazz,
    HipHop,
    Electronic,
}

impl DrumStyle {
    pub const ALL: [DrumStyle; 6] = [
        Self::Rock,
        Self::Pop,
        Self::Funk,
        Self::Jazz,
        Self::HipHop,
        Self::Electronic,
    ];

    /// How it is written in the project file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Rock => "rock",
            Self::Pop => "pop",
            Self::Funk => "funk",
            Self::Jazz => "jazz",
            Self::HipHop => "hip_hop",
            Self::Electronic => "electronic",
        }
    }

    pub fn from_name(name: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|s| s.name() == name)
            .unwrap_or(Self::Rock)
    }

    /// The swing a new region of this style starts with (percent).
    pub fn default_swing(self) -> u8 {
        match self {
            Self::Jazz => 70,
            Self::HipHop => 25,
            _ => 0,
        }
    }
}

/// The kit pieces a Drummer plays; a region plays only the ones that are on.
pub mod parts {
    pub const KICK: u8 = 1;
    pub const SNARE: u8 = 2;
    pub const HIHAT: u8 = 4;
    pub const TOMS: u8 = 8;
    pub const CYMBALS: u8 = 16;
    pub const PERCUSSION: u8 = 32;
    pub const ALL: u8 = 63;
    /// Every piece, in the order the editor lists them.
    pub const LIST: [u8; 6] = [KICK, SNARE, HIHAT, TOMS, CYMBALS, PERCUSSION];
}

/// The kit piece a drum pitch belongs to.
pub fn part_of(pitch: u8) -> u8 {
    use drums::*;
    match pitch {
        0..=37 => parts::KICK,
        SNARE | ELECTRIC_SNARE => parts::SNARE,
        CLAP | TAMBOURINE | COWBELL => parts::PERCUSSION,
        CLOSED_HAT | PEDAL_HAT | OPEN_HAT => parts::HIHAT,
        CRASH | RIDE | 52..=53 | 55 | 57..=59 => parts::CYMBALS,
        _ => parts::TOMS,
    }
}

/// The settings of a Drummer region.
#[derive(Clone, Debug, PartialEq)]
pub struct DrummerParams {
    pub style: DrumStyle,
    /// 0 (simple) - 100 (busy): how many hits the hi-hat, kick and snare add.
    pub complexity: u8,
    /// 0 (soft) - 100 (loud): how hard the drummer plays.
    pub loudness: u8,
    /// 0 - 100: how far the off-beats are pushed back.
    pub swing: u8,
    /// 0 - 100: how likely the last bar of every four ends in a fill.
    pub fills: u8,
    /// The kit pieces that play ([`parts`]).
    pub parts: u8,
    /// Another number plays another variation of the same settings.
    pub seed: u32,
    /// Who plays: an index into [`crate::drummers::DRUMMERS`].
    pub drummer: u8,
    /// The track whose rhythm the kick follows, by name.
    pub follow: Option<String>,
}

impl DrummerParams {
    pub fn new(style: DrumStyle) -> Self {
        Self {
            style,
            complexity: 50,
            loudness: 60,
            swing: style.default_swing(),
            fills: 30,
            parts: parts::ALL,
            seed: 1,
            drummer: 0,
            follow: None,
        }
    }

    pub fn tidy(&mut self) {
        self.complexity = self.complexity.min(100);
        self.loudness = self.loudness.min(100);
        self.swing = self.swing.min(100);
        self.fills = self.fills.min(100);
        self.parts &= parts::ALL;
        self.drummer = self.drummer.min(crate::drummers::DRUMMERS.len() as u8 - 1);
    }
}

/// One bar of the region: its length in quarter notes and its signature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarSpec {
    pub beats: f64,
    pub num: u8,
    pub den: u8,
}

/// A hit before it is turned into a note: sixteenth steps into its bar.
pub(crate) struct Hit {
    pub step: usize,
    pub pitch: u8,
    pub vel: f32,
    pub len: f32,
}

/// The notes of a Drummer region over `bars`, in quarter notes from its start. `follow` holds
/// the beats of the followed track's notes (see [`crate::drummers`]).
pub fn drummer_notes(p: &DrummerParams, bars: &[BarSpec], follow: &[f64]) -> Vec<Note> {
    let lay_back = crate::drummers::drummer(p.drummer).lay_back;
    let mut out = Vec::new();
    let mut start = 0.0f64;
    for (index, bar) in bars.iter().enumerate() {
        let n16 = (bar.beats * 4.0).round() as usize;
        if n16 > 0 {
            let mut gen = BarGen::new(p, index, bar, n16);
            let mut hits = gen.play();
            // The followed notes in this bar, on the nearest sixteenth.
            let mut steps: Vec<usize> = follow
                .iter()
                .map(|b| ((b - start) * 4.0).round())
                .filter(|s| *s >= 0.0 && *s < n16 as f64)
                .map(|s| s as usize)
                .collect();
            steps.dedup();
            crate::drummers::shape(&mut hits, p, n16, &steps, || gen.rng.unit());
            let swing = if gen.compound {
                0.0
            } else {
                p.swing.min(100) as f64 / 100.0
            };
            for h in hits {
                let delay = match h.step % 4 {
                    2 => swing / 6.0,
                    1 | 3 => swing / 12.0,
                    _ => 0.0,
                };
                let behind = match h.pitch {
                    drums::SNARE | drums::ELECTRIC_SNARE => lay_back,
                    _ => 0.0,
                };
                let at = start + h.step as f64 * 0.25 + delay + behind;
                let end = (start + bar.beats).max(at);
                out.push(Note {
                    start: at as f32,
                    len: (h.len as f64).min(end - at).max(0.02) as f32,
                    pitch: h.pitch,
                    vel: h.vel.round().clamp(1.0, 127.0) as u8,
                    ..Default::default()
                });
            }
        }
        start += bar.beats;
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
    out
}

/// The hits of one bar.
struct BarGen<'a> {
    p: &'a DrummerParams,
    index: usize,
    rng: Rng,
    n16: usize,
    /// Groups of three eighths (6/8, 9/8, 12/8) rather than beats of four sixteenths.
    compound: bool,
    complexity: f32,
    loudness: f32,
    /// The velocity of an ordinary hit.
    vel: f32,
    hits: Vec<Hit>,
}

impl<'a> BarGen<'a> {
    fn new(p: &'a DrummerParams, index: usize, bar: &BarSpec, n16: usize) -> Self {
        let seed = p.seed
            ^ (index as u32 + 1).wrapping_mul(0x9e37_79b1)
            ^ (p.style as u32 + 1).wrapping_mul(0x85eb_ca6b);
        let loudness = p.loudness.min(100) as f32 / 100.0;
        Self {
            p,
            index,
            rng: Rng::new(seed),
            n16,
            compound: bar.den == 8 && bar.num >= 6 && bar.num.is_multiple_of(3),
            complexity: p.complexity.min(100) as f32 / 100.0,
            loudness,
            vel: 30.0 + loudness * 90.0,
            hits: Vec::new(),
        }
    }

    /// Adds a hit at `step` sixteenths into the bar, if the kit piece is on.
    fn hit(&mut self, step: usize, pitch: u8, vel: f32, len: f32) {
        // The draw is made whether the piece is on or not, so turning one off leaves the
        // rest of the performance as it was.
        let spread = 2.0 + 6.0 * self.complexity;
        let jitter = (self.rng.unit() * 2.0 - 1.0) * spread;
        if step >= self.n16 || self.p.parts & part_of(pitch) == 0 {
            return;
        }
        self.hits.push(Hit {
            step,
            pitch,
            vel: (vel + jitter).clamp(1.0, 127.0),
            len,
        });
    }

    /// The steps the kick and the snare play on in this bar.
    fn backbeat(&self) -> (Vec<usize>, Vec<usize>) {
        let n = self.n16;
        if self.compound {
            // A kick, then a snare, a group of three eighths each.
            let groups = (n / 6).max(1);
            let kicks = (0..groups).filter(|g| g % 2 == 0).map(|g| g * 6).collect();
            let snares = (0..groups).filter(|g| g % 2 == 1).map(|g| g * 6).collect();
            return (kicks, snares);
        }
        match n {
            0..=7 => (vec![0], vec![]),
            8 => (vec![0], vec![4]),
            12 => (vec![0], vec![4, 8]),
            16 => (vec![0, 8], vec![4, 12]),
            _ if n.is_multiple_of(4) => {
                // Kick on the odd-numbered beats, snare on the even ones.
                let beats = n / 4;
                (
                    (0..beats).filter(|b| b % 2 == 0).map(|b| b * 4).collect(),
                    (0..beats).filter(|b| b % 2 == 1).map(|b| b * 4).collect(),
                )
            }
            // 5/8, 7/8: a kick on the first eighth, a snare about halfway.
            _ => (vec![0], vec![(n / 2) & !1]),
        }
    }

    fn play(&mut self) -> Vec<Hit> {
        use DrumStyle::*;
        match self.p.style {
            Rock => self.rock(false),
            Pop => self.rock(true),
            Funk => self.funk(),
            Jazz => self.jazz(),
            HipHop => self.hip_hop(),
            Electronic => self.electronic(),
        }
        self.cymbal_and_fill();
        std::mem::take(&mut self.hits)
    }

    /// The chance of an added hit at `step`: off-beats easily, the other sixteenths less.
    fn extra_chance(&self, step: usize) -> f32 {
        if step % 4 == 2 {
            ((self.complexity - 0.15).max(0.0) * 0.9).min(0.8)
        } else {
            ((self.complexity - 0.5).max(0.0) * 0.6).min(0.3)
        }
    }

    fn rock(&mut self, pop: bool) {
        use drums::*;
        let (c, l, v, n) = (self.complexity, self.loudness, self.vel, self.n16);
        let (kicks, snares) = self.backbeat();
        // Hi-hat: quarters when simple, eighths, then sixteenths when busy; the ride at full
        // volume; the last eighth of the bar open when it is busy enough.
        let unit = if self.compound {
            2
        } else if c < 0.2 {
            4
        } else if c < 0.62 {
            2
        } else {
            1
        };
        let beat = if self.compound { 6 } else { 4 };
        for step in (0..n).step_by(unit) {
            let strong = step % beat == 0;
            let accent = if strong { 1.0 } else { 0.72 };
            let sixteenth = step % 2 == 1;
            let (pitch, len) = if l >= 0.8 && !self.compound {
                (RIDE, 0.5)
            } else if c >= 0.4 && step + 2 == n && !self.compound {
                (OPEN_HAT, 0.4)
            } else {
                (CLOSED_HAT, 0.15)
            };
            let vel = v * 0.72 * accent * if sixteenth { 0.7 } else { 1.0 };
            self.hit(step, pitch, vel, len);
        }
        let kick_scale = if pop { 0.5 } else { 1.0 };
        for &k in &kicks {
            self.hit(k, KICK, v + 4.0, 0.25);
        }
        if !self.compound {
            for step in [6, 10, 14, 3, 7, 11, 13] {
                let free = !kicks.contains(&step) && !snares.contains(&step);
                let chance = self.extra_chance(step) * kick_scale;
                if free && self.rng.chance(chance) {
                    self.hit(step, KICK, v * 0.92, 0.25);
                }
            }
        }
        let snare = if pop && l < 0.3 {
            ELECTRIC_SNARE
        } else {
            SNARE
        };
        for &s in &snares {
            self.hit(s, snare, v * 1.08 + 4.0, 0.25);
            if pop && l >= 0.6 {
                self.hit(s, CLAP, v * 0.6, 0.2);
            }
        }
        if c >= 0.5 && !self.compound {
            for step in [3, 7, 11, 15] {
                if self.rng.chance((c - 0.4) * 0.6) {
                    self.hit(step, SNARE, v * 0.28, 0.12);
                }
            }
        }
    }

    fn funk(&mut self) {
        use drums::*;
        let (c, v, n) = (self.complexity, self.vel, self.n16);
        let (kicks, snares) = self.backbeat();
        let unit = if c < 0.35 || self.compound { 2 } else { 1 };
        let accent = |step: usize| match step % 4 {
            0 => 1.0,
            2 => 0.75,
            _ => 0.45,
        };
        for step in (0..n).step_by(unit) {
            let open = step + 2 == n && self.rng.chance(0.5);
            let (pitch, len) = if open {
                (OPEN_HAT, 0.4)
            } else {
                (CLOSED_HAT, 0.12)
            };
            self.hit(step, pitch, v * 0.7 * accent(step), len);
        }
        for &k in &kicks {
            self.hit(k, KICK, v + 4.0, 0.25);
        }
        if !self.compound {
            for step in [3, 6, 10, 13, 8] {
                let free = !kicks.contains(&step) && !snares.contains(&step);
                if free && self.rng.chance(0.2 + c * 0.4) {
                    self.hit(step, KICK, v * 0.9, 0.25);
                }
            }
        }
        for &s in &snares {
            self.hit(s, SNARE, v * 1.1 + 4.0, 0.25);
        }
        for step in [1, 7, 9, 11, 15] {
            if !snares.contains(&step) && self.rng.chance(0.3 + c * 0.45) {
                self.hit(step, SNARE, v * 0.27, 0.1);
            }
        }
    }

    fn jazz(&mut self) {
        use drums::*;
        let (c, v, n) = (self.complexity, self.vel, self.n16);
        let beat = if self.compound { 6 } else { 4 };
        let beats = (n / beat).max(1);
        for b in 0..beats {
            let step = b * beat;
            // The ride keeps time on every beat and skips on the off-beat of the back beats.
            self.hit(step, RIDE, v * if b % 2 == 0 { 0.74 } else { 0.66 }, 0.5);
            if b % 2 == 1 {
                self.hit(step + beat / 2 + beat % 2, RIDE, v * 0.5, 0.4);
                self.hit(step, PEDAL_HAT, v * 0.55, 0.2);
            }
            if c >= 0.7 && b % 2 == 0 {
                self.hit(step + beat / 2 + beat % 2, RIDE, v * 0.42, 0.4);
            }
        }
        // The bass drum feathers the beat softly, then only now and then as it gets busier.
        if c < 0.5 {
            for b in 0..beats {
                self.hit(b * beat, KICK, v * 0.28, 0.2);
            }
        } else {
            self.hit(0, KICK, v * 0.45, 0.2);
            if n > 8 {
                self.hit(8, KICK, v * 0.4, 0.2);
            }
            for step in [6, 10, 14] {
                if self.rng.chance(c * 0.3) {
                    self.hit(step, KICK, v * 0.62, 0.2);
                }
            }
        }
        // Comping on the snare, in places the ride does not play.
        for step in [2, 6, 7, 10, 11, 14] {
            if self.rng.chance(c * 0.3) {
                self.hit(step, SNARE, v * 0.5, 0.15);
            }
        }
    }

    fn hip_hop(&mut self) {
        use drums::*;
        let (c, v, n) = (self.complexity, self.vel, self.n16);
        let (mut kicks, snares) = self.backbeat();
        if !self.compound && n >= 12 {
            kicks.push(10);
        }
        if !self.compound && c >= 0.4 && self.rng.chance(0.6) {
            kicks.push(7);
        }
        if !self.compound && c >= 0.7 && self.rng.chance(0.5) {
            kicks.push(13);
        }
        for &k in &kicks {
            self.hit(k, KICK, v + 6.0, 0.3);
        }
        for &s in &snares {
            self.hit(s, SNARE, v * 1.1 + 6.0, 0.25);
            self.hit(s, CLAP, v * 0.5, 0.2);
        }
        let unit = if c < 0.6 { 2 } else { 1 };
        for step in (0..n).step_by(unit) {
            if unit == 1 && step % 2 == 1 && self.rng.chance(0.4) {
                continue;
            }
            let vel = v * 0.62 * if step % 4 == 0 { 1.0 } else { 0.72 };
            self.hit(step, CLOSED_HAT, vel, 0.15);
        }
        if n >= 16 && self.rng.chance(0.5) {
            self.hit(14, OPEN_HAT, v * 0.6, 0.4);
        }
    }

    fn electronic(&mut self) {
        use drums::*;
        let (c, v, n) = (self.complexity, self.vel, self.n16);
        let (_, snares) = self.backbeat();
        let beat = if self.compound { 6 } else { 4 };
        // Four on the floor.
        for step in (0..n).step_by(beat) {
            self.hit(step, KICK, v + 6.0, 0.3);
        }
        for &s in &snares {
            self.hit(s, CLAP, v * 1.05, 0.2);
            self.hit(s, SNARE, v * 0.45, 0.15);
        }
        // Closed hats on the off-beat, the last one open; sixteenths in between when busy.
        for step in (0..n).filter(|s| s % beat == beat / 2 + beat % 2) {
            let open = c >= 0.3 && step + 2 == n;
            let (pitch, len) = if open {
                (OPEN_HAT, 0.4)
            } else {
                (CLOSED_HAT, 0.12)
            };
            self.hit(step, pitch, v * 0.68, len);
        }
        if c >= 0.6 {
            for step in (1..n).step_by(2) {
                if self.rng.chance(0.7) {
                    self.hit(step, CLOSED_HAT, v * 0.3, 0.08);
                }
            }
        }
        if c >= 0.5 {
            for step in (3..n).step_by(4) {
                if self.rng.chance((c - 0.4) * 0.8) {
                    self.hit(step, TAMBOURINE, v * 0.35, 0.1);
                }
            }
            for step in [5, 11] {
                if self.rng.chance(0.12) {
                    self.hit(step, COWBELL, v * 0.4, 0.15);
                }
            }
        }
    }

    /// A crash on the first bar of every four (when it is loud and busy enough), and now and
    /// then a fill in the last beat or two of the fourth bar.
    fn cymbal_and_fill(&mut self) {
        use drums::*;
        let (c, l, v, n) = (self.complexity, self.loudness, self.vel, self.n16);
        let jazz = self.p.style == DrumStyle::Jazz;
        if self.index.is_multiple_of(4) && l >= 0.45 && c >= 0.2 && !jazz {
            self.hit(0, CRASH, v * 1.05 + 6.0, 1.0);
        }
        let fills = self.p.fills.min(100) as f32 / 100.0;
        if self.index % 4 != 3 || n < 8 || !self.rng.chance(fills) {
            return;
        }
        let len = if c < 0.5 { 4 } else { 8 }.min(n / 2);
        let from = n - len;
        self.hits.retain(|h| h.step < from || h.pitch == CRASH);
        // A kick opens it, then sixteenths down the toms; without toms, all on the snare.
        self.hit(from, KICK, v, 0.25);
        let run = [SNARE, TOM_HIGH, TOM_MID_HIGH, TOM_MID, TOM_LOW, TOM_FLOOR];
        for k in 0..len {
            let pitch = run[k * run.len() / len];
            let pitch = if self.p.parts & parts::TOMS == 0 {
                SNARE
            } else {
                pitch
            };
            let swell = 0.7 + 0.35 * k as f32 / (len - 1).max(1) as f32;
            self.hit(from + k, pitch, v * swell, 0.2);
        }
    }
}

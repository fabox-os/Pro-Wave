//! Pattern regions and Drummer regions (Logic Pro: Step Sequencer pattern regions and Drummer
//! regions). Neither holds notes of its own: each is a few settings that make the notes, so a
//! region is as long as it is dragged and the notes follow. The notes are kept in the region as
//! for any MIDI region (the engine plays them like the rest), and made again whenever the
//! settings or the length of the region change.
//!
//! - A **pattern** is a grid of steps, one row to a pitch, that loops over the region.
//! - A **drummer** plays a drum kit in a style, more or less busy and loud, and fills the end
//!   of every fourth bar now and then. The same settings always give the same notes.

mod drummer;
mod playback;
mod row_options;
pub use drummer::*;
pub use row_options::{RowOptions, MAX_OCTAVE};

/// Most notes a pattern makes for one region (a very long region of fast steps stops here).
pub const MAX_PATTERN_NOTES: usize = 250_000;
/// Most steps a pattern can have, and most rows.
pub const MAX_STEPS: usize = 64;
pub const MAX_ROWS: usize = 16;
/// Velocity a new step gets.
pub const DEFAULT_VELOCITY: u8 = 100;

/// General MIDI drum pitches the engine's drum kit plays (see `synth::kit_voice`).
pub mod drums {
    pub const KICK: u8 = 36;
    pub const SNARE: u8 = 38;
    pub const CLAP: u8 = 39;
    pub const ELECTRIC_SNARE: u8 = 40;
    pub const TOM_FLOOR_LOW: u8 = 41;
    pub const CLOSED_HAT: u8 = 42;
    pub const TOM_FLOOR: u8 = 43;
    pub const PEDAL_HAT: u8 = 44;
    pub const TOM_LOW: u8 = 45;
    pub const OPEN_HAT: u8 = 46;
    pub const TOM_MID: u8 = 47;
    pub const TOM_MID_HIGH: u8 = 48;
    pub const CRASH: u8 = 49;
    pub const TOM_HIGH: u8 = 50;
    pub const RIDE: u8 = 51;
    pub const TAMBOURINE: u8 = 54;
    pub const COWBELL: u8 = 56;
}

// ------------------------------------------------------------------------- pattern

/// How long one step of a pattern is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepRate {
    Quarter,
    Eighth,
    Sixteenth,
    ThirtySecond,
    EighthTriplet,
    SixteenthTriplet,
}

impl StepRate {
    pub const ALL: [StepRate; 6] = [
        Self::Quarter,
        Self::Eighth,
        Self::Sixteenth,
        Self::ThirtySecond,
        Self::EighthTriplet,
        Self::SixteenthTriplet,
    ];

    /// The step in quarter notes.
    pub fn beats(self) -> f64 {
        match self {
            Self::Quarter => 1.0,
            Self::Eighth => 0.5,
            Self::Sixteenth => 0.25,
            Self::ThirtySecond => 0.125,
            Self::EighthTriplet => 1.0 / 3.0,
            Self::SixteenthTriplet => 1.0 / 6.0,
        }
    }

    /// How it is written in the project file and shown.
    pub fn name(self) -> &'static str {
        match self {
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
            Self::Sixteenth => "1/16",
            Self::ThirtySecond => "1/32",
            Self::EighthTriplet => "1/8T",
            Self::SixteenthTriplet => "1/16T",
        }
    }

    pub fn from_name(name: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|r| r.name() == name)
            .unwrap_or(Self::Sixteenth)
    }

    /// Steps in a quarter note, for drawing beat lines (3 and 6 for the triplets).
    pub fn per_beat(self) -> usize {
        (1.0 / self.beats()).round() as usize
    }
}

/// The order the steps of a pattern play in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
    /// Forward, then back (the end steps play once).
    PingPong,
    /// Any step, any time (the same ones every time for the same seed).
    Random,
    /// Every step once in each pass, in a new order each time.
    Shuffle,
    /// Forward then back, the end steps playing twice.
    Pendulum,
    /// One step on or back at a time.
    Wander,
}

impl Direction {
    pub const ALL: [Direction; 7] = [
        Self::Forward,
        Self::Backward,
        Self::PingPong,
        Self::Random,
        Self::Shuffle,
        Self::Pendulum,
        Self::Wander,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Forward => "forward",
            Self::Backward => "backward",
            Self::PingPong => "ping_pong",
            Self::Random => "random",
            Self::Shuffle => "shuffle",
            Self::Pendulum => "pendulum",
            Self::Wander => "wander",
        }
    }

    pub fn from_name(name: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|d| d.name() == name)
            .unwrap_or(Self::Forward)
    }
}

/// Most times a step can repeat within itself.
pub const MAX_REPEAT: u8 = 8;

/// One row of a pattern: a pitch and, for each step, its velocity (0 = the step is off), the
/// chance it plays (percent), whether it is tied to the step before and how many times it
/// repeats. The lists always hold [`MAX_STEPS`] values; only the first `steps` of the pattern
/// play.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternRow {
    pub pitch: u8,
    pub steps: Vec<u8>,
    pub chance: Vec<u8>,
    /// A step that is on and tied carries on the note of the step before it (when that is
    /// on) instead of starting its own.
    pub tie: Vec<bool>,
    pub repeat: Vec<u8>,
    pub opts: RowOptions,
}

impl PatternRow {
    pub fn new(pitch: u8) -> Self {
        Self {
            pitch,
            steps: vec![0; MAX_STEPS],
            chance: vec![100; MAX_STEPS],
            tie: vec![false; MAX_STEPS],
            repeat: vec![1; MAX_STEPS],
            opts: RowOptions::default(),
        }
    }

    /// Moves the steps and their values one along, round the end of a pattern of `steps`.
    pub fn rotate(&mut self, steps: usize, right: bool) {
        let steps = steps.clamp(1, MAX_STEPS);
        if right {
            self.steps[..steps].rotate_right(1);
            self.chance[..steps].rotate_right(1);
            self.tie[..steps].rotate_right(1);
            self.repeat[..steps].rotate_right(1);
        } else {
            self.steps[..steps].rotate_left(1);
            self.chance[..steps].rotate_left(1);
            self.tie[..steps].rotate_left(1);
            self.repeat[..steps].rotate_left(1);
        }
        self.opts.rotate(steps, right);
    }

    /// Puts every list at full length and every value in range.
    fn tidy(&mut self) {
        self.pitch = self.pitch.min(127);
        self.steps.resize(MAX_STEPS, 0);
        self.chance.resize(MAX_STEPS, 100);
        self.tie.resize(MAX_STEPS, false);
        self.repeat.resize(MAX_STEPS, 1);
        for v in &mut self.steps {
            *v = (*v).min(127);
        }
        for v in &mut self.chance {
            *v = (*v).min(100);
        }
        for v in &mut self.repeat {
            *v = (*v).clamp(1, MAX_REPEAT);
        }
        self.opts.tidy();
    }

    fn with_hits(pitch: u8, hits: impl IntoIterator<Item = usize>, vel: u8) -> Self {
        let mut row = Self::new(pitch);
        for k in hits {
            row.steps[k] = vel;
        }
        row
    }
}

/// The settings of a Pattern region.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternParams {
    /// Steps in one run of the pattern (1-64); it loops over the region.
    pub steps: usize,
    pub rate: StepRate,
    /// How far every second step is pushed back, as a fraction of a step (0 - 0.5).
    pub swing: f32,
    /// How long a note lasts, as a fraction of a step (0.05 - 1).
    pub gate: f32,
    /// From the top of the editor down.
    pub rows: Vec<PatternRow>,
    pub direction: Direction,
    /// Makes the chances and the random order come out the same every time.
    pub seed: u32,
    /// Mono mode: at most one row is on in each step.
    pub mono: bool,
}

impl PatternParams {
    /// A drum pattern: a kick, snare and hi-hat beat on a kit's rows.
    pub fn drums() -> Self {
        use drums::*;
        let rows = vec![
            PatternRow::new(CRASH),
            PatternRow::new(OPEN_HAT),
            PatternRow::with_hits(CLOSED_HAT, (0..16).step_by(2), 80),
            PatternRow::new(TOM_LOW),
            PatternRow::new(CLAP),
            PatternRow::with_hits(SNARE, [4, 12], DEFAULT_VELOCITY),
            PatternRow::with_hits(KICK, [0, 8, 10], 110),
        ];
        Self {
            steps: 16,
            rate: StepRate::Sixteenth,
            swing: 0.0,
            gate: 0.9,
            rows,
            direction: Direction::Forward,
            seed: 1,
            mono: false,
        }
    }

    /// An empty pattern for a melodic instrument: eight rows of a C minor pentatonic scale.
    pub fn melodic() -> Self {
        let rows = [72, 70, 67, 65, 63, 60, 58, 55]
            .into_iter()
            .map(PatternRow::new)
            .collect();
        Self {
            steps: 16,
            rate: StepRate::Sixteenth,
            swing: 0.0,
            gate: 0.9,
            rows,
            direction: Direction::Forward,
            seed: 1,
            mono: false,
        }
    }

    /// Puts every setting in range and every row at full length.
    /// The pattern a new region starts with when the project has no default template.
    pub fn factory(drums: bool) -> Self {
        if drums {
            Self::drums()
        } else {
            Self::melodic()
        }
    }

    /// The rows and settings without any steps: what a pattern template keeps.
    pub fn template(&self) -> Self {
        let mut t = self.clone();
        for row in &mut t.rows {
            let mut blank = PatternRow::new(row.pitch);
            blank.opts = RowOptions {
                gate: Vec::new(),
                note: Vec::new(),
                octave: Vec::new(),
                skip: Vec::new(),
                ..row.opts.clone()
            };
            *row = blank;
        }
        t
    }

    pub fn tidy(&mut self) {
        self.steps = self.steps.clamp(1, MAX_STEPS);
        self.swing = if self.swing.is_finite() {
            self.swing.clamp(0.0, 0.5)
        } else {
            0.0
        };
        self.gate = if self.gate.is_finite() {
            self.gate.clamp(0.05, 1.0)
        } else {
            0.9
        };
        self.rows.truncate(MAX_ROWS);
        for row in &mut self.rows {
            row.tidy();
        }
    }
}

/// A small random number generator that gives the same numbers for the same seed everywhere.
struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Self {
        // Close seeds must give unrelated numbers: mix the bits first.
        let mut s = seed;
        s ^= s >> 16;
        s = s.wrapping_mul(0x85eb_ca6b);
        s ^= s >> 13;
        s = s.wrapping_mul(0xc2b2_ae35);
        s ^= s >> 16;
        let mut r = Self(if s == 0 { 0x9e37_79b9 } else { s });
        r.next();
        r
    }

    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// A number from 0 up to (not including) 1.
    fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }

    fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Note;

    fn four_four(bars: usize) -> Vec<BarSpec> {
        vec![
            BarSpec {
                beats: 4.0,
                num: 4,
                den: 4
            };
            bars
        ]
    }

    #[test]
    fn a_pattern_loops_over_the_region_and_stops_at_its_end() {
        let mut p = PatternParams::drums();
        p.steps = 16;
        let notes = p.notes(8.0);
        // Kick on steps 0, 8 and 10 of each of the two bars.
        let kicks: Vec<f32> = notes
            .iter()
            .filter(|n| n.pitch == drums::KICK)
            .map(|n| n.start)
            .collect();
        assert_eq!(kicks, [0.0, 2.0, 2.5, 4.0, 6.0, 6.5]);
        assert!(notes.iter().all(|n| n.start >= 0.0 && n.start < 8.0));
        // A shorter region cuts the pattern off, and the last note is shortened to fit.
        let cut = p.notes(2.1);
        assert!(cut.iter().all(|n| n.start < 2.1));
        assert!(cut.iter().all(|n| n.start + n.len <= 2.1 + 1e-6));
        assert!(p.notes(0.0).is_empty());
    }

    #[test]
    fn steps_rate_gate_and_swing_shape_the_notes() {
        let mut p = PatternParams::melodic();
        p.rows[0].steps[0] = 90;
        p.rows[0].steps[1] = 70;
        p.steps = 3;
        p.rate = StepRate::Eighth;
        p.gate = 0.5;
        let notes = p.notes(3.0);
        // Three steps of an eighth, then the pattern starts again: steps 0 and 1 are on.
        let starts: Vec<f32> = notes.iter().map(|n| n.start).collect();
        assert_eq!(starts, [0.0, 0.5, 1.5, 2.0]);
        assert!(notes.iter().all(|n| (n.len - 0.25).abs() < 1e-6));
        assert_eq!(notes[1].vel, 70);
        // Swing pushes every second step back by a part of a step.
        p.swing = 0.5;
        let swung = p.notes(3.0);
        assert_eq!(swung[1].start, 0.5 + 0.25);
        assert_eq!(swung[0].start, 0.0);
        // Triplets: three steps to a quarter note.
        p.rate = StepRate::EighthTriplet;
        p.swing = 0.0;
        p.steps = 3;
        let t = p.notes(1.0);
        assert_eq!(t.len(), 2);
        assert!((t[1].start - 1.0 / 3.0).abs() < 1e-6);
        assert_eq!(StepRate::EighthTriplet.per_beat(), 3);
        assert_eq!(StepRate::Sixteenth.per_beat(), 4);
    }

    /// A pattern with one row of the given velocities (0 = off), 1/4 notes, gate 1.
    fn line(steps: &[u8]) -> PatternParams {
        let mut p = PatternParams::melodic();
        p.rows.truncate(1);
        p.rows[0].steps[..steps.len()].copy_from_slice(steps);
        p.steps = steps.len();
        p.rate = StepRate::Quarter;
        p.gate = 1.0;
        p
    }

    #[test]
    fn tied_steps_make_one_longer_note() {
        let mut p = line(&[100, 100, 100, 0]);
        p.rows[0].tie[1] = true;
        p.rows[0].tie[2] = true;
        let notes = p.notes(4.0);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert_eq!((notes[0].start, notes[0].len), (0.0, 3.0));
        // A tie after a step that is off starts a note of its own, and a tie on a step that
        // is off does nothing.
        let mut q = line(&[0, 100, 0, 100]);
        q.rows[0].tie[1] = true;
        q.rows[0].tie[2] = true;
        assert_eq!(q.notes(4.0).len(), 2);
        // The note is cut off at the end of the region, and ties carry over the loop.
        let mut r = line(&[100, 100]);
        r.rows[0].tie[0] = true;
        r.rows[0].tie[1] = true;
        let notes = r.notes(5.0);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].len, 5.0);
    }

    #[test]
    fn a_repeating_step_plays_several_quieter_notes_in_its_time() {
        let mut p = line(&[100, 0]);
        p.rows[0].repeat[0] = 4;
        let notes = p.notes(2.0);
        let starts: Vec<f32> = notes.iter().map(|n| n.start).collect();
        assert_eq!(starts, [0.0, 0.25, 0.5, 0.75]);
        assert!(notes.windows(2).all(|w| w[1].vel < w[0].vel));
        assert!(notes.iter().all(|n| n.len <= 0.25));
        // Tied, a step does not repeat.
        let mut q = line(&[100, 100]);
        q.rows[0].repeat[0] = 4;
        q.rows[0].tie[1] = true;
        assert_eq!(q.notes(2.0).len(), 1);
    }

    #[test]
    fn chance_plays_a_step_some_of_the_time_and_the_same_way_every_time() {
        let mut p = line(&[100]);
        p.steps = 1;
        p.rows[0].chance[0] = 50;
        let a = p.notes(400.0);
        assert!(a.len() > 150 && a.len() < 250, "{} of 400", a.len());
        assert_eq!(a, p.notes(400.0));
        p.seed = 7;
        assert_ne!(a, p.notes(400.0), "another seed, other steps");
        p.rows[0].chance[0] = 0;
        assert!(p.notes(40.0).is_empty());
        p.rows[0].chance[0] = 100;
        assert_eq!(p.notes(40.0).len(), 40);
    }

    #[test]
    fn the_direction_sets_the_order_of_the_steps() {
        let mut p = line(&[10, 20, 30, 40]);
        let order = |p: &PatternParams| (0..10).map(|k| p.index_at(k)).collect::<Vec<_>>();
        assert_eq!(order(&p), [0, 1, 2, 3, 0, 1, 2, 3, 0, 1]);
        p.direction = Direction::Backward;
        assert_eq!(order(&p), [3, 2, 1, 0, 3, 2, 1, 0, 3, 2]);
        p.direction = Direction::PingPong;
        assert_eq!(order(&p), [0, 1, 2, 3, 2, 1, 0, 1, 2, 3]);
        p.direction = Direction::Random;
        let r = order(&p);
        assert_eq!(r, order(&p));
        assert!(r.iter().all(|i| *i < 4) && r.iter().any(|i| *i != r[0]));
        // The notes follow it: backward starts on the last step.
        p.direction = Direction::Backward;
        assert_eq!(p.notes(1.0)[0].vel, 40);
        // One step, ping-pong: no division by nothing.
        let mut one = line(&[100]);
        one.direction = Direction::PingPong;
        assert_eq!(one.notes(3.0).len(), 3);
        for d in Direction::ALL {
            assert_eq!(Direction::from_name(d.name()), d);
        }
    }

    #[test]
    fn a_pattern_repairs_what_a_file_may_hold() {
        let mut p = PatternParams::drums();
        p.steps = 500;
        p.swing = f32::NAN;
        p.gate = 9.0;
        p.rows.extend((0..30).map(PatternRow::new));
        p.rows[0].steps = vec![200; 3];
        p.rows[0].chance = vec![250; 3];
        p.rows[0].repeat = vec![99, 0];
        p.rows[0].pitch = 250;
        p.tidy();
        assert_eq!((p.steps, p.swing, p.gate), (MAX_STEPS, 0.0, 1.0));
        assert_eq!(p.rows.len(), MAX_ROWS);
        assert!(p.rows.iter().all(|r| r.steps.len() == MAX_STEPS));
        assert_eq!(p.rows[0].pitch, 127);
        assert_eq!(p.rows[0].steps[0], 127);
        assert_eq!(p.step_at(0.0), 0);
        assert_eq!(p.step_at(1.0), 4 % MAX_STEPS);
        for rate in StepRate::ALL {
            assert_eq!(StepRate::from_name(rate.name()), rate);
        }
    }

    #[test]
    fn the_drummer_is_the_same_every_time_and_a_new_seed_is_another_take() {
        let bars = four_four(8);
        let p = DrummerParams::new(DrumStyle::Rock);
        let a = drummer_notes(&p, &bars, &[]);
        assert_eq!(a, drummer_notes(&p, &bars, &[]));
        let other = DrummerParams {
            seed: 2,
            ..p.clone()
        };
        assert_ne!(a, drummer_notes(&other, &bars, &[]));
        // The first bars do not change when the region grows.
        let longer = drummer_notes(&p, &four_four(12), &[]);
        let first: Vec<&Note> = a.iter().filter(|n| n.start < 12.0).collect();
        let again: Vec<&Note> = longer.iter().filter(|n| n.start < 12.0).collect();
        assert_eq!(first, again);
    }

    #[test]
    fn every_style_keeps_time_in_four_four() {
        for style in DrumStyle::ALL {
            let mut p = DrummerParams::new(style);
            p.fills = 0;
            let notes = drummer_notes(&p, &four_four(4), &[]);
            assert!(!notes.is_empty(), "{style:?}");
            assert!(notes.iter().all(|n| n.start >= 0.0 && n.start < 16.0));
            assert!(notes.iter().all(|n| n.len > 0.0 && n.vel >= 1));
            if style != DrumStyle::Jazz {
                // A kick on the first beat of every bar.
                for bar in 0..4 {
                    let at = bar as f32 * 4.0;
                    assert!(
                        notes
                            .iter()
                            .any(|n| n.pitch == drums::KICK && (n.start - at).abs() < 0.2),
                        "{style:?} bar {bar}"
                    );
                }
            }
            if matches!(style, DrumStyle::Rock | DrumStyle::Pop | DrumStyle::Funk) {
                // And the snare on beats 2 and 4.
                for bar in 0..4 {
                    for beat in [1.0f32, 3.0] {
                        let at = bar as f32 * 4.0 + beat;
                        assert!(
                            notes.iter().any(|n| matches!(n.pitch, 38 | 40)
                                && (n.start - at).abs() < 0.2
                                && n.vel > 50),
                            "{style:?} bar {bar} beat {beat}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn complexity_adds_hits_and_loudness_adds_velocity() {
        let bars = four_four(4);
        let make = |c: u8, l: u8| {
            let mut p = DrummerParams::new(DrumStyle::Rock);
            p.fills = 0;
            p.complexity = c;
            p.loudness = l;
            drummer_notes(&p, &bars, &[])
        };
        let hats = |notes: &[Note]| {
            notes
                .iter()
                .filter(|n| part_of(n.pitch) == parts::HIHAT || n.pitch == drums::RIDE)
                .count()
        };
        assert!(hats(&make(100, 50)) > hats(&make(50, 50)));
        assert!(hats(&make(50, 50)) > hats(&make(0, 50)));
        assert!(make(100, 50).len() > make(0, 50).len());
        let mean =
            |notes: &[Note]| notes.iter().map(|n| n.vel as f32).sum::<f32>() / notes.len() as f32;
        assert!(mean(&make(50, 100)) > mean(&make(50, 50)) + 15.0);
        assert!(mean(&make(50, 50)) > mean(&make(50, 0)) + 15.0);
    }

    #[test]
    fn kit_pieces_can_be_turned_off() {
        let bars = four_four(4);
        let mut p = DrummerParams::new(DrumStyle::Funk);
        p.complexity = 100;
        p.fills = 100;
        let all = drummer_notes(&p, &bars, &[]);
        for piece in parts::LIST {
            p.parts = parts::ALL & !piece;
            let some = drummer_notes(&p, &bars, &[]);
            assert!(some.iter().all(|n| part_of(n.pitch) != piece), "{piece}");
            // Taking a piece out leaves the rest as it was (the fill's toms become snare hits).
            assert!(some.len() <= all.len(), "{piece}");
            let kept: Vec<&Note> = all.iter().filter(|n| part_of(n.pitch) != piece).collect();
            if piece != parts::TOMS {
                let rest: Vec<&Note> = some.iter().collect();
                assert_eq!(kept, rest, "{piece}");
            }
        }
        p.parts = 0;
        assert!(drummer_notes(&p, &bars, &[]).is_empty());
    }

    #[test]
    fn fills_close_every_fourth_bar_when_asked_for() {
        let bars = four_four(8);
        let mut p = DrummerParams::new(DrumStyle::Rock);
        let tom_notes = |p: &DrummerParams| {
            drummer_notes(p, &bars, &[])
                .into_iter()
                .filter(|n| part_of(n.pitch) == parts::TOMS)
                .collect::<Vec<_>>()
        };
        p.fills = 0;
        assert!(tom_notes(&p).is_empty());
        p.fills = 100;
        let toms = tom_notes(&p);
        assert!(!toms.is_empty());
        // Only in the fourth and eighth bar, in their last two beats at most.
        for n in &toms {
            let bar = (n.start / 4.0) as usize;
            assert!(bar == 3 || bar == 7, "a fill in bar {bar}");
            assert!(n.start % 4.0 >= 2.0);
        }
        // Without toms the fill is on the snare.
        p.parts = parts::ALL & !parts::TOMS;
        assert!(tom_notes(&p).is_empty());
    }

    #[test]
    fn other_signatures_get_a_beat_that_fits() {
        for (num, den) in [
            (3u8, 4u8),
            (2, 4),
            (5, 4),
            (6, 8),
            (7, 8),
            (9, 8),
            (12, 8),
            (5, 8),
            (1, 4),
            (7, 4),
        ] {
            let beats = num as f64 * 4.0 / den as f64;
            let bars = vec![BarSpec { beats, num, den }; 8];
            for style in DrumStyle::ALL {
                let mut p = DrummerParams::new(style);
                p.complexity = 100;
                p.fills = 100;
                p.swing = 100;
                let notes = drummer_notes(&p, &bars, &[]);
                assert!(!notes.is_empty(), "{num}/{den} {style:?}");
                for n in &notes {
                    let bar = (n.start as f64 / beats).floor();
                    let end = (bar + 1.0) * beats;
                    assert!(
                        (n.start as f64) < end - 1e-6 && (n.start + n.len) as f64 <= end + 1e-4,
                        "{num}/{den} {style:?}: note at {} len {} crosses the bar line {end}",
                        n.start,
                        n.len
                    );
                }
                // A kick or a ride starts every bar.
                for b in 0..8 {
                    let from = b as f64 * beats;
                    assert!(
                        notes.iter().any(|n| (n.start as f64) >= from
                            && (n.start as f64) < from + beats
                            && matches!(n.pitch, 36 | 51)),
                        "{num}/{den} {style:?} bar {b}"
                    );
                }
            }
        }
        // A bar too short to hold a sixteenth, and none at all.
        let p = DrummerParams::new(DrumStyle::Rock);
        assert!(drummer_notes(
            &p,
            &[BarSpec {
                beats: 0.01,
                num: 1,
                den: 4
            }],
            &[]
        )
        .is_empty());
        assert!(drummer_notes(&p, &[], &[]).is_empty());
    }

    #[test]
    fn swing_pushes_the_off_beats_back() {
        let bars = four_four(2);
        let mut p = DrummerParams::new(DrumStyle::Jazz);
        p.fills = 0;
        p.swing = 0;
        let straight = drummer_notes(&p, &bars, &[]);
        p.swing = 100;
        let swung = drummer_notes(&p, &bars, &[]);
        assert_eq!(straight.len(), swung.len());
        let off_beat = |notes: &[Note]| {
            notes
                .iter()
                .filter(|n| n.pitch == drums::RIDE && (n.start % 1.0) > 0.4)
                .map(|n| n.start % 1.0)
                .fold(f32::MAX, f32::min)
        };
        assert!((off_beat(&straight) - 0.5).abs() < 1e-6);
        assert!((off_beat(&swung) - (0.5 + 1.0 / 6.0)).abs() < 1e-5);
    }

    /// `cargo test -p prowave-app show_what_each_style_plays -- --ignored --nocapture`: the
    /// first two bars (and the fill bar) of every style as a grid of sixteenth steps.
    #[test]
    #[ignore = "prints, checks nothing"]
    fn show_what_each_style_plays() {
        let names = [
            (36, "kick "),
            (38, "snare"),
            (40, "e.snr"),
            (39, "clap "),
            (42, "hat  "),
            (44, "pedal"),
            (46, "open "),
            (51, "ride "),
            (49, "crash"),
            (50, "tom hi"),
            (47, "tom mi"),
            (45, "tom lo"),
            (43, "floor"),
            (54, "tamb "),
            (56, "cowbl"),
        ];
        for style in DrumStyle::ALL {
            for (complexity, loudness) in [(30u8, 40u8), (80, 85)] {
                let mut p = DrummerParams::new(style);
                p.complexity = complexity;
                p.loudness = loudness;
                p.fills = 100;
                let notes = drummer_notes(&p, &four_four(4), &[]);
                println!("\n{style:?} complexity {complexity} loudness {loudness}");
                for bar in [0usize, 3] {
                    println!("  bar {}", bar + 1);
                    for (pitch, name) in names {
                        let mut row = String::new();
                        let mut any = false;
                        for step in 0..16 {
                            let at = bar as f32 * 4.0 + step as f32 * 0.25;
                            let hit = notes
                                .iter()
                                .find(|n| n.pitch == pitch && (n.start - at).abs() < 0.2);
                            any |= hit.is_some();
                            row.push(match hit {
                                None => '.',
                                Some(n) if n.vel >= 90 => 'X',
                                Some(n) if n.vel >= 55 => 'x',
                                Some(_) => 'o',
                            });
                            if step % 4 == 3 {
                                row.push(' ');
                            }
                        }
                        if any {
                            println!("    {name:6} {row}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn style_names_round_trip() {
        for style in DrumStyle::ALL {
            assert_eq!(DrumStyle::from_name(style.name()), style);
        }
        assert_eq!(DrumStyle::from_name("polka"), DrumStyle::Rock);
        let mut p = DrummerParams {
            style: DrumStyle::Pop,
            complexity: 200,
            loudness: 200,
            swing: 200,
            fills: 200,
            parts: 255,
            seed: 0,
            drummer: 9,
            follow: None,
        };
        p.tidy();
        assert_eq!(
            (p.complexity, p.loudness, p.swing, p.fills, p.parts),
            (100, 100, 100, 100, 63)
        );
        // Seed 0 is allowed and gives a drummer like any other.
        assert!(!drummer_notes(&p, &four_four(2), &[]).is_empty());
    }

    #[test]
    fn a_huge_region_of_fast_steps_stops_at_the_limit() {
        let mut p = PatternParams::drums();
        p.rate = StepRate::ThirtySecond;
        for row in &mut p.rows {
            row.steps.fill(100);
        }
        let began = std::time::Instant::now();
        let notes = p.notes(1.0e9);
        assert!(
            notes.len() >= MAX_PATTERN_NOTES,
            "it went on until the limit"
        );
        assert!(notes.len() <= MAX_PATTERN_NOTES + p.rows.len() * 8);
        assert!(began.elapsed().as_secs() < 5);
    }
}

//! Groove templates: a short cycle of steps over the beat, each with a timing offset and a
//! velocity offset, put on the notes of a MIDI region (Piano Roll inspector, Groove).
//!
//! A template divides the beat into `steps_per_beat` steps (4 is sixteenths, 2 is eighths, 3 and
//! 6 are triplets) and says, for each step of its cycle, how far a note on that step moves, as a
//! fraction of the step (0.5 is half a step later, negative is earlier), and how much louder or
//! softer it is. A note belongs to the step nearest to its start, counted from the start of the
//! region; the cycle repeats every `steps.len()` steps, so a template of two steps swings
//! eighths and one of four accents the beats of a bar of sixteenths. Notes are moved from where
//! they are: a template does not put them on the grid first (Time Quantize does that), and
//! putting one on twice moves them twice.
//!
//! Pro Wave already swings in other places: Time Quantize's swing, the Swing MIDI effect, the
//! Channel Rack's feel, and the Groove Track, which copies the timing of another track on the
//! four sixteenths of a beat. None of them has a velocity for each step, or a cycle of another
//! length than four sixteenths; this does. The method of the prototype's `midi::groove`, with
//! the note's step found by rounding (it used the step the note's start falls in, so a note a
//! little ahead of the beat took the step before's offset).
use crate::i18n::tr;
use crate::model::Note;
use std::sync::OnceLock;

/// One step of a template's cycle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// Timing: a fraction of the step; 0.5 is half a step later.
    pub timing: f32,
    /// Velocity added (or taken away, below 0), in MIDI units.
    pub velocity: i32,
}

/// What a template is called in the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Name {
    /// Swing on eighths (`true`) or sixteenths, with the off-beat at this percent of its pair.
    Swing {
        eighths: bool,
        percent: u32,
    },
    AccentDownbeats,
    LaidBack,
}

/// A repeating groove cycle.
#[derive(Clone, Debug, PartialEq)]
pub struct Groove {
    pub name: Name,
    /// Steps in a beat: 4 is sixteenths.
    pub steps_per_beat: u32,
    pub steps: Vec<Step>,
}

impl Groove {
    /// The name as the menu shows it.
    pub fn label(&self) -> String {
        match self.name {
            Name::Swing { eighths, percent } => format!(
                "{} {} {percent}%",
                tr("Swing"),
                tr(if eighths { "1/8 Note" } else { "1/16 Note" })
            ),
            Name::AccentDownbeats => tr("Accent Downbeats").to_string(),
            Name::LaidBack => tr("Laid Back").to_string(),
        }
    }

    /// Swing: the off-beat of each pair of steps at `percent` of the way through the pair (50 is
    /// straight, 66.7 a triplet feel), on eighths or on sixteenths.
    pub fn swing(eighths: bool, percent: u32) -> Groove {
        let late = (percent.clamp(50, 90) as f32 - 50.0) / 50.0;
        Groove {
            name: Name::Swing { eighths, percent },
            steps_per_beat: if eighths { 2 } else { 4 },
            steps: vec![
                Step {
                    timing: 0.0,
                    velocity: 0,
                },
                Step {
                    timing: late,
                    velocity: 0,
                },
            ],
        }
    }

    /// Where `start` (quarter notes from the region's start) goes, and the velocity `vel` goes
    /// to. `strength` 0 to 1 takes the template's offsets by that much.
    fn place(&self, start: f32, vel: u8, strength: f32) -> (f32, u8) {
        let n = self.steps.len();
        if n == 0 || self.steps_per_beat == 0 {
            return (start, vel);
        }
        let step_beats = 1.0 / self.steps_per_beat as f32;
        let index = (start / step_beats).round() as i64;
        let s = self.steps[index.rem_euclid(n as i64) as usize];
        let moved = (start + s.timing * step_beats * strength).max(0.0);
        let louder = (f32::from(vel) + s.velocity as f32 * strength).round();
        (moved, louder.clamp(1.0, 127.0) as u8)
    }
}

/// The templates the Piano Roll offers.
pub fn presets() -> &'static [Groove] {
    static PRESETS: OnceLock<Vec<Groove>> = OnceLock::new();
    PRESETS.get_or_init(|| {
        let step = |timing: f32, velocity: i32| Step { timing, velocity };
        vec![
            Groove::swing(true, 58),
            Groove::swing(true, 66),
            Groove::swing(false, 58),
            Groove::swing(false, 66),
            // The beat louder than its sixteenths, and the off-beat sixteenth softest.
            Groove {
                name: Name::AccentDownbeats,
                steps_per_beat: 4,
                steps: vec![step(0.0, 10), step(0.0, -8), step(0.0, -2), step(0.0, -8)],
            },
            // The second and fourth sixteenths of the beat a little behind it.
            Groove {
                name: Name::LaidBack,
                steps_per_beat: 4,
                steps: vec![step(0.0, 0), step(0.15, 0), step(0.0, 0), step(0.15, 0)],
            },
        ]
    })
}

/// Puts `groove` on the notes `sel` points at (all of them when `sel` is empty), each moved and
/// made louder or softer as the step nearest to it says, `strength` (0 to 1) of the way.
pub fn apply(notes: &mut [Note], sel: &[usize], groove: &Groove, strength: f32) {
    let strength = strength.clamp(0.0, 1.0);
    let all: Vec<usize>;
    let sel = if sel.is_empty() {
        all = (0..notes.len()).collect();
        &all
    } else {
        sel
    };
    for &i in sel {
        if let Some(n) = notes.get_mut(i) {
            let (start, vel) = groove.place(n.start, n.vel, strength);
            n.start = start;
            n.vel = vel;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: f32, vel: u8) -> Note {
        Note {
            start,
            len: 0.1,
            pitch: 60,
            vel,
        }
    }

    #[test]
    fn eighth_swing_moves_the_off_beats_by_the_percent_of_the_pair() {
        // At 66 percent the off-beat is at 0.66 of the beat instead of 0.5.
        let mut notes = [
            note(0.0, 100),
            note(0.5, 100),
            note(1.0, 100),
            note(1.5, 100),
        ];
        apply(&mut notes, &[], &Groove::swing(true, 66), 1.0);
        let at: Vec<f32> = notes.iter().map(|n| n.start).collect();
        assert!((at[1] - 0.66).abs() < 1.0e-5, "{at:?}");
        assert!((at[3] - 1.66).abs() < 1.0e-5, "{at:?}");
        assert_eq!((at[0], at[2]), (0.0, 1.0));
    }

    #[test]
    fn sixteenth_swing_swings_the_pair_of_a_sixteenth_and_straight_is_nothing() {
        let grid: Vec<f32> = (0..8).map(|k| k as f32 * 0.25).collect();
        let mut notes: Vec<Note> = grid.iter().map(|s| note(*s, 90)).collect();
        apply(&mut notes, &[], &Groove::swing(false, 50), 1.0);
        assert!(notes
            .iter()
            .zip(&grid)
            .all(|(n, g)| (n.start - g).abs() < 1.0e-6));
        apply(&mut notes, &[], &Groove::swing(false, 66), 1.0);
        // The second sixteenth of each pair is at 0.66 of the pair of two sixteenths (half a
        // beat): 0.33.
        assert!((notes[1].start - 0.33).abs() < 1.0e-5, "{}", notes[1].start);
        assert!((notes[0].start - 0.0).abs() < 1.0e-6);
        assert!((notes[2].start - 0.5).abs() < 1.0e-6);
    }

    #[test]
    fn the_nearest_step_decides_so_a_note_a_little_ahead_of_the_beat_is_not_swung() {
        // 0.99 of a beat is the step at 1.0 (the beat), not the off-beat before it.
        let mut notes = [note(0.99, 100), note(0.51, 100)];
        apply(&mut notes, &[], &Groove::swing(true, 66), 1.0);
        assert!((notes[0].start - 0.99).abs() < 1.0e-6);
        assert!((notes[1].start - 0.67).abs() < 1.0e-5, "{}", notes[1].start);
    }

    #[test]
    fn velocities_follow_the_step_and_stay_in_range() {
        let accent = &presets()[4];
        let mut notes = [
            note(0.0, 100),
            note(0.25, 100),
            note(0.5, 100),
            note(0.75, 100),
            note(1.0, 125),
            note(1.25, 3),
        ];
        apply(&mut notes, &[], accent, 1.0);
        let vel: Vec<u8> = notes.iter().map(|n| n.vel).collect();
        assert_eq!(vel, vec![110, 92, 98, 92, 127, 1]);
    }

    #[test]
    fn strength_takes_the_offsets_part_of_the_way_and_zero_changes_nothing() {
        let mut half = [note(0.5, 100)];
        apply(&mut half, &[], &Groove::swing(true, 66), 0.5);
        assert!((half[0].start - 0.58).abs() < 1.0e-5);
        let mut none = [note(0.5, 100)];
        apply(&mut none, &[], &Groove::swing(true, 66), 0.0);
        assert_eq!(none[0], note(0.5, 100));
    }

    #[test]
    fn only_the_selected_notes_are_moved_and_a_note_cannot_go_before_the_start() {
        let mut notes = [note(0.5, 100), note(0.5, 100)];
        apply(&mut notes, &[1], &Groove::swing(true, 66), 1.0);
        assert_eq!(notes[0].start, 0.5);
        assert!((notes[1].start - 0.66).abs() < 1.0e-5);
        let early = Groove {
            name: Name::LaidBack,
            steps_per_beat: 4,
            steps: vec![Step {
                timing: -0.5,
                velocity: 0,
            }],
        };
        let mut first = [note(0.0, 100)];
        apply(&mut first, &[], &early, 1.0);
        assert_eq!(first[0].start, 0.0);
    }

    #[test]
    fn a_cycle_of_another_length_and_an_empty_one_both_work() {
        // Triplets: three steps to a beat, the middle one late.
        let triplets = Groove {
            name: Name::LaidBack,
            steps_per_beat: 3,
            steps: vec![
                Step {
                    timing: 0.0,
                    velocity: 0,
                },
                Step {
                    timing: 0.5,
                    velocity: 0,
                },
                Step {
                    timing: 0.0,
                    velocity: 0,
                },
            ],
        };
        let third = 1.0 / 3.0;
        let mut notes = [note(third, 100), note(1.0 + third, 100)];
        apply(&mut notes, &[], &triplets, 1.0);
        let late = third + 0.5 * third;
        assert!((notes[0].start - late).abs() < 1.0e-5);
        // The cycle is three steps: one beat on, it is the same step again.
        assert!((notes[1].start - (1.0 + late)).abs() < 1.0e-5);
        let empty = Groove {
            name: Name::LaidBack,
            steps_per_beat: 4,
            steps: Vec::new(),
        };
        let mut same = [note(0.3, 80)];
        apply(&mut same, &[], &empty, 1.0);
        assert_eq!(same[0], note(0.3, 80));
        // Notes that are not numbers are left as they are, not made worse.
        let mut odd = [note(f32::NAN, 80)];
        apply(&mut odd, &[], &Groove::swing(true, 66), 1.0);
        assert_eq!(odd[0].vel, 80);
    }

    #[test]
    fn the_presets_have_distinct_names() {
        let labels: Vec<String> = presets().iter().map(Groove::label).collect();
        for (i, a) in labels.iter().enumerate() {
            assert!(labels[i + 1..].iter().all(|b| a != b), "{a}");
        }
        assert_eq!(labels.len(), 6);
    }
}

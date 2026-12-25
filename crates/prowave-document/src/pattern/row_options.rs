//! What a row of the Step Sequencer can do beyond its steps (Logic: row settings and the edit
//! modes Gate, Note, Octave, Skip, Loop Start/End, Start Offset and Step Rate).
use super::{Direction, PatternParams, StepRate, MAX_STEPS};

/// The most characters a row's name keeps.
const MAX_NAME: usize = 64;
/// The widest note and octave offsets of a step.
pub const MAX_NOTE_OFFSET: i8 = 24;
pub const MAX_OCTAVE: i8 = 3;

/// Per-step lists are empty, or as short as their last value that differs from the default.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowOptions {
    /// "" shows the drum's or the note's name.
    pub name: String,
    pub mute: bool,
    pub solo: bool,
    /// The row's own step rate, else the pattern's.
    pub rate: Option<StepRate>,
    /// The row's own playback mode, else the pattern's.
    pub direction: Option<Direction>,
    /// The first step of the row's loop.
    pub loop_start: usize,
    /// One past the last step of the loop; 0 is the pattern's end.
    pub loop_end: usize,
    /// How many steps into its loop the row starts.
    pub offset: usize,
    /// Each step's length in percent of a step; 0 is the pattern's gate.
    pub gate: Vec<u8>,
    /// Semitones and octaves added to the row's pitch for one step.
    pub note: Vec<i8>,
    pub octave: Vec<i8>,
    /// Steps the row passes over without taking their time.
    pub skip: Vec<bool>,
    /// The row's values are shown in lanes under it.
    pub subrows: bool,
}

fn set_at<T: Copy + Default + PartialEq>(list: &mut Vec<T>, k: usize, v: T) {
    if k >= MAX_STEPS {
        return;
    }
    if list.len() <= k {
        list.resize(k + 1, T::default());
    }
    list[k] = v;
    trim(list);
}

fn trim<T: Copy + Default + PartialEq>(list: &mut Vec<T>) {
    list.truncate(MAX_STEPS);
    let end = list
        .iter()
        .rposition(|v| *v != T::default())
        .map_or(0, |i| i + 1);
    list.truncate(end);
}

fn at<T: Copy + Default>(list: &[T], k: usize) -> T {
    list.get(k).copied().unwrap_or_default()
}

impl RowOptions {
    pub fn gate_at(&self, k: usize) -> u8 {
        at(&self.gate, k)
    }

    pub fn note_at(&self, k: usize) -> i8 {
        at(&self.note, k)
    }

    pub fn octave_at(&self, k: usize) -> i8 {
        at(&self.octave, k)
    }

    pub fn skipped(&self, k: usize) -> bool {
        at(&self.skip, k)
    }

    pub fn set_gate(&mut self, k: usize, percent: u8) {
        set_at(&mut self.gate, k, percent.min(100));
    }

    pub fn set_note(&mut self, k: usize, semitones: i8) {
        set_at(
            &mut self.note,
            k,
            semitones.clamp(-MAX_NOTE_OFFSET, MAX_NOTE_OFFSET),
        );
    }

    pub fn set_octave(&mut self, k: usize, octaves: i8) {
        set_at(&mut self.octave, k, octaves.clamp(-MAX_OCTAVE, MAX_OCTAVE));
    }

    pub fn set_skip(&mut self, k: usize, skip: bool) {
        set_at(&mut self.skip, k, skip);
    }

    /// The loop of a row in a pattern of `steps` steps, as `start..end`.
    pub fn loop_range(&self, steps: usize) -> std::ops::Range<usize> {
        let steps = steps.clamp(1, MAX_STEPS);
        let start = self.loop_start.min(steps - 1);
        let end = if self.loop_end == 0 || self.loop_end > steps {
            steps
        } else {
            self.loop_end.max(start + 1)
        };
        start..end
    }

    /// Turns the first `steps` values of every per-step list one along, round the end.
    pub(super) fn rotate(&mut self, steps: usize, right: bool) {
        fn turn<T: Copy + Default + PartialEq>(list: &mut Vec<T>, steps: usize, right: bool) {
            if list.is_empty() {
                return;
            }
            list.resize(MAX_STEPS, T::default());
            if right {
                list[..steps].rotate_right(1);
            } else {
                list[..steps].rotate_left(1);
            }
            trim(list);
        }
        turn(&mut self.gate, steps, right);
        turn(&mut self.note, steps, right);
        turn(&mut self.octave, steps, right);
        turn(&mut self.skip, steps, right);
    }

    /// Keeps every value in range (a project file may hold anything).
    pub(super) fn tidy(&mut self) {
        if self.name.chars().count() > MAX_NAME {
            self.name = self.name.chars().take(MAX_NAME).collect();
        }
        self.loop_start = self.loop_start.min(MAX_STEPS - 1);
        self.loop_end = self.loop_end.min(MAX_STEPS);
        self.offset = self.offset.min(MAX_STEPS - 1);
        for v in &mut self.gate {
            *v = (*v).min(100);
        }
        for v in &mut self.note {
            *v = (*v).clamp(-MAX_NOTE_OFFSET, MAX_NOTE_OFFSET);
        }
        for v in &mut self.octave {
            *v = (*v).clamp(-MAX_OCTAVE, MAX_OCTAVE);
        }
        trim(&mut self.gate);
        trim(&mut self.note);
        trim(&mut self.octave);
        trim(&mut self.skip);
    }
}

impl PatternParams {
    /// In mono mode, switches step `k` of the other rows off once row `r`'s is on.
    pub fn keep_mono(&mut self, r: usize, k: usize) {
        let on = |row: &super::PatternRow| row.steps.get(k).is_some_and(|&v| v > 0);
        if !self.mono || !self.rows.get(r).is_some_and(on) {
            return;
        }
        for (i, row) in self.rows.iter_mut().enumerate() {
            if let Some(v) = row.steps.get_mut(k).filter(|_| i != r) {
                *v = 0;
            }
        }
    }

    /// In mono mode, keeps only the first row that is on in each step.
    pub fn make_mono(&mut self) {
        for k in 0..MAX_STEPS {
            let first = self
                .rows
                .iter()
                .position(|row| row.steps.get(k).is_some_and(|&v| v > 0));
            if let Some(r) = first {
                self.keep_mono(r, k);
            }
        }
    }
}

//! The Step Sequencer's edit modes and the value each gives a step or a row.
use crate::i18n::tr;
use crate::pattern::{PatternRow, StepRate, MAX_OCTAVE, MAX_REPEAT, MAX_STEPS};

/// What a click or drag in the pattern grid sets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum EditMode {
    /// Whether the step is on (at the usual velocity).
    OnOff,
    /// Whether the step is on, and how hard.
    #[default]
    Velocity,
    /// How long it lasts, as a percentage of a step (0: the pattern's gate).
    Gate,
    /// Whether it carries on the note before it.
    Tie,
    /// Semitones above or below the row's pitch.
    Note,
    Octave,
    /// The steps the row goes round.
    Loop,
    /// How many times it repeats within its time.
    Repeat,
    /// The chance (percent) it plays.
    Chance,
    /// The step of its loop the row starts at.
    Offset,
    /// The row's own step rate.
    Rate,
    /// Whether the row passes over the step.
    Skip,
}

impl EditMode {
    pub(crate) const ALL: [EditMode; 12] = [
        Self::OnOff,
        Self::Velocity,
        Self::Gate,
        Self::Tie,
        Self::Note,
        Self::Octave,
        Self::Loop,
        Self::Repeat,
        Self::Chance,
        Self::Offset,
        Self::Rate,
        Self::Skip,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::OnOff => tr("Steps On/Off"),
            Self::Velocity => tr("Velocity"),
            Self::Gate => tr("Gate"),
            Self::Tie => tr("Tie"),
            Self::Note => tr("Note"),
            Self::Octave => tr("Octave"),
            Self::Loop => tr("Loop Start/End"),
            Self::Repeat => tr("Repeat"),
            Self::Chance => tr("Chance"),
            Self::Offset => tr("Start Offset"),
            Self::Rate => tr("Step Rate"),
            Self::Skip => tr("Skip"),
        }
    }

    /// Whether the mode sets one value per row rather than one per step.
    pub(crate) fn per_row(self) -> bool {
        matches!(self, Self::Loop | Self::Offset | Self::Rate)
    }

    /// The lowest and highest value of a step.
    pub(crate) fn range(self) -> (i32, i32) {
        match self {
            Self::OnOff | Self::Tie | Self::Skip => (0, 1),
            Self::Velocity => (0, 127),
            Self::Gate | Self::Chance => (0, 100),
            Self::Note => (-12, 12),
            Self::Octave => (-i32::from(MAX_OCTAVE), i32::from(MAX_OCTAVE)),
            Self::Repeat => (1, i32::from(MAX_REPEAT).min(4)),
            Self::Loop | Self::Offset | Self::Rate => (0, MAX_STEPS as i32),
        }
    }

    pub(crate) fn get(self, row: &PatternRow, k: usize) -> i32 {
        match self {
            Self::OnOff => i32::from(row.steps[k] > 0),
            Self::Velocity => i32::from(row.steps[k]),
            Self::Gate => i32::from(row.opts.gate_at(k)),
            Self::Tie => i32::from(row.tie[k]),
            Self::Note => i32::from(row.opts.note_at(k)),
            Self::Octave => i32::from(row.opts.octave_at(k)),
            Self::Repeat => i32::from(row.repeat[k]),
            Self::Chance => i32::from(row.chance[k]),
            Self::Skip => i32::from(row.opts.skipped(k)),
            Self::Loop => row.opts.loop_end as i32,
            Self::Offset => row.opts.offset as i32,
            Self::Rate => row.opts.rate.map_or(0, |r| rate_index(r) as i32 + 1),
        }
    }

    /// Sets step `k`'s value, kept in range; per-row modes ignore it.
    pub(crate) fn set(self, row: &mut PatternRow, k: usize, value: i32) {
        let (lo, hi) = self.range();
        let v = value.clamp(lo, hi);
        match self {
            Self::OnOff => {
                if (row.steps[k] > 0) != (v > 0) {
                    row.steps[k] = if v > 0 {
                        crate::pattern::DEFAULT_VELOCITY
                    } else {
                        0
                    };
                }
            }
            Self::Velocity => row.steps[k] = v as u8,
            Self::Gate => row.opts.set_gate(k, v as u8),
            Self::Tie => row.tie[k] = v > 0,
            Self::Note => row.opts.set_note(k, v as i8),
            Self::Octave => row.opts.set_octave(k, v as i8),
            Self::Repeat => row.repeat[k] = v as u8,
            Self::Chance => row.chance[k] = v as u8,
            Self::Skip => row.opts.set_skip(k, v > 0),
            Self::Loop | Self::Offset | Self::Rate => {}
        }
    }

    /// How much one "Increase Step Value" adds.
    pub(crate) fn increment(self) -> i32 {
        match self {
            Self::Velocity => 8,
            Self::Gate => 10,
            Self::Chance => 5,
            _ => 1,
        }
    }

    /// Puts the row's values of this mode back to what a new row has; steps switch off in the
    /// On/Off mode and turn back to the usual velocity in the Velocity mode.
    pub(crate) fn reset(self, row: &mut PatternRow) {
        match self {
            Self::OnOff => row.steps.fill(0),
            Self::Velocity => {
                for v in row.steps.iter_mut().filter(|v| **v > 0) {
                    *v = crate::pattern::DEFAULT_VELOCITY;
                }
            }
            Self::Gate => row.opts.gate.clear(),
            Self::Tie => row.tie.fill(false),
            Self::Note => row.opts.note.clear(),
            Self::Octave => row.opts.octave.clear(),
            Self::Repeat => row.repeat.fill(1),
            Self::Chance => row.chance.fill(100),
            Self::Skip => row.opts.skip.clear(),
            Self::Loop => (row.opts.loop_start, row.opts.loop_end) = (0, 0),
            Self::Offset => row.opts.offset = 0,
            Self::Rate => row.opts.rate = None,
        }
    }
}

/// The step rates from slowest to fastest.
pub(crate) const RATES: [StepRate; 6] = [
    StepRate::Quarter,
    StepRate::Eighth,
    StepRate::EighthTriplet,
    StepRate::Sixteenth,
    StepRate::SixteenthTriplet,
    StepRate::ThirtySecond,
];

pub(crate) fn rate_index(rate: StepRate) -> usize {
    RATES.iter().position(|&r| r == rate).unwrap_or(3)
}

/// The next faster (or slower) rate, stopping at the ends.
pub(crate) fn faster(rate: StepRate, up: bool) -> StepRate {
    let at = rate_index(rate);
    let next = if up {
        (at + 1).min(RATES.len() - 1)
    } else {
        at.saturating_sub(1)
    };
    RATES[next]
}

/// Moves the row's values of `mode` one step along within the first `steps`, round the end.
pub(crate) fn rotate_values(row: &mut PatternRow, mode: EditMode, steps: usize, right: bool) {
    let steps = steps.clamp(1, MAX_STEPS);
    if mode.per_row() {
        let by = if right { 1 } else { steps - 1 };
        match mode {
            EditMode::Offset => row.opts.offset = (row.opts.offset + by) % steps,
            EditMode::Loop => {
                let range = row.opts.loop_range(steps);
                let len = range.len();
                let start = (range.start + by) % (steps - len + 1);
                (row.opts.loop_start, row.opts.loop_end) = (start, start + len);
            }
            _ => {}
        }
        return;
    }
    let mut values: Vec<i32> = (0..steps).map(|k| mode.get(row, k)).collect();
    if right {
        values.rotate_right(1);
    } else {
        values.rotate_left(1);
    }
    // Velocity and On/Off turn the steps themselves, so that accents stay with their step.
    if matches!(mode, EditMode::Velocity | EditMode::OnOff) {
        if right {
            row.steps[..steps].rotate_right(1);
        } else {
            row.steps[..steps].rotate_left(1);
        }
        return;
    }
    for (k, v) in values.into_iter().enumerate() {
        mode.set(row, k, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_reads_back_what_it_sets_and_resets_to_a_new_row() {
        for mode in EditMode::ALL.into_iter().filter(|m| !m.per_row()) {
            let mut row = PatternRow::new(60);
            row.steps[3] = 100;
            let (lo, hi) = mode.range();
            mode.set(&mut row, 3, hi + 50);
            assert_eq!(mode.get(&row, 3), hi, "{mode:?}");
            mode.set(&mut row, 3, lo - 50);
            assert_eq!(mode.get(&row, 3), lo, "{mode:?}");
        }
        let mut row = PatternRow::new(60);
        for mode in EditMode::ALL {
            mode.reset(&mut row);
        }
        assert_eq!(row, PatternRow::new(60));
    }

    #[test]
    fn rotating_values_moves_them_round_the_pattern() {
        let mut row = PatternRow::new(60);
        row.opts.set_note(0, 5);
        rotate_values(&mut row, EditMode::Note, 4, false);
        assert_eq!(row.opts.note_at(3), 5);
        row.opts.loop_end = 2;
        rotate_values(&mut row, EditMode::Loop, 4, true);
        assert_eq!(row.opts.loop_range(4), 1..3);
    }
}

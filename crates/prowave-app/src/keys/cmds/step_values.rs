//! Step Sequencer commands for the edit mode and the values of the steps.
use super::steps::edit;
use super::Reg;
use crate::model::Project;
use crate::pattern::{PatternRow, MAX_STEPS};
use crate::step_editor::EditMode;
use crate::UiState;
use egui::{Key, Modifiers};

const CMD: Modifiers = Modifiers::COMMAND;
const ALT_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::ALT
};
const ALT_CMD: Modifiers = Modifiers { alt: true, ..CMD };
const SHIFT_CMD: Modifiers = Modifiers { shift: true, ..CMD };
const ALT_SHIFT_CMD: Modifiers = Modifiers {
    shift: true,
    ..ALT_CMD
};
const CTRL_ALT: Modifiers = Modifiers {
    alt: true,
    ..Modifiers::CTRL
};

/// What the grid edits: the mode and the values of its steps.
pub(super) fn add(reg: &mut Reg) {
    reg.cmd(
        "steps.mode_velocity",
        "Set Global Edit Mode to Velocity/Value",
        |_, s| mode(s, EditMode::Velocity),
    )
    .mac_key(CTRL_ALT, Key::V);
    reg.cmd("steps.mode_tie", "Set Global Edit Mode to Tie", |_, s| {
        mode(s, EditMode::Tie);
    })
    .mac_key(CTRL_ALT, Key::T);
    reg.cmd(
        "steps.mode_repeat",
        "Set Global Edit Mode to Note Repeat",
        |_, s| mode(s, EditMode::Repeat),
    )
    .mac_key(CTRL_ALT, Key::R);
    reg.cmd(
        "steps.mode_chance",
        "Set Global Edit Mode to Chance",
        |_, s| {
            mode(s, EditMode::Chance);
        },
    )
    .mac_key(CTRL_ALT, Key::C);
    reg.cmd("steps.value_up", "Increase Step Value", |p, s| {
        value(p, s, 1)
    })
    .repeats();
    reg.cmd("steps.value_down", "Decrease Step Value", |p, s| {
        value(p, s, -1);
    })
    .repeats();
    reg.cmd(
        "steps.reset_row_values",
        "Clear Current Edit Mode Values for Row",
        |p, s| {
            let mode = s.steps.mode;
            edit(p, s, move |pat, c| reset(&mut pat.rows[c.row], mode));
        },
    )
    .key(ALT_CMD, Key::Delete)
    .key(ALT_CMD, Key::Backspace);
    reg.cmd(
        "steps.reset_all_values",
        "Clear Current Edit Mode Values for All Rows",
        |p, s| {
            let mode = s.steps.mode;
            edit(p, s, move |pat, _| {
                pat.rows.iter_mut().for_each(|r| reset(r, mode));
            });
        },
    )
    .key(ALT_SHIFT_CMD, Key::Delete)
    .key(ALT_SHIFT_CMD, Key::Backspace);
    reg.cmd(
        "steps.random_row",
        "Randomize Current Edit Mode Values for Selected Rows",
        |p, s| randomize(p, s, What::Row),
    )
    .key(SHIFT_CMD, Key::R);
    reg.cmd(
        "steps.random_all",
        "Randomize Current Edit Mode Values for All Rows",
        |p, s| randomize(p, s, What::All),
    )
    .key(ALT_CMD, Key::R);
    reg.cmd(
        "steps.random_step",
        "Randomize Current Edit Mode Values for Selected Steps",
        |p, s| randomize(p, s, What::Step),
    )
    .key(ALT_SHIFT_CMD, Key::R);
    reg.cmd(
        "steps.values_left",
        "Rotate Values for Current Edit Mode Left",
        |p, s| rotate_values(p, s, false),
    )
    .key(ALT_SHIFT, Key::ArrowLeft)
    .repeats();
    reg.cmd(
        "steps.values_right",
        "Rotate Values for Current Edit Mode Right",
        |p, s| rotate_values(p, s, true),
    )
    .key(ALT_SHIFT, Key::ArrowRight)
    .repeats();
}

fn mode(s: &mut UiState, mode: EditMode) {
    s.steps.mode = mode;
}

/// One step of the edit mode's value up or down on the step under the cursor.
fn value(p: &mut Project, s: &mut UiState, by: i32) {
    let mode = s.steps.mode;
    edit(p, s, move |pat, c| {
        let row = &mut pat.rows[c.row];
        let k = c.step;
        let add = |v: u8, step: i32, low: i32, high: i32| {
            (i32::from(v) + by * step).clamp(low, high) as u8
        };
        match mode {
            EditMode::Velocity => row.steps[k] = add(row.steps[k], 8, 0, 127),
            EditMode::Chance => row.chance[k] = add(row.chance[k], 5, 0, 100),
            EditMode::Repeat => row.repeat[k] = add(row.repeat[k], 1, 1, 4),
            EditMode::Tie => row.tie[k] = by > 0,
        }
    });
}

/// Puts the edit mode's values of a row back to their defaults.
fn reset(row: &mut PatternRow, mode: EditMode) {
    match mode {
        EditMode::Velocity => {
            row.steps
                .iter_mut()
                .filter(|v| **v > 0)
                .for_each(|v| *v = 100);
        }
        EditMode::Chance => row.chance.fill(100),
        EditMode::Repeat => row.repeat.fill(1),
        EditMode::Tie => row.tie.fill(false),
    }
}

fn rotate_values(p: &mut Project, s: &mut UiState, right: bool) {
    let mode = s.steps.mode;
    edit(p, s, move |pat, c| {
        let steps = pat.steps.clamp(1, MAX_STEPS);
        let row = &mut pat.rows[c.row];
        macro_rules! turn {
            ($list:expr) => {
                if right {
                    $list[..steps].rotate_right(1);
                } else {
                    $list[..steps].rotate_left(1);
                }
            };
        }
        match mode {
            EditMode::Velocity => turn!(row.steps),
            EditMode::Chance => turn!(row.chance),
            EditMode::Repeat => turn!(row.repeat),
            EditMode::Tie => turn!(row.tie),
        }
    });
}

enum What {
    Step,
    Row,
    All,
}

/// New values for the edit mode, different each time the command runs.
fn randomize(p: &mut Project, s: &mut UiState, what: What) {
    let mode = s.steps.mode;
    let turn = s.key_commands.memory.random.wrapping_add(1);
    s.key_commands.memory.random = turn;
    edit(p, s, move |pat, c| {
        let mut state = u64::from(turn).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = move |low: u8, high: u8| {
            // xorshift
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            low + (state % u64::from(high - low + 1)) as u8
        };
        let steps = pat.steps.clamp(1, MAX_STEPS);
        for (r, row) in pat.rows.iter_mut().enumerate() {
            if r != c.row && !matches!(what, What::All) {
                continue;
            }
            for k in 0..steps {
                if k != c.step && matches!(what, What::Step) {
                    continue;
                }
                match mode {
                    EditMode::Velocity => row.steps[k] = next(1, 127),
                    EditMode::Chance => row.chance[k] = next(10, 100),
                    EditMode::Repeat => row.repeat[k] = next(1, 4),
                    EditMode::Tie => row.tie[k] = next(0, 1) == 1,
                }
            }
        }
    });
}

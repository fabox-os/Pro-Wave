//! Step Sequencer commands for the edit mode and the values of the steps.
use super::steps::edit;
use super::Reg;
use crate::keys::Key;
use crate::keys::Modifiers;
pub use crate::model::Project;
use crate::pattern::MAX_STEPS;
use crate::step_editor::grid::selected;
use crate::step_editor::values::faster;
use crate::step_editor::values::rotate_values as rotate_row_values;
use crate::step_editor::values::RATES;
use crate::step_editor::EditMode;
use crate::ViewState;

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
pub fn add(reg: &mut Reg) {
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
    reg.cmd(
        "steps.mode_on_off",
        "Set Global Edit Mode to Steps On/Off",
        |_, s| mode(s, EditMode::OnOff),
    )
    .mac_key(CTRL_ALT, Key::S);
    reg.cmd("steps.mode_gate", "Set Global Edit Mode to Gate", |_, s| {
        mode(s, EditMode::Gate)
    })
    .mac_key(CTRL_ALT, Key::G);
    reg.cmd("steps.mode_note", "Set Global Edit Mode to Note", |_, s| {
        mode(s, EditMode::Note)
    })
    .mac_key(CTRL_ALT, Key::N);
    reg.cmd(
        "steps.mode_octave",
        "Set Global Edit Mode to Octave",
        |_, s| mode(s, EditMode::Octave),
    )
    .mac_key(CTRL_ALT, Key::O);
    reg.cmd(
        "steps.mode_loop",
        "Set Global Edit Mode to Loop Start/End",
        |_, s| mode(s, EditMode::Loop),
    )
    .mac_key(CTRL_ALT, Key::L);
    reg.cmd(
        "steps.mode_offset",
        "Set Global Edit Mode to Start Offset",
        |_, s| mode(s, EditMode::Offset),
    )
    .mac_key(CTRL_ALT, Key::F);
    reg.cmd(
        "steps.mode_rate",
        "Set Global Edit Mode to Step Rate",
        |_, s| mode(s, EditMode::Rate),
    )
    .mac_key(CTRL_ALT, Key::A);
    reg.cmd("steps.mode_skip", "Set Global Edit Mode to Skip", |_, s| {
        mode(s, EditMode::Skip)
    })
    .mac_key(CTRL_ALT, Key::K);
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
            let rows = selected(s).0;
            edit(p, s, move |pat, _| {
                let chosen = pat.rows.iter_mut().take(rows.1 + 1).skip(rows.0);
                chosen.for_each(|r| mode.reset(r));
            });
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
                pat.rows.iter_mut().for_each(|r| mode.reset(r));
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
        |p, s| rotate(p, s, false),
    )
    .key(ALT_SHIFT, Key::ArrowLeft)
    .repeats();
    reg.cmd(
        "steps.values_right",
        "Rotate Values for Current Edit Mode Right",
        |p, s| rotate(p, s, true),
    )
    .key(ALT_SHIFT, Key::ArrowRight)
    .repeats();
}

fn mode(s: &mut ViewState, mode: EditMode) {
    s.steps.mode = mode;
}

/// One step of the edit mode's value up or down on the selected steps (or rows).
fn value(p: &mut Project, s: &mut ViewState, by: i32) {
    let mode = s.steps.mode;
    let (rows, steps) = selected(s);
    edit(p, s, move |pat, _| {
        let (rate, len) = (pat.rate, pat.steps);
        for row in pat.rows.iter_mut().take(rows.1 + 1).skip(rows.0) {
            match mode {
                EditMode::Rate => {
                    row.opts.rate = Some(faster(row.opts.rate.unwrap_or(rate), by > 0));
                }
                EditMode::Offset => {
                    let round = row.opts.loop_range(len).len() as i32;
                    row.opts.offset = (row.opts.offset as i32 + by).rem_euclid(round) as usize;
                }
                EditMode::Loop => {
                    let range = row.opts.loop_range(len);
                    let end = (range.end as i32 + by).clamp(range.start as i32 + 1, len as i32);
                    row.opts.loop_end = end as usize;
                }
                _ => {
                    for k in steps.0..=steps.1.min(MAX_STEPS - 1) {
                        let v = mode.get(row, k) + by * mode.increment();
                        mode.set(row, k, v);
                    }
                }
            }
        }
    });
}

enum What {
    Step,
    Row,
    All,
}

/// New values for the edit mode, different each time the command runs.
fn randomize(p: &mut Project, s: &mut ViewState, what: What) {
    let mode = s.steps.mode;
    let turn = s.key_commands.memory.random.wrapping_add(1);
    s.key_commands.memory.random = turn;
    let (rows, selection) = selected(s);
    edit(p, s, move |pat, _| {
        let mut state = u64::from(turn).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = move |low: i32, high: i32| {
            // xorshift
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            low + (state % (high - low + 1) as u64) as i32
        };
        let steps = pat.steps.clamp(1, MAX_STEPS);
        for (r, row) in pat.rows.iter_mut().enumerate() {
            if (r < rows.0 || r > rows.1) && !matches!(what, What::All) {
                continue;
            }
            match mode {
                EditMode::Offset => row.opts.offset = next(0, steps as i32 - 1) as usize,
                EditMode::Loop => {
                    row.opts.loop_start = next(0, steps as i32 - 1) as usize;
                    row.opts.loop_end = next(row.opts.loop_start as i32 + 1, steps as i32) as usize;
                }
                EditMode::Rate => row.opts.rate = Some(RATES[next(0, 5) as usize]),
                _ => {
                    let (low, high) = match mode {
                        EditMode::Velocity => (1, 127),
                        EditMode::Chance | EditMode::Gate => (10, 100),
                        _ => mode.range(),
                    };
                    for k in 0..steps {
                        let chosen = (selection.0..=selection.1).contains(&k);
                        if chosen || !matches!(what, What::Step) {
                            mode.set(row, k, next(low, high));
                        }
                    }
                }
            }
        }
    });
}

/// Turns the edit mode's values of the selected rows one step round.
fn rotate(p: &mut Project, s: &mut ViewState, right: bool) {
    let mode = s.steps.mode;
    let rows = selected(s).0;
    edit(p, s, move |pat, _| {
        let steps = pat.steps;
        let chosen = pat.rows.iter_mut().take(rows.1 + 1).skip(rows.0);
        chosen.for_each(|r| rotate_row_values(r, mode, steps, right));
    });
}

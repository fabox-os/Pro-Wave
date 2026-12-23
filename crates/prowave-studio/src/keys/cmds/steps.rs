//! Step Sequencer commands: the step cursor, rows, the whole pattern and what the grid edits.
use super::memory::StepCursor;
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::model::Generator;
pub use crate::model::Project;
use crate::pattern::Direction;
use crate::pattern::PatternParams;
use crate::pattern::PatternRow;
use crate::pattern::MAX_ROWS;
use crate::pattern::MAX_STEPS;
use crate::ViewState;

const GROUP: &str = "Step Sequencer";
const ALT: Modifiers = Modifiers::ALT;
const PLAIN: Modifiers = Modifiers::NONE;
const CMD: Modifiers = Modifiers::COMMAND;
const ALT_SHIFT: Modifiers = Modifiers { shift: true, ..ALT };
const ALT_CMD: Modifiers = Modifiers { alt: true, ..CMD };
const SHIFT_CMD: Modifiers = Modifiers { shift: true, ..CMD };
const CTRL: Modifiers = Modifiers::CTRL;
const CTRL_ALT: Modifiers = Modifiers { alt: true, ..CTRL };
const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..CTRL
};
const CTRL_CMD: Modifiers = Modifiers { ctrl: true, ..CMD };
const CTRL_SHIFT_CMD: Modifiers = Modifiers {
    ctrl: true,
    ..SHIFT_CMD
};
const CTRL_ALT_CMD: Modifiers = Modifiers {
    alt: true,
    ..CTRL_CMD
};

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Steps);
    cursor(&mut reg);
    rows(&mut reg);
    super::step_values::add(&mut reg);
    super::step_rows::add(&mut reg);
    pattern(&mut reg);
}

fn cursor(reg: &mut Reg) {
    reg.cmd("steps.above", "Select Step Above", |p, s| step(p, s, -1, 0))
        .key(PLAIN, Key::ArrowUp)
        .repeats();
    reg.cmd("steps.below", "Select Step Below", |p, s| step(p, s, 1, 0))
        .key(PLAIN, Key::ArrowDown)
        .repeats();
    reg.cmd("steps.left", "Select Previous Step", |p, s| {
        step(p, s, 0, -1)
    })
    .key(PLAIN, Key::ArrowLeft)
    .repeats();
    reg.cmd("steps.right", "Select Next Step", |p, s| step(p, s, 0, 1))
        .key(PLAIN, Key::ArrowRight)
        .repeats();
    reg.cmd("steps.toggle", "Toggle Selected Step", toggle)
        .key(PLAIN, Key::Quote);
    reg.cmd("steps.clear_step", "Clear Step", |p, s| {
        let (rows, steps) = crate::step_editor::grid::selected(s);
        edit(p, s, move |pat, _| {
            for row in pat.rows.iter_mut().take(rows.1 + 1).skip(rows.0) {
                row.steps[steps.0..=steps.1.min(MAX_STEPS - 1)].fill(0);
            }
        });
    })
    .mac_key(CTRL, Key::Delete);
}

/// Switches the selected steps on if any is off, else off.
fn toggle(p: &mut Project, s: &mut ViewState) {
    let (rows, steps) = crate::step_editor::grid::selected(s);
    edit(p, s, move |pat, _| {
        let steps = steps.0..=steps.1.min(MAX_STEPS - 1);
        let rows = rows.0..=rows.1.min(pat.rows.len() - 1);
        let any_off = pat.rows[rows.clone()]
            .iter()
            .any(|r| r.steps[steps.clone()].contains(&0));
        for r in rows {
            for k in steps.clone() {
                let v = &mut pat.rows[r].steps[k];
                if any_off && *v == 0 {
                    *v = crate::pattern::DEFAULT_VELOCITY;
                    pat.keep_mono(r, k);
                } else if !any_off {
                    *v = 0;
                }
            }
        }
    });
}

fn rows(reg: &mut Reg) {
    reg.cmd("steps.clear_row", "Clear Row", |p, s| {
        edit(p, s, |pat, c| clear(&mut pat.rows[c.row]));
    })
    .mac_key(CTRL_CMD, Key::Delete);
    reg.cmd("steps.clear_pattern", "Clear Pattern", |p, s| {
        edit(p, s, |pat, _| pat.rows.iter_mut().for_each(clear));
    })
    .mac_key(CTRL_SHIFT_CMD, Key::Delete);
    reg.cmd("steps.copy_row", "Copy Row", copy_row)
        .mac_key(CTRL, Key::C);
    reg.cmd("steps.paste_row", "Paste Row", |p, s| {
        let Some(row) = s.key_commands.memory.row.clone() else {
            return;
        };
        edit(p, s, move |pat, c| {
            let pitch = pat.rows[c.row].pitch;
            pat.rows[c.row] = PatternRow { pitch, ..row };
        });
    })
    .mac_key(CTRL, Key::V);
    reg.cmd("steps.paste_new_row", "Paste to New Row", |p, s| {
        let Some(row) = s.key_commands.memory.row.clone() else {
            return;
        };
        edit(p, s, move |pat, _| insert_row(pat, row));
    })
    .mac_key(CTRL_SHIFT, Key::V);
    reg.cmd(
        "steps.duplicate_row",
        "Duplicate Row with Next Assignment",
        |p, s| {
            edit(p, s, |pat, c| {
                let mut row = pat.rows[c.row].clone();
                row.pitch = next_free(pat, row.pitch);
                insert_row(pat, row);
            });
        },
    )
    .key(CMD, Key::D);
    reg.cmd("steps.add_row", "Add Row", |p, s| {
        edit(p, s, |pat, c| {
            let pitch = next_free(pat, pat.rows[c.row].pitch);
            insert_row(pat, PatternRow::new(pitch));
        });
    });
    reg.cmd("steps.delete_row", "Delete Row", |p, s| {
        edit(p, s, |pat, c| {
            if pat.rows.len() > 1 {
                pat.rows.remove(c.row);
            }
        });
    })
    .key(CMD, Key::Delete)
    .key(CMD, Key::Backspace);
    reg.cmd("steps.delete_unused", "Delete Unused Rows", |p, s| {
        edit(p, s, |pat, _| {
            if pat.rows.iter().any(|r| r.steps.iter().any(|&v| v > 0)) {
                pat.rows.retain(|r| r.steps.iter().any(|&v| v > 0));
            }
        });
    })
    .key(SHIFT_CMD, Key::Delete)
    .key(SHIFT_CMD, Key::Backspace);
    reg.cmd("steps.up_semitone", "Transpose Row +1 Semitone", |p, s| {
        transpose(p, s, 1);
    })
    .key(ALT, Key::ArrowUp)
    .repeats();
    reg.cmd(
        "steps.down_semitone",
        "Transpose Row -1 Semitone",
        |p, s| {
            transpose(p, s, -1);
        },
    )
    .key(ALT, Key::ArrowDown)
    .repeats();
    reg.cmd("steps.up_octave", "Transpose Row +1 Octave", |p, s| {
        transpose(p, s, 12);
    })
    .key(ALT_SHIFT, Key::ArrowUp)
    .repeats();
    reg.cmd("steps.down_octave", "Transpose Row -1 Octave", |p, s| {
        transpose(p, s, -12);
    })
    .key(ALT_SHIFT, Key::ArrowDown)
    .repeats();
    reg.cmd("steps.row_left", "Rotate Row Left", |p, s| {
        edit(p, s, |pat, c| {
            let steps = pat.steps;
            pat.rows[c.row].rotate(steps, false)
        });
    })
    .key(ALT_CMD, Key::ArrowLeft)
    .repeats();
    reg.cmd("steps.row_right", "Rotate Row Right", |p, s| {
        edit(p, s, |pat, c| {
            let steps = pat.steps;
            pat.rows[c.row].rotate(steps, true)
        });
    })
    .key(ALT_CMD, Key::ArrowRight)
    .repeats();
}

fn pattern(reg: &mut Reg) {
    reg.cmd("steps.pattern_left", "Rotate Pattern Left", |p, s| {
        edit(p, s, |pat, _| {
            let steps = pat.steps;
            pat.rows.iter_mut().for_each(|r| r.rotate(steps, false));
        });
    })
    .mac_key(CTRL_ALT_CMD, Key::ArrowLeft)
    .repeats();
    reg.cmd("steps.pattern_right", "Rotate Pattern Right", |p, s| {
        edit(p, s, |pat, _| {
            let steps = pat.steps;
            pat.rows.iter_mut().for_each(|r| r.rotate(steps, true));
        });
    })
    .mac_key(CTRL_ALT_CMD, Key::ArrowRight)
    .repeats();
    reg.cmd(
        "steps.play_forward",
        "Set Pattern Playback Mode to Forward",
        |p, s| edit(p, s, |pat, _| pat.direction = Direction::Forward),
    )
    .mac_key(CTRL_ALT, Key::CloseBracket);
    reg.cmd(
        "steps.play_reverse",
        "Set Pattern Playback Mode to Reverse",
        |p, s| edit(p, s, |pat, _| pat.direction = Direction::Backward),
    )
    .mac_key(CTRL_ALT, Key::OpenBracket);
    reg.cmd(
        "steps.play_ping_pong",
        "Set Pattern Playback Mode to Ping Pong",
        |p, s| edit(p, s, |pat, _| pat.direction = Direction::PingPong),
    )
    .mac_key(CTRL_ALT, Key::P);
    reg.cmd(
        "steps.play_random",
        "Set Pattern Playback Mode to Random",
        |p, s| edit(p, s, |pat, _| pat.direction = Direction::Random),
    )
    .mac_key(CTRL_ALT, Key::J);
    reg.cmd("steps.rate_up", "Increment Pattern Step Rate", |p, s| {
        rate(p, s, true);
    })
    .mac_key(CTRL_SHIFT, Key::Equals);
    reg.cmd("steps.rate_down", "Decrement Pattern Step Rate", |p, s| {
        rate(p, s, false);
    })
    .mac_key(CTRL_SHIFT, Key::Minus);
    reg.cmd("steps.longer", "Increase Pattern Length", |p, s| {
        edit(p, s, |pat, _| pat.steps = (pat.steps + 1).min(MAX_STEPS));
    })
    .repeats();
    reg.cmd("steps.shorter", "Decrease Pattern Length", |p, s| {
        edit(p, s, |pat, _| {
            pat.steps = pat.steps.saturating_sub(1).max(1)
        });
    })
    .repeats();
    reg.cmd("steps.swing_up", "Increase Pattern Swing", |p, s| {
        edit(p, s, |pat, _| pat.swing = (pat.swing + 0.01).min(0.5));
    })
    .repeats();
    reg.cmd("steps.swing_down", "Decrease Pattern Swing", |p, s| {
        edit(p, s, |pat, _| pat.swing = (pat.swing - 0.01).max(0.0));
    })
    .repeats();
    reg.cmd("steps.gate_up", "Increase Pattern Gate", |p, s| {
        edit(p, s, |pat, _| pat.gate = (pat.gate + 0.05).min(1.0));
    })
    .repeats();
    reg.cmd("steps.gate_down", "Decrease Pattern Gate", |p, s| {
        edit(p, s, |pat, _| pat.gate = (pat.gate - 0.05).max(0.05));
    })
    .repeats();
    reg.cmd("steps.variation", "New Pattern Variation", |p, s| {
        edit(p, s, |pat, _| pat.seed = pat.seed.wrapping_add(1));
    });
    reg.cmd("steps.convert", "Convert Pattern to MIDI Region", |p, s| {
        if let Some((t, r)) = region(p, s) {
            p.convert_to_midi_region(t, r);
        }
    });
}

/// The Pattern region the Step Sequencer shows.
pub fn region(p: &Project, s: &ViewState) -> Option<(usize, usize)> {
    crate::step_editor::pattern_region(p, s)
}

pub fn pattern_of(p: &Project, (t, r): (usize, usize)) -> Option<PatternParams> {
    match p.tracks[t].regions[r].generated.as_ref().map(|g| &g.source) {
        Some(Generator::Pattern(pat)) => Some(pat.clone()),
        _ => None,
    }
}

/// The cursor, kept inside the pattern.
pub fn clamped(pat: &PatternParams, c: StepCursor) -> StepCursor {
    StepCursor {
        row: c.row.min(pat.rows.len().saturating_sub(1)),
        step: c.step.min(pat.steps.clamp(1, MAX_STEPS) - 1),
    }
}

/// Changes the pattern of the region on show, with the cursor inside it.
pub fn edit(
    p: &mut Project,
    s: &mut ViewState,
    change: impl FnOnce(&mut PatternParams, StepCursor),
) {
    let Some(at) = region(p, s) else {
        return;
    };
    let Some(mut pat) = pattern_of(p, at) else {
        return;
    };
    if pat.rows.is_empty() {
        return;
    }
    let cursor = clamped(&pat, s.key_commands.memory.step);
    change(&mut pat, cursor);
    pat.tidy();
    s.key_commands.memory.step = clamped(&pat, cursor);
    if let Some(g) = p.tracks[at.0].regions[at.1].generated.as_mut() {
        g.source = Generator::Pattern(pat);
    }
    p.regenerate(at.0, at.1);
}

fn step(p: &mut Project, s: &mut ViewState, rows: isize, steps: isize) {
    s.key_commands.memory.step_anchor = None;
    let Some(pat) = region(p, s).and_then(|at| pattern_of(p, at)) else {
        return;
    };
    let c = clamped(&pat, s.key_commands.memory.step);
    s.key_commands.memory.step = clamped(
        &pat,
        StepCursor {
            row: c.row.saturating_add_signed(rows),
            step: c.step.saturating_add_signed(steps),
        },
    );
}

/// Empties a row's steps and their values; its settings stay.
fn clear(row: &mut PatternRow) {
    let mut blank = PatternRow::new(row.pitch);
    blank.opts = std::mem::take(&mut row.opts);
    let o = &mut blank.opts;
    (o.gate, o.note, o.octave, o.skip) = Default::default();
    *row = blank;
}

fn insert_row(pat: &mut PatternParams, row: PatternRow) {
    if pat.rows.len() < MAX_ROWS {
        pat.rows.push(row);
    }
}

/// The first pitch above `from` that no row has.
fn next_free(pat: &PatternParams, from: u8) -> u8 {
    (1..=127u8)
        .map(|by| (from.wrapping_add(by)) % 128)
        .find(|&pitch| pat.rows.iter().all(|r| r.pitch != pitch))
        .unwrap_or(from)
}

fn copy_row(p: &mut Project, s: &mut ViewState) {
    let Some(pat) = region(p, s).and_then(|at| pattern_of(p, at)) else {
        return;
    };
    let c = clamped(&pat, s.key_commands.memory.step);
    s.key_commands.memory.row = pat.rows.get(c.row).cloned();
}

fn transpose(p: &mut Project, s: &mut ViewState, by: i32) {
    edit(p, s, |pat, c| {
        let pitch = &mut pat.rows[c.row].pitch;
        *pitch = (i32::from(*pitch) + by).clamp(0, 127) as u8;
    });
}

fn rate(p: &mut Project, s: &mut ViewState, up: bool) {
    use crate::pattern::StepRate as R;
    let order = [
        R::Quarter,
        R::Eighth,
        R::EighthTriplet,
        R::Sixteenth,
        R::SixteenthTriplet,
        R::ThirtySecond,
    ];
    edit(p, s, move |pat, _| {
        let at = order.iter().position(|&r| r == pat.rate).unwrap_or(3);
        let next = if up {
            (at + 1).min(order.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        pat.rate = order[next];
    });
}

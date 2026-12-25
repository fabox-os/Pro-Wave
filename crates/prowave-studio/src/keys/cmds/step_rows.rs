//! Step Sequencer commands for the selection, a row's settings and the pattern's templates.
use super::memory::StepCursor;
use super::naming::ask;
use super::naming::What;
use super::steps::clamped;
use super::steps::edit;
use super::steps::pattern_of;
use super::steps::region;
use super::Reg;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::model::Generator;
pub use crate::model::Project;
use crate::pattern::Direction;
use crate::pattern::PatternParams;
use crate::pattern::PatternRow;
use crate::pattern::MAX_STEPS;
use crate::step_editor::grid::selected;
use crate::step_editor::values::faster;
use crate::ViewState;

const CMD: Modifiers = Modifiers::COMMAND;
const CTRL: Modifiers = Modifiers::CTRL;
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::ALT
};
const SHIFT_CMD: Modifiers = Modifiers { shift: true, ..CMD };
const ALT_CMD: Modifiers = Modifiers { alt: true, ..CMD };
const CTRL_ALT: Modifiers = Modifiers { alt: true, ..CTRL };
const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..CTRL
};
const CTRL_CMD: Modifiers = Modifiers { ctrl: true, ..CMD };
const CTRL_ALT_CMD: Modifiers = Modifiers {
    alt: true,
    ..CTRL_CMD
};
const CTRL_ALT_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..CTRL_ALT
};
const CTRL_SHIFT_CMD: Modifiers = Modifiers {
    shift: true,
    ..CTRL_CMD
};

pub fn add(reg: &mut Reg) {
    selection(reg);
    modes(reg);
    playback(reg);
    loops(reg);
    patterns(reg);
}

fn selection(reg: &mut Reg) {
    reg.cmd("steps.extend_up", "Extend Step Selection Up", |p, s| {
        extend(p, s, -1, 0);
    })
    .key(SHIFT, Key::ArrowUp)
    .repeats();
    reg.cmd("steps.extend_down", "Extend Step Selection Down", |p, s| {
        extend(p, s, 1, 0);
    })
    .key(SHIFT, Key::ArrowDown)
    .repeats();
    reg.cmd("steps.extend_left", "Extend Step Selection Left", |p, s| {
        extend(p, s, 0, -1);
    })
    .key(SHIFT, Key::ArrowLeft)
    .repeats();
    reg.cmd(
        "steps.extend_right",
        "Extend Step Selection Right",
        |p, s| {
            extend(p, s, 0, 1);
        },
    )
    .key(SHIFT, Key::ArrowRight)
    .repeats();
    reg.cmd("steps.repeat", "Repeat Step", repeat)
        .key(CMD, Key::R)
        .repeats();
    reg.cmd("steps.paste_steps", "Paste Steps", |p, s| {
        paste(p, s, |to, from| {
            to.steps = from.steps;
            to.chance = from.chance;
            to.tie = from.tie;
            to.repeat = from.repeat;
            to.opts.gate = from.opts.gate;
            to.opts.note = from.opts.note;
            to.opts.octave = from.opts.octave;
            to.opts.skip = from.opts.skip;
        });
    })
    .key(ALT_SHIFT, Key::V);
    reg.cmd("steps.paste_settings", "Paste Row Settings", |p, s| {
        paste(p, s, |to, from| {
            let o = &mut to.opts;
            o.mute = from.opts.mute;
            o.solo = from.opts.solo;
            o.rate = from.opts.rate;
            o.direction = from.opts.direction;
            o.loop_start = from.opts.loop_start;
            o.loop_end = from.opts.loop_end;
            o.offset = from.opts.offset;
            o.subrows = from.opts.subrows;
        });
    })
    .mac_key(CTRL_ALT_SHIFT, Key::V);
    reg.cmd("steps.rename_row", "Rename Row", |p, s| {
        let Some(pat) = region(p, s).and_then(|at| pattern_of(p, at)) else {
            return;
        };
        if pat.rows.is_empty() {
            return;
        }
        let row = clamped(&pat, s.key_commands.memory.step).row;
        let name = pat.rows[row].opts.name.clone();
        ask(s, What::PatternRow(row), name);
    })
    .key(SHIFT, Key::Enter);
}

fn modes(reg: &mut Reg) {
    reg.cmd("steps.learn", "Learn (Add)", |_, s| {
        s.steps.learn = !s.steps.learn;
    })
    .key(ALT_CMD, Key::L);
    reg.cmd("steps.live_record", "Step Sequencer Live Record", |_, s| {
        s.steps.live = !s.steps.live;
    })
    .key(SHIFT, Key::R);
    reg.cmd("steps.mono", "Mono Mode", |p, s| {
        edit(p, s, |pat, _| {
            pat.mono = !pat.mono;
            pat.make_mono();
        });
    })
    .mac_key(CTRL_SHIFT_CMD, Key::M);
    reg.cmd("steps.mute_row", "Mute Row", |p, s| {
        row(p, s, |r, _| r.opts.mute = !r.opts.mute);
    })
    .mac_key(CTRL_SHIFT, Key::M);
    reg.cmd("steps.solo_row", "Solo Row", |p, s| {
        row(p, s, |r, _| r.opts.solo = !r.opts.solo);
    })
    .mac_key(CTRL_SHIFT, Key::S);
    reg.cmd("steps.row_rate_up", "Increment Row Step Rate", |p, s| {
        row(p, s, |r, rate| {
            r.opts.rate = Some(faster(r.opts.rate.unwrap_or(rate), true))
        });
    })
    .mac_key(CTRL, Key::Equals);
    reg.cmd("steps.row_rate_down", "Decrement Row Step Rate", |p, s| {
        row(p, s, |r, rate| {
            r.opts.rate = Some(faster(r.opts.rate.unwrap_or(rate), false))
        });
    })
    .mac_key(CTRL, Key::Minus);
    reg.cmd("steps.subrows_show", "Show Subrows for Row", |p, s| {
        row(p, s, |r, _| r.opts.subrows = true);
    })
    .mac_key(CTRL_CMD, Key::ArrowRight);
    reg.cmd("steps.subrows_hide", "Hide Subrows for Row", |p, s| {
        row(p, s, |r, _| r.opts.subrows = false);
    })
    .mac_key(CTRL_CMD, Key::ArrowLeft);
    reg.cmd(
        "steps.subrows_show_all",
        "Show Subrows for All Rows",
        |p, s| {
            edit(p, s, |pat, _| {
                pat.rows.iter_mut().for_each(|r| r.opts.subrows = true)
            });
        },
    )
    .mac_key(CTRL_SHIFT_CMD, Key::ArrowRight);
    reg.cmd(
        "steps.subrows_hide_all",
        "Hide Subrows for All Rows",
        |p, s| {
            edit(p, s, |pat, _| {
                pat.rows.iter_mut().for_each(|r| r.opts.subrows = false)
            });
        },
    )
    .mac_key(CTRL_SHIFT_CMD, Key::ArrowLeft);
}

fn playback(reg: &mut Reg) {
    reg.cmd(
        "steps.play_shuffle",
        "Set Pattern Playback Mode to Shuffle",
        |p, s| edit(p, s, |pat, _| pat.direction = Direction::Shuffle),
    )
    .mac_key(CTRL_ALT, Key::Backslash);
    reg.cmd(
        "steps.play_pendulum",
        "Set Pattern Playback Mode to Pendulum",
        |p, s| edit(p, s, |pat, _| pat.direction = Direction::Pendulum),
    )
    .mac_key(CTRL_ALT, Key::Y);
    reg.cmd(
        "steps.play_wander",
        "Set Pattern Playback Mode to Wander",
        |p, s| edit(p, s, |pat, _| pat.direction = Direction::Wander),
    )
    .mac_key(CTRL_ALT, Key::U);
    reg.cmd(
        "steps.row_forward",
        "Set Row Playback Mode to Forward",
        |p, s| direction(p, s, Direction::Forward),
    )
    .mac_key(CTRL, Key::CloseBracket);
    reg.cmd(
        "steps.row_reverse",
        "Set Row Playback Mode to Reverse",
        |p, s| direction(p, s, Direction::Backward),
    )
    .mac_key(CTRL, Key::OpenBracket);
    reg.cmd(
        "steps.row_ping_pong",
        "Set Row Playback Mode to Ping Pong",
        |p, s| direction(p, s, Direction::PingPong),
    )
    .mac_key(CTRL, Key::P);
    reg.cmd(
        "steps.row_shuffle",
        "Set Row Playback Mode to Shuffle",
        |p, s| direction(p, s, Direction::Shuffle),
    )
    .mac_key(CTRL, Key::Backslash);
    reg.cmd(
        "steps.row_pendulum",
        "Set Row Playback Mode to Pendulum",
        |p, s| direction(p, s, Direction::Pendulum),
    )
    .mac_key(CTRL, Key::Y);
    reg.cmd(
        "steps.row_wander",
        "Set Row Playback Mode to Wander",
        |p, s| direction(p, s, Direction::Wander),
    )
    .mac_key(CTRL, Key::U);
    reg.cmd(
        "steps.row_random",
        "Set Row Playback Mode to Random",
        |p, s| direction(p, s, Direction::Random),
    )
    .mac_key(CTRL, Key::J);
}

fn loops(reg: &mut Reg) {
    reg.cmd(
        "steps.loop_start_up",
        "Increment Loop Start for Row",
        |p, s| {
            loop_edge(p, s, 1, 0);
        },
    )
    .mac_key(CTRL_ALT, Key::Equals)
    .repeats();
    reg.cmd(
        "steps.loop_start_down",
        "Decrement Loop Start for Row",
        |p, s| {
            loop_edge(p, s, -1, 0);
        },
    )
    .mac_key(CTRL_ALT, Key::Minus)
    .repeats();
    reg.cmd("steps.loop_end_up", "Increment Loop End for Row", |p, s| {
        loop_edge(p, s, 0, 1);
    })
    .key(ALT_CMD, Key::Equals)
    .repeats();
    reg.cmd(
        "steps.loop_end_down",
        "Decrement Loop End for Row",
        |p, s| {
            loop_edge(p, s, 0, -1);
        },
    )
    .key(ALT_CMD, Key::Minus)
    .repeats();
}

fn patterns(reg: &mut Reg) {
    reg.cmd("steps.browser", "Show/Hide Pattern Browser", |_, s| {
        s.steps.browser = !s.steps.browser;
    })
    .key(ALT_SHIFT, Key::B);
    reg.cmd("steps.save_pattern", "Save Pattern", |p, s| {
        save_as(p, s, false);
    })
    .key(SHIFT_CMD, Key::P);
    reg.cmd("steps.save_template", "Save Pattern Template", |p, s| {
        save_as(p, s, true);
    })
    .key(SHIFT_CMD, Key::T);
    reg.cmd(
        "steps.store_default",
        "Store as Default Pattern Template",
        |p, s| {
            if let Some(pat) = region(p, s).and_then(|at| pattern_of(p, at)) {
                p.extras.pattern_default = Some(pat.template());
            }
        },
    )
    .mac_key(CTRL_ALT_CMD, Key::D);
    reg.cmd(
        "steps.revert_default",
        "Revert to Default Pattern Template",
        revert,
    )
    .mac_key(CTRL_ALT_SHIFT, Key::D);
}

/// Stretches the selection from where it started by moving the cursor.
fn extend(p: &mut Project, s: &mut ViewState, rows: isize, steps: isize) {
    let Some(pat) = region(p, s).and_then(|at| pattern_of(p, at)) else {
        return;
    };
    let m = &mut s.key_commands.memory;
    let from = clamped(&pat, m.step);
    let to = StepCursor {
        row: from.row.saturating_add_signed(rows),
        step: from.step.saturating_add_signed(steps),
    };
    m.step_anchor.get_or_insert(from);
    m.step = clamped(&pat, to);
}

/// Copies the selected steps into the steps that follow and selects the copies.
fn repeat(p: &mut Project, s: &mut ViewState) {
    let (rows, steps) = selected(s);
    let len = steps.1 - steps.0 + 1;
    let mut copied = None;
    edit(p, s, |pat, _| {
        let end = pat.steps.min(MAX_STEPS);
        if steps.1 + 1 >= end {
            return;
        }
        let last = (steps.1 + len).min(end - 1);
        for row in pat.rows.iter_mut().take(rows.1 + 1).skip(rows.0) {
            let from = row.clone();
            for to in steps.1 + 1..=last {
                let k = to - len;
                row.steps[to] = from.steps[k];
                row.chance[to] = from.chance[k];
                row.tie[to] = from.tie[k];
                row.repeat[to] = from.repeat[k];
                row.opts.set_gate(to, from.opts.gate_at(k));
                row.opts.set_note(to, from.opts.note_at(k));
                row.opts.set_octave(to, from.opts.octave_at(k));
                row.opts.set_skip(to, from.opts.skipped(k));
            }
        }
        copied = Some((steps.1 + 1, last));
    });
    if let Some((first, last)) = copied {
        let m = &mut s.key_commands.memory;
        m.step_anchor = Some(StepCursor {
            row: rows.0,
            step: first,
        });
        m.step = StepCursor {
            row: rows.1,
            step: last,
        };
    }
}

/// Changes the row under the cursor; `change` gets the pattern's step rate too.
fn row(
    p: &mut Project,
    s: &mut ViewState,
    change: impl FnOnce(&mut PatternRow, crate::pattern::StepRate),
) {
    edit(p, s, |pat, c| {
        let rate = pat.rate;
        change(&mut pat.rows[c.row], rate);
    });
}

fn direction(p: &mut Project, s: &mut ViewState, d: Direction) {
    row(p, s, |r, _| r.opts.direction = Some(d));
}

/// Takes what `take` picks from the copied row into the row under the cursor.
fn paste(p: &mut Project, s: &mut ViewState, take: fn(&mut PatternRow, PatternRow)) {
    let Some(from) = s.key_commands.memory.row.clone() else {
        return;
    };
    row(p, s, |to, _| take(to, from));
}

fn loop_edge(p: &mut Project, s: &mut ViewState, start: isize, end: isize) {
    edit(p, s, |pat, c| {
        let steps = pat.steps.clamp(1, MAX_STEPS);
        let o = &mut pat.rows[c.row].opts;
        let range = o.loop_range(steps);
        let first = range.start.saturating_add_signed(start).min(range.end - 1);
        let last = range.end.saturating_add_signed(end).clamp(first + 1, steps);
        (o.loop_start, o.loop_end) = (first, last);
    });
}

fn save_as(p: &mut Project, s: &mut ViewState, template: bool) {
    if region(p, s).is_none() {
        return;
    }
    let stem = if template {
        crate::i18n::tr("Template")
    } else {
        crate::i18n::tr("Pattern")
    };
    let name = s.steps.library.free_name(stem);
    ask(s, What::SavePattern(template), name);
}

/// Sets the region to the project's default template, or the built-in one.
fn revert(p: &mut Project, s: &mut ViewState) {
    let Some((t, r)) = region(p, s) else {
        return;
    };
    let drums = crate::step_editor::is_drum_track(&p.tracks[t]);
    let made = p.extras.pattern_default.clone();
    let made = made.unwrap_or_else(|| PatternParams::factory(drums));
    if let Some(g) = p.tracks[t].regions[r].generated.as_mut() {
        g.source = Generator::Pattern(made);
    }
    p.regenerate(t, r);
}

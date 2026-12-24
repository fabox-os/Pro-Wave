//! The pointer in the pattern grid: what a press or a drag on a step sets in the current mode.
use super::edit::velocity_at;
use super::grid::{value_at, Geometry, Gesture, SUB_MODES};
use super::values::{faster, EditMode};
use super::StepView;
use crate::keys::StepCursor;
use crate::pattern::{PatternParams, PatternRow, DEFAULT_VELOCITY};
use crate::ViewState;

/// What the interface saw of the pointer over the grid.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointer {
    /// Where it is, in the units of the [`Geometry`].
    pub at: Option<(f32, f32)>,
    /// The primary button went down since the last call.
    pub pressed: bool,
    pub down: bool,
    /// The secondary button went down since the last call.
    pub sec_pressed: bool,
    pub sec_down: bool,
    pub shift: bool,
    /// The grid is what the pointer is over.
    pub hovered: bool,
}

/// Applies the pointer to `pat`. Returns whether `pat` changed.
pub fn pointer(s: &mut ViewState, input: Pointer, geo: &Geometry, pat: &mut PatternParams) -> bool {
    let Pointer {
        at,
        pressed,
        down,
        sec_pressed,
        sec_down,
        shift,
        hovered,
    } = input;
    let mode = s.steps.mode;
    let mut changed = false;
    let hit = at.and_then(|(x, y)| geo.hit(x, y));
    if let Some((_, y)) = at {
        match s.steps.gesture {
            Some(Gesture::Velocity {
                row,
                step,
                from_y,
                moved,
            }) if down && row < pat.rows.len() => {
                let moved = moved || (y - from_y).abs() > 3.0;
                if moved {
                    let vel = velocity_at(y, geo.cell(row, step));
                    let r = &mut pat.rows[row];
                    changed |= r.steps[step] != vel;
                    r.steps[step] = vel;
                }
                s.steps.gesture = Some(Gesture::Velocity {
                    row,
                    step,
                    from_y,
                    moved,
                });
            }
            Some(Gesture::Value {
                row,
                step,
                mode,
                sub,
            }) if down && row < pat.rows.len() => {
                let cell = match sub {
                    Some(sub) => geo.sub_cell(row, sub, step),
                    None => geo.cell(row, step),
                };
                let value = value_at(mode, y, cell);
                let r = &mut pat.rows[row];
                changed |= mode.get(r, step) != value;
                mode.set(r, step, value);
            }
            _ => {}
        }
    }
    if let (true, Some((r, sub, k))) = (hovered && (pressed || sec_pressed), hit) {
        // A press moves the cursor; with Shift it stretches the selection from it.
        let m = &mut s.key_commands.memory;
        if shift {
            m.step_anchor.get_or_insert(m.step);
        } else {
            m.step_anchor = None;
        }
        m.step = StepCursor { row: r, step: k };
        changed |= press(&mut s.steps, pat, geo, (r, sub, k), at, pressed);
    } else if let (Some((r, None, k)), Some((_, y))) = (hit, at) {
        let vel = pat.rows[r].steps[k];
        if s.steps.gesture == Some(Gesture::Paint) && down && vel == 0 {
            pat.rows[r].steps[k] = if mode == EditMode::OnOff {
                DEFAULT_VELOCITY
            } else {
                velocity_at(y, geo.cell(r, k))
            };
            pat.keep_mono(r, k);
            changed = true;
        } else if s.steps.gesture == Some(Gesture::Erase) && sec_down && vel != 0 {
            pat.rows[r].steps[k] = 0;
            changed = true;
        }
    }
    if !down && !sec_down {
        // Let go: a click on a step that was on, without moving, switches it off.
        if let Some(Gesture::Velocity {
            row,
            step,
            moved: false,
            ..
        }) = s.steps.gesture
        {
            if row < pat.rows.len() && step < pat.rows[row].steps.len() {
                pat.rows[row].steps[step] = 0;
                changed = true;
            }
        }
        s.steps.gesture = None;
    }
    changed
}

/// A press on step `k` of row `r` (or of its value lane `sub`) in the current mode.
fn press(
    v: &mut StepView,
    pat: &mut PatternParams,
    geo: &Geometry,
    (r, sub, k): (usize, Option<usize>, usize),
    at: Option<(f32, f32)>,
    primary: bool,
) -> bool {
    let Some((_, y)) = at else {
        return false;
    };
    let mode = sub.map_or(v.mode, |s| SUB_MODES[s]);
    let steps = geo.steps;
    let row = &mut pat.rows[r];
    let on = row.steps[k] > 0;
    match mode {
        // A click sets where the row's loop ends, a right-click where it starts.
        EditMode::Loop => {
            let range = row.opts.loop_range(steps);
            if primary {
                row.opts.loop_start = range.start.min(k);
                row.opts.loop_end = k + 1;
            } else {
                row.opts.loop_start = k;
                row.opts.loop_end = range.end.max(k + 1);
            }
            true
        }
        EditMode::Offset => {
            let range = row.opts.loop_range(steps);
            row.opts.offset = if primary {
                k.saturating_sub(range.start) % range.len()
            } else {
                0
            };
            true
        }
        EditMode::Rate => {
            row.opts.rate = primary.then(|| faster(row.opts.rate.unwrap_or(pat.rate), true));
            true
        }
        EditMode::Skip => {
            row.opts.set_skip(k, primary && !row.opts.skipped(k));
            true
        }
        EditMode::OnOff | EditMode::Velocity if sub.is_none() => {
            if !primary {
                v.gesture = Some(Gesture::Erase);
                row.steps[k] = 0;
                on
            } else if on && mode == EditMode::Velocity {
                v.gesture = Some(Gesture::Velocity {
                    row: r,
                    step: k,
                    from_y: y,
                    moved: false,
                });
                false
            } else if on {
                v.gesture = Some(Gesture::Erase);
                row.steps[k] = 0;
                true
            } else {
                row.steps[k] = if mode == EditMode::OnOff {
                    DEFAULT_VELOCITY
                } else {
                    velocity_at(y, geo.cell(r, k))
                };
                v.gesture = Some(Gesture::Paint);
                pat.keep_mono(r, k);
                true
            }
        }
        // The other values belong to steps that are on.
        _ if !on => false,
        EditMode::Repeat => {
            row.repeat[k] = if primary { row.repeat[k] % 4 + 1 } else { 1 };
            true
        }
        EditMode::Tie => {
            row.tie[k] = primary && !row.tie[k];
            true
        }
        _ => {
            let cell = sub.map_or_else(|| geo.cell(r, k), |s| geo.sub_cell(r, s, k));
            if primary {
                v.gesture = Some(Gesture::Value {
                    row: r,
                    step: k,
                    mode,
                    sub,
                });
                mode.set(row, k, value_at(mode, y, cell));
            } else {
                let usual = PatternRow::new(row.pitch);
                mode.set(row, k, mode.get(&usual, k));
            }
            true
        }
    }
}

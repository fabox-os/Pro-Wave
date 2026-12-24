//! The pattern grid: a row of steps for each pitch (with its value lanes when they are shown),
//! where each step is, what it shows, the playhead and the selection.
use super::edit::velocity_at;
use super::values::EditMode;
use crate::model::Project;
use crate::pattern::{PatternParams, PatternRow, MAX_STEPS};
use crate::piano_roll::Area;
use crate::ViewState;

/// The height of one value lane under a row.
pub const SUB_H: f32 = 14.0;
/// The values shown in lanes under a row.
pub const SUB_MODES: [EditMode; 4] = [
    EditMode::Velocity,
    EditMode::Gate,
    EditMode::Note,
    EditMode::Chance,
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Gesture {
    /// Switching steps on as the pointer crosses them.
    Paint,
    /// Switching steps off.
    Erase,
    /// Pressed on a step that is on: a drag sets its velocity, a click switches it off.
    Velocity {
        row: usize,
        step: usize,
        from_y: f32,
        moved: bool,
    },
    /// Dragging a step's value by height, in its row (`sub`: in a value lane).
    Value {
        row: usize,
        step: usize,
        mode: EditMode,
        sub: Option<usize>,
    },
}

/// The steps selected: from the anchor to the cursor, or the cursor alone.
pub fn selected(s: &ViewState) -> ((usize, usize), (usize, usize)) {
    let at = s.key_commands.memory.step;
    let from = s.key_commands.memory.step_anchor.unwrap_or(at);
    (
        (from.row.min(at.row), from.row.max(at.row)),
        (from.step.min(at.step), from.step.max(at.step)),
    )
}

/// Where the rows are, in the units of the interface.
#[derive(Clone, Debug)]
pub struct Geometry {
    /// The left edge of the first step.
    pub left: f32,
    /// The top of the first row, after scrolling.
    pub top: f32,
    /// The width of a step.
    pub cw: f32,
    pub row_h: f32,
    /// Each row's top (from the first) and whether it shows its value lanes.
    rows: Vec<(f32, bool)>,
    pub steps: usize,
}

impl Geometry {
    /// The rows of `pat` in a grid `width` wide, rows `row_h` high, its first step's left edge
    /// and first row's top at (0, 0).
    pub fn new(pat: &PatternParams, width: f32, row_h: f32) -> Self {
        let steps = pat.steps.clamp(1, MAX_STEPS);
        let cw = ((width - 12.0) / steps as f32).clamp(10.0, 64.0);
        let mut y = 0.0;
        let rows = pat
            .rows
            .iter()
            .map(|row| {
                let top = y;
                y += row_h + lanes_h(row.opts.subrows);
                (top, row.opts.subrows)
            })
            .collect();
        Self {
            left: 0.0,
            top: 0.0,
            cw,
            row_h,
            rows,
            steps,
        }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The top of row `r`.
    pub fn row_top(&self, r: usize) -> f32 {
        self.top + self.rows[r].0
    }

    /// Whether row `r` shows its value lanes.
    pub fn open(&self, r: usize) -> bool {
        self.rows[r].1
    }

    /// The bottom of row `r` with its lanes.
    pub fn row_bottom(&self, r: usize) -> f32 {
        self.row_top(r) + self.row_h + lanes_h(self.rows[r].1)
    }

    pub fn cell(&self, r: usize, k: usize) -> Area {
        Area::new(
            self.left + k as f32 * self.cw,
            self.row_top(r),
            self.cw,
            self.row_h,
        )
    }

    pub fn sub_cell(&self, r: usize, sub: usize, k: usize) -> Area {
        let cell = self.cell(r, k);
        Area::new(cell.x, cell.bottom() + sub as f32 * SUB_H, self.cw, SUB_H)
    }

    /// The row, lane and step under `(x, y)`.
    pub fn hit(&self, x: f32, y: f32) -> Option<(usize, Option<usize>, usize)> {
        let k = ((x - self.left) / self.cw).floor();
        if k < 0.0 || k as usize >= self.steps {
            return None;
        }
        let y = y - self.top;
        self.rows.iter().enumerate().find_map(|(r, &(top, open))| {
            if y >= top && y < top + self.row_h {
                return Some((r, None, k as usize));
            }
            let sub = ((y - top - self.row_h) / SUB_H).floor();
            (open && sub >= 0.0 && (sub as usize) < SUB_MODES.len()).then_some((
                r,
                Some(sub as usize),
                k as usize,
            ))
        })
    }

    /// The height of all the rows.
    pub fn height(&self) -> f32 {
        self.rows
            .last()
            .map_or(0.0, |&(top, open)| top + self.row_h + lanes_h(open))
    }
}

fn lanes_h(open: bool) -> f32 {
    if open {
        SUB_MODES.len() as f32 * SUB_H
    } else {
        0.0
    }
}

/// The value of `mode` that the height of the pointer in `cell` stands for.
pub fn value_at(mode: EditMode, y: f32, cell: Area) -> i32 {
    let t = ((cell.bottom() - y) / cell.h).clamp(0.0, 1.0);
    let (lo, hi) = mode.range();
    match mode {
        EditMode::Velocity => i32::from(velocity_at(y, cell)),
        EditMode::Gate => ((t * 100.0).round() as i32).max(5),
        EditMode::OnOff | EditMode::Tie | EditMode::Skip => 1,
        _ => lo + (t * (hi - lo) as f32).round() as i32,
    }
}

/// What colour a step's bar takes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone {
    /// The colour of its velocity.
    Velocity(u8),
    /// The colour of a value.
    Value,
    /// A value the step takes from the pattern, not one of its own.
    Usual,
}

/// How full a step is drawn in `mode`, 0 to 1, and its tone.
pub fn level(mode: EditMode, row: &PatternRow, k: usize, gate: f32) -> (f32, Tone) {
    let vel = row.steps[k];
    let (lo, hi) = mode.range();
    let fraction = |v: i32| (v - lo) as f32 / (hi - lo).max(1) as f32;
    match mode {
        EditMode::Chance => (fraction(i32::from(row.chance[k])), Tone::Value),
        EditMode::Gate => match row.opts.gate_at(k) {
            0 => (gate, Tone::Usual),
            percent => (f32::from(percent) / 100.0, Tone::Value),
        },
        EditMode::Note => (fraction(i32::from(row.opts.note_at(k))), Tone::Value),
        EditMode::Octave => (fraction(i32::from(row.opts.octave_at(k))), Tone::Value),
        _ => (f32::from(vel) / 127.0, Tone::Velocity(vel)),
    }
}

/// The offset written on a step in the Note and Octave modes.
pub fn value_text(mode: EditMode, row: &PatternRow, k: usize) -> Option<String> {
    let offset = |v: i8| (v != 0).then(|| format!("{v:+}"));
    match mode {
        EditMode::Note => offset(row.opts.note_at(k)),
        EditMode::Octave => offset(row.opts.octave_at(k)),
        _ => None,
    }
}

/// What a step shows in `mode`, besides its bar.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Step {
    /// The beat it is on is an even one (the grid shades beats in turn).
    pub even_beat: bool,
    /// Inside the row's loop.
    pub looped: bool,
    pub skipped: bool,
    /// Where the row starts its loop, when it starts elsewhere than at its beginning.
    pub offset_mark: bool,
    pub on: bool,
    /// The step is heard (the row sounds and the step is in the loop).
    pub sounds: bool,
}

/// What step `k` of row `r` of `pat` is.
pub fn step_of(pat: &PatternParams, r: usize, k: usize) -> Step {
    let row = &pat.rows[r];
    let per_beat = row.opts.rate.unwrap_or(pat.rate).per_beat().max(1);
    let range = row.opts.loop_range(pat.steps);
    let looped = range.contains(&k);
    Step {
        even_beat: (k / per_beat).is_multiple_of(2),
        looped,
        skipped: row.opts.skipped(k),
        offset_mark: range.len() > 1
            && row.opts.offset > 0
            && k == range.start + row.opts.offset % range.len(),
        on: row.steps[k] > 0,
        sounds: looped && pat.row_sounds(row),
    }
}

/// The steps where a beat or a bar starts, with whether it is a bar.
pub fn beat_lines(
    p: &Project,
    origin: f64,
    pat: &PatternParams,
    steps: usize,
) -> Vec<(usize, bool)> {
    let bar_len = p.bar_len_at(origin);
    let per_beat = pat.rate.per_beat().max(1);
    (0..=steps)
        .filter_map(|k| {
            let at = k as f64 * pat.rate.beats() / bar_len.max(1e-9);
            let bar = (at - at.round()).abs() < 1e-6;
            (bar || k % per_beat == 0).then_some((k, bar))
        })
        .collect()
}

/// The step each row plays now, when the playhead is in region `(ti, ri)`.
pub fn playing(
    p: &Project,
    (ti, ri): (usize, usize),
    pat: &PatternParams,
    steps: usize,
) -> Vec<(usize, usize)> {
    let r = &p.tracks[ti].regions[ri];
    let now = p.position_beats - p.region_start_beats(r);
    if now < 0.0 || now >= p.region_len_beats(r) {
        return Vec::new();
    }
    pat.rows
        .iter()
        .enumerate()
        .filter_map(|(r, row)| {
            let k = pat.row_step_at(row, now).filter(|&k| k < steps)?;
            Some((r, k))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Generator, TrackKind};

    #[test]
    fn the_playing_step_follows_the_playhead_while_it_is_inside_the_region() {
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Instrument);
        let r = p.add_generated_region(t, false, 1.0).expect("a region");
        let pat = match p.tracks[t].regions[r].generated.as_ref().map(|g| &g.source) {
            Some(Generator::Pattern(pat)) => pat.clone(),
            other => panic!("{other:?}"),
        };
        let start = p.region_start_beats(&p.tracks[t].regions[r]);
        // A sixteenth is a quarter of a beat: 1.3 beats in is the sixth step of every row.
        p.position_beats = start + 1.3;
        let at = playing(&p, (t, r), &pat, pat.steps);
        assert_eq!(at.len(), pat.rows.len());
        assert!(at.iter().all(|&(_, k)| k == 5), "{at:?}");
        p.position_beats = start - 0.1;
        assert!(playing(&p, (t, r), &pat, pat.steps).is_empty());
        p.position_beats = start + p.region_len_beats(&p.tracks[t].regions[r]);
        assert!(playing(&p, (t, r), &pat, pat.steps).is_empty());
    }
}

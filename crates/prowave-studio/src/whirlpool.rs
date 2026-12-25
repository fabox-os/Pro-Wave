//! Whirlpool, the cycle area: the strip along the top of the ruler.
//!
//! - A click toggles Cycle mode.
//! - A drag on the middle of the cycle band moves it; a drag on its left or right edge moves that
//!   locator alone; a drag anywhere else in the strip draws a new cycle.
//! - Every position snaps as the Snap menu says (bars, beats, divisions or ticks), not always to
//!   bars.
//!
//! Navigate > Move Locators Forward / Backward by Cycle Length move the whole cycle by its own
//! length.
pub use crate::model::Project;

/// How wide each end of the band reacts as an edge, in points (less on a narrow band, so its
/// middle can still be grabbed).
const EDGE: f32 = 6.0;

/// What a drag in the cycle area does, decided where it began.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Grab {
    /// The whole band: the pointer's beat at the press, and the locators then.
    Move { from: f64, start: f64, end: f64 },
    /// The left locator; the right one stays at `end`.
    Left { end: f64 },
    /// The right locator; the left one stays at `start`.
    Right { start: f64 },
    /// A new cycle from `anchor` (already snapped).
    New { anchor: f64 },
}

/// What a press at `x` (the beat `beat`) begins, for a band drawn from `x0` to `x1`.
pub fn grab_at(
    p: &Project,
    x: f32,
    beat: f64,
    x0: f32,
    x1: f32,
    snap: &dyn Fn(f64) -> f64,
) -> Grab {
    let edge = EDGE.min((x1 - x0) / 3.0).max(0.0);
    let on_band = x >= x0 - edge && x <= x1 + edge && x1 > x0;
    if on_band && (x - x0).abs() <= edge {
        Grab::Left { end: p.cycle_end }
    } else if on_band && (x - x1).abs() <= edge {
        Grab::Right {
            start: p.cycle_start,
        }
    } else if on_band {
        Grab::Move {
            from: beat,
            start: p.cycle_start,
            end: p.cycle_end,
        }
    } else {
        Grab::New {
            anchor: snap(beat).max(0.0),
        }
    }
}

/// The locators a drag begun as `grab` gives with the pointer at `beat`, or `None` while it would
/// make an empty cycle.
pub fn drag_to(grab: Grab, beat: f64, snap: &dyn Fn(f64) -> f64) -> Option<(f64, f64)> {
    let span = |a: f64, b: f64| {
        let (s, e) = (a.min(b).max(0.0), a.max(b).max(0.0));
        (e - s > 1e-6).then_some((s, e))
    };
    match grab {
        Grab::Move { from, start, end } => {
            let s = snap(start + (beat - from)).max(0.0);
            Some((s, s + (end - start)))
        }
        Grab::Left { end } => span(snap(beat), end),
        Grab::Right { start } => span(start, snap(beat)),
        Grab::New { anchor } => span(anchor, snap(beat)),
    }
}

/// Sets the locators of a drag begun as `grab` with the pointer at `beat`. Moving the band
/// leaves Cycle as it was; setting a new range turns it on.
pub fn apply_drag(p: &mut Project, grab: Grab, beat: f64, snap: &dyn Fn(f64) -> f64) {
    if let Some((start, end)) = drag_to(grab, beat, snap) {
        p.cycle_start = start;
        p.cycle_end = end;
        if !matches!(grab, Grab::Move { .. }) {
            p.cycle = true;
        }
    }
}

/// Navigate > Move Locators Forward / Backward by Cycle Length: the cycle moves by its own length
/// (not before the start of the song).
pub fn move_by_length(p: &mut Project, forward: bool) {
    let len = p.cycle_end - p.cycle_start;
    if len <= 0.0 {
        return;
    }
    let start = if forward {
        p.cycle_end
    } else {
        (p.cycle_start - len).max(0.0)
    };
    p.cycle_start = start;
    p.cycle_end = start + len;
}

/// Whether Move Locators Backward by Cycle Length can move the cycle (it is not at the start).
pub fn can_move_back(p: &Project) -> bool {
    p.cycle_start > 1e-9 && p.cycle_end > p.cycle_start
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

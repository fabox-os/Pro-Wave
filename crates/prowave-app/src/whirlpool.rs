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
use crate::model::Project;
use egui::{Rect, Sense, Ui};

/// How wide each end of the band reacts as an edge, in points (less on a narrow band, so its
/// middle can still be grabbed).
const EDGE: f32 = 6.0;

/// What a drag in the cycle area does, decided where it began.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Grab {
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
pub(crate) fn grab_at(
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
pub(crate) fn drag_to(grab: Grab, beat: f64, snap: &dyn Fn(f64) -> f64) -> Option<(f64, f64)> {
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

fn drag_id() -> egui::Id {
    egui::Id::unique(("whirlpool", "drag"))
}

/// The id of the strip's interaction.
fn strip_id() -> egui::Id {
    egui::Id::unique(("whirlpool", "strip"))
}

/// The cycle area's clicks and drags, in `strip` (the top of the ruler). `x_of` and `beat_of`
/// convert between beats and screen x as the Tracks area does; `snap` is its Snap setting.
pub(crate) fn interact(
    ui: &Ui,
    p: &mut Project,
    strip: Rect,
    x_of: &dyn Fn(f64) -> f32,
    beat_of: &dyn Fn(f32) -> f64,
    snap: &dyn Fn(f64) -> f64,
) {
    let resp = ui.interact(strip, strip_id(), Sense::click_and_drag());
    let (x0, x1) = (x_of(p.cycle_start), x_of(p.cycle_end));
    let held: Option<Grab> = ui.ctx().data(|d| d.get_temp(drag_id()));
    // The pointer shows what a drag would do: the edges resize, the middle moves.
    if let Some(pt) = resp.hover_pos() {
        let shown = held.unwrap_or_else(|| grab_at(p, pt.x, beat_of(pt.x), x0, x1, snap));
        let icon = match shown {
            Grab::Left { .. } | Grab::Right { .. } => egui::CursorIcon::ResizeHorizontal,
            Grab::Move { .. } if held.is_some() => egui::CursorIcon::Grabbing,
            Grab::Move { .. } => egui::CursorIcon::Grab,
            Grab::New { .. } => egui::CursorIcon::Default,
        };
        if icon != egui::CursorIcon::Default {
            ui.ctx().set_cursor_icon(icon);
        }
    }
    if resp.drag_started() {
        // Where the button went down, not where the drag was recognised a few points later.
        let from = ui
            .input(|i| i.pointer.press_origin())
            .or(resp.interact_pointer_pos());
        if let Some(pt) = from {
            let grab = grab_at(p, pt.x, beat_of(pt.x), x0, x1, snap);
            ui.ctx().data_mut(|d| d.insert_temp(drag_id(), grab));
        }
    }
    let held: Option<Grab> = ui.ctx().data(|d| d.get_temp(drag_id()));
    if let (Some(grab), true, Some(pt)) = (held, resp.dragged(), resp.interact_pointer_pos()) {
        if let Some((start, end)) = drag_to(grab, beat_of(pt.x), snap) {
            p.cycle_start = start;
            p.cycle_end = end;
            // Moving the band leaves Cycle as it was; setting a new range turns it on.
            if !matches!(grab, Grab::Move { .. }) {
                p.cycle = true;
            }
        }
    }
    if resp.drag_stopped() {
        ui.ctx().data_mut(|d| d.remove::<Grab>(drag_id()));
    }
    if resp.clicked() {
        p.cycle = !p.cycle;
    }
}

/// Navigate > Move Locators Forward / Backward by Cycle Length: the cycle moves by its own length
/// (not before the start of the song).
pub(crate) fn move_by_length(p: &mut Project, forward: bool) {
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
pub(crate) fn can_move_back(p: &Project) -> bool {
    p.cycle_start > 1e-9 && p.cycle_end > p.cycle_start
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars(b: f64) -> f64 {
        (b / 4.0).round() * 4.0
    }

    fn p() -> Project {
        let mut p = Project::empty();
        p.cycle_start = 8.0;
        p.cycle_end = 16.0;
        p
    }

    #[test]
    fn a_press_on_the_edges_the_middle_or_outside_begins_the_right_drag() {
        let p = p();
        // The band is drawn from x 80 to x 160 (10 points a beat).
        let at = |x: f32| grab_at(&p, x, f64::from(x) / 10.0, 80.0, 160.0, &bars);
        assert!(matches!(at(82.0), Grab::Left { end } if end == 16.0));
        assert!(matches!(at(158.0), Grab::Right { start } if start == 8.0));
        assert!(matches!(at(120.0), Grab::Move { from, .. } if (from - 12.0).abs() < 1e-9));
        assert!(matches!(at(30.0), Grab::New { anchor } if anchor == 4.0));
        // A band too narrow to have edges and a middle gives the middle to a press inside it.
        let mut q = p.clone();
        q.cycle_end = 8.5;
        assert!(matches!(
            grab_at(&q, 84.0, 8.4, 80.0, 85.0, &bars),
            Grab::Left { .. } | Grab::Move { .. } | Grab::Right { .. }
        ));
    }

    #[test]
    fn dragging_moves_resizes_or_draws_and_never_makes_an_empty_cycle() {
        let grab = Grab::Move {
            from: 12.0,
            start: 8.0,
            end: 16.0,
        };
        // Moved 5 beats right and snapped to the bar: 8 + 5 = 13 -> 12, so the length stays 8.
        assert_eq!(drag_to(grab, 17.0, &bars), Some((12.0, 20.0)));
        // Never before the start of the song.
        assert_eq!(drag_to(grab, -40.0, &bars), Some((0.0, 8.0)));
        assert_eq!(
            drag_to(Grab::Left { end: 16.0 }, 3.0, &bars),
            Some((4.0, 16.0))
        );
        assert_eq!(
            drag_to(Grab::Right { start: 8.0 }, 30.0, &bars),
            Some((8.0, 32.0))
        );
        // A drag that crosses the other locator swaps them.
        assert_eq!(
            drag_to(Grab::Left { end: 16.0 }, 24.0, &bars),
            Some((16.0, 24.0))
        );
        assert_eq!(
            drag_to(Grab::New { anchor: 8.0 }, 1.0, &bars),
            Some((0.0, 8.0))
        );
        // Nothing: both locators would be at the same place.
        assert_eq!(drag_to(Grab::New { anchor: 8.0 }, 9.0, &bars), None);
        assert_eq!(drag_to(Grab::Right { start: 8.0 }, 8.5, &bars), None);
    }

    #[test]
    fn move_locators_by_cycle_length_goes_forward_and_back_but_not_before_the_start() {
        let mut p = p();
        move_by_length(&mut p, true);
        assert_eq!((p.cycle_start, p.cycle_end), (16.0, 24.0));
        move_by_length(&mut p, false);
        move_by_length(&mut p, false);
        assert_eq!((p.cycle_start, p.cycle_end), (0.0, 8.0));
        assert!(!can_move_back(&p), "at the start");
        move_by_length(&mut p, false);
        assert_eq!((p.cycle_start, p.cycle_end), (0.0, 8.0), "stays");
        p.cycle_end = 0.0;
        assert!(!can_move_back(&p));
        let before = (p.cycle_start, p.cycle_end);
        move_by_length(&mut p, true);
        assert_eq!(
            (p.cycle_start, p.cycle_end),
            before,
            "an empty cycle has no length"
        );
    }
}

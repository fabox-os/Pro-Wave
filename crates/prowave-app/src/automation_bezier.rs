//! The two Bezier handles of an automation stretch (Logic: the handles of an automation curve)
//! in the Automation editor. A Shift-drag on a stretch's diamond gives it handles; they are
//! then dragged, and a double-click or right-click on one takes them away.

use egui::{pos2, Color32, Painter, Pos2, Stroke};
use prowave_engine::Handles;

use crate::model::AutoPoint;

/// Where handle `which` (0: by the first point, 1: by the second) of the stretch `a`..`b` is,
/// in lane beats and values.
pub fn handle_at(a: &AutoPoint, b: &AutoPoint, which: u8) -> Option<(f64, f32)> {
    let h = a.handles?;
    let (x, y) = if which == 0 {
        (h.x1, h.y1)
    } else {
        (h.x2, h.y2)
    };
    Some((
        a.beat + (b.beat - a.beat) * f64::from(x),
        a.value + (b.value - a.value) * y,
    ))
}

/// Draws the handles of the stretch: a line from each point to its handle.
pub fn draw(
    g: &Painter,
    a: &AutoPoint,
    b: &AutoPoint,
    to_pos: &dyn Fn(f64, f32) -> Pos2,
    color: Color32,
    held: Option<u8>,
) {
    for which in 0..2u8 {
        let Some((beat, value)) = handle_at(a, b, which) else {
            return;
        };
        let at = to_pos(beat, value);
        let end = if which == 0 { a } else { b };
        g.line_segment([to_pos(end.beat, end.value), at], Stroke::new(1.0, color));
        let fill = if held == Some(which) {
            Color32::WHITE
        } else {
            color
        };
        g.rect_filled(
            egui::Rect::from_center_size(pos2(at.x, at.y), egui::vec2(6.0, 6.0)),
            1.0,
            fill,
        );
    }
}

/// The handle of the stretch within `reach` pixels of `pos`.
pub fn near(
    a: &AutoPoint,
    b: &AutoPoint,
    to_pos: &dyn Fn(f64, f32) -> Pos2,
    pos: Pos2,
    reach: f32,
) -> Option<u8> {
    (0..2u8).find(|&which| {
        handle_at(a, b, which).is_some_and(|(beat, v)| to_pos(beat, v).distance(pos) <= reach)
    })
}

/// Moves handle `which` of the stretch `a`..`b` to lane beat and value `(beat, value)`.
pub fn move_to(a: &mut AutoPoint, b: &AutoPoint, which: u8, beat: f64, value: f32) {
    let Some(mut h) = a.handles else {
        return;
    };
    let span = b.beat - a.beat;
    let rise = b.value - a.value;
    if span <= 0.0 || rise == 0.0 {
        return;
    }
    let x = ((beat - a.beat) / span) as f32;
    let y = (value - a.value) / rise;
    if which == 0 {
        (h.x1, h.y1) = (x, y);
    } else {
        (h.x2, h.y2) = (x, y);
    }
    a.handles = Some(h.sanitized());
}

/// Gives the stretch handles that keep the bend it has: they start where the bent curve is at
/// a third and two thirds of its time.
pub fn from_bend(a: &AutoPoint) -> Handles {
    let at = |t: f32| a.shape(t);
    Handles {
        x1: 1.0 / 3.0,
        y1: at(1.0 / 3.0),
        x2: 2.0 / 3.0,
        y2: at(2.0 / 3.0),
    }
    .sanitized()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_are_moved_in_the_stretchs_own_box_and_stay_inside_it() {
        let mut a = AutoPoint::new(2.0, -20.0);
        let b = AutoPoint::new(4.0, 0.0);
        a.handles = Some(from_bend(&a));
        assert_eq!(a.handles, Some(Handles::LINE));
        move_to(&mut a, &b, 0, 3.0, -5.0);
        let h = a.handles.unwrap_or(Handles::LINE);
        assert!((h.x1 - 0.5).abs() < 1e-5 && (h.y1 - 0.75).abs() < 1e-5);
        assert_eq!(handle_at(&a, &b, 0), Some((3.0, -5.0)));
        // Dragged outside the box, it stays on its edge.
        move_to(&mut a, &b, 1, 9.0, 30.0);
        let h = a.handles.unwrap_or(Handles::LINE);
        assert_eq!((h.x2, h.y2), (1.0, 1.0));
    }
}

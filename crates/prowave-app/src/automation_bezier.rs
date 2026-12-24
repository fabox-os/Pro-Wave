//! Drawing the two Bezier handles of an automation stretch in the Automation editor; where
//! they are and how they move is [`prowave_studio::automation_bezier`].

use egui::{pos2, Color32, Painter, Pos2, Stroke};
pub use prowave_studio::automation_bezier::*;

use crate::model::AutoPoint;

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

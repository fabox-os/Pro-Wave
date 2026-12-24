//! The Score's marks, painted with egui shapes.
use super::marks::{Align, Ink, Mark, Shape as Glyph};
use super::{INK, STAFF_INK};
use crate::widgets::TEXT_DIM;
use egui::{
    epaint::CubicBezierShape, pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape,
    Stroke,
};

fn colour(ink: Ink) -> Color32 {
    match ink {
        Ink::Note | Ink::RulerText => INK,
        Ink::Staff => STAFF_INK,
        Ink::Dim | Ink::RulerTick => TEXT_DIM,
        Ink::Chord => Color32::from_rgb(0x8f, 0xd8, 0xd4),
        Ink::Playhead => Color32::from_rgb(0xff, 0xd0, 0x40),
        Ink::Ruler => Color32::from_gray(0x3a),
    }
}

/// Paints `marks` in order: those that scroll under the clefs with `gs`, the rest with `g`.
pub(super) fn paint(g: &Painter, gs: &Painter, marks: &[Mark]) {
    let at = |p: (f32, f32)| pos2(p.0, p.1);
    for mark in marks {
        let g = if mark.clipped { gs } else { g };
        let color = colour(mark.ink);
        match &mark.shape {
            Glyph::Rect(a) => {
                let rect = Rect::from_min_size(pos2(a.x, a.y), vec2(a.w, a.h));
                g.rect_filled(rect, 0.0, color);
            }
            Glyph::Line { from, to, width } => {
                g.line_segment([at(*from), at(*to)], Stroke::new(*width, color));
            }
            Glyph::Polyline { points, width } => {
                let points: Vec<Pos2> = points.iter().map(|&p| at(p)).collect();
                g.add(Shape::line(points, Stroke::new(*width, color)));
            }
            Glyph::Curve { points, width } => {
                g.add(Shape::CubicBezier(CubicBezierShape::from_points_stroke(
                    points.map(at),
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new(*width, color),
                )));
            }
            Glyph::Circle { at: c, radius } => {
                g.circle_filled(at(*c), *radius, color);
            }
            Glyph::Oval {
                at: c,
                rx,
                ry,
                stroke,
            } => {
                let radius = vec2(*rx, *ry);
                g.add(match stroke {
                    None => Shape::ellipse_filled(at(*c), radius, color),
                    Some(w) => Shape::ellipse_stroke(at(*c), radius, Stroke::new(*w, color)),
                });
            }
            Glyph::Text {
                at: c,
                align,
                size,
                text,
            } => {
                let align = match align {
                    Align::LeftCenter => Align2::LEFT_CENTER,
                    Align::Center => Align2::CENTER_CENTER,
                    Align::RightCenter => Align2::RIGHT_CENTER,
                    Align::RightBottom => Align2::RIGHT_BOTTOM,
                };
                g.text(at(*c), align, text, FontId::proportional(*size), color);
            }
        }
    }
}

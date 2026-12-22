//! The Score's glyphs, drawn with egui shapes.
use super::layout::{Accidental, NoteItem, RestItem};
use super::view::Staves;
use super::{HALF, INK, SPACE, STAFF_INK};
use crate::model::Forced;
use crate::score_engrave::{bottom_step, Prim};
use egui::{epaint::CubicBezierShape, pos2, vec2, Color32, Pos2, Rect, Shape, Stroke};

pub(super) fn draw_accidental(g: &egui::Painter, lay: &Staves, x: f32, n: &NoteItem) {
    let y = lay.y(n.staff, n.step);
    match n.accidental {
        Some(Accidental::Sharp) => sharp(g, pos2(x - 13.0, y)),
        Some(Accidental::Flat) => flat(g, pos2(x - 12.0, y)),
        Some(Accidental::Natural) => natural(g, pos2(x - 12.0, y)),
        None => {}
    }
}

pub(super) fn draw_shape(g: &egui::Painter, shape: Prim) {
    let at = |p: (f32, f32)| pos2(p.0, p.1);
    let line = |from, to, width, color| {
        g.line_segment([at(from), at(to)], Stroke::new(width, color));
    };
    match shape {
        Prim::Head { at: c, filled } => {
            let radius = vec2(5.6, 4.2);
            g.add(if filled {
                Shape::ellipse_filled(at(c), radius, INK)
            } else {
                Shape::ellipse_stroke(at(c), radius, Stroke::new(1.6, INK))
            });
        }
        Prim::Ledger { from, to } => line(from, to, 1.0, STAFF_INK),
        Prim::Stem { from, to } => line(from, to, 1.2, INK),
        Prim::Flag { from, to } => line(from, to, 1.6, INK),
        Prim::Beam {
            from,
            to,
            thickness,
        } => line(from, to, thickness, INK),
        Prim::Dot { at: c } => {
            g.circle_filled(at(c), 1.6, INK);
        }
    }
}

/// A curved line between two notes of the same pitch.
pub(super) fn draw_tie(g: &egui::Painter, lay: &Staves, x0: f32, x1: f32, n: &NoteItem) {
    let y = lay.y(n.staff, n.step);
    // Opposite the stem, so it stays clear of it.
    let below = match n.score.tie {
        Forced::Up => false,
        Forced::Down => true,
        Forced::Auto => n.step < bottom_step(n.staff) + 4,
    };
    let dy = if below { 6.0 } else { -6.0 };
    let (a, b) = (pos2(x0 + 6.0, y + dy * 0.6), pos2(x1 - 6.0, y + dy * 0.6));
    if b.x <= a.x {
        return;
    }
    let sag = dy * 1.4;
    g.add(Shape::CubicBezier(CubicBezierShape::from_points_stroke(
        [
            a,
            pos2(a.x + (b.x - a.x) * 0.25, a.y + sag),
            pos2(a.x + (b.x - a.x) * 0.75, a.y + sag),
            b,
        ],
        false,
        Color32::TRANSPARENT,
        Stroke::new(1.3, INK),
    )));
}

pub(super) fn draw_rest(g: &egui::Painter, lay: &Staves, x: f32, r: &RestItem) {
    let bottom = bottom_step(r.staff);
    let line = |k: i32| lay.y(r.staff, bottom + 2 * k); // line 0 (bottom) .. 4 (top)
    let v = r.value;
    if v >= 4.0 - 1e-3 {
        // A whole rest hangs from the fourth line.
        g.rect_filled(
            Rect::from_min_size(pos2(x - 5.0, line(3)), vec2(10.0, HALF)),
            0.0,
            INK,
        );
    } else if v >= 2.0 - 1e-3 {
        // A half rest sits on the middle line.
        g.rect_filled(
            Rect::from_min_size(pos2(x - 5.0, line(2) - HALF), vec2(10.0, HALF)),
            0.0,
            INK,
        );
    } else if v >= 1.0 - 1e-3 {
        // A quarter rest: a zigzag down the middle of the staff.
        let top = line(3);
        let pts = vec![
            pos2(x - 2.0, top),
            pos2(x + 3.0, top + SPACE * 0.55),
            pos2(x - 3.0, top + SPACE * 1.1),
            pos2(x + 3.0, top + SPACE * 1.7),
            pos2(x - 1.0, top + SPACE * 2.2),
            pos2(x - 3.0, top + SPACE * 2.0),
            pos2(x + 1.0, top + SPACE * 2.6),
        ];
        g.add(Shape::line(pts, Stroke::new(1.6, INK)));
    } else {
        // Eighth and sixteenth rests: a slanted stroke with a dot for each flag.
        let flags = if v <= 0.25 + 1e-3 { 2 } else { 1 };
        let top = line(3) - 1.0;
        g.line_segment(
            [
                pos2(x + 3.0, top),
                pos2(x - 2.0, top + SPACE * (1.5 + 0.8 * (flags - 1) as f32)),
            ],
            Stroke::new(1.3, INK),
        );
        for f in 0..flags {
            g.circle_filled(
                pos2(x - 2.5 - f as f32 * 1.5, top + 3.0 + f as f32 * 6.0),
                1.9,
                INK,
            );
        }
    }
}

/// A sharp sign centred at `c`.
pub(super) fn sharp(g: &egui::Painter, c: Pos2) {
    let stroke = Stroke::new(1.1, INK);
    for dx in [-1.8, 1.8] {
        g.line_segment([c + vec2(dx, -6.0), c + vec2(dx, 6.0)], stroke);
    }
    for dy in [-1.8, 1.8] {
        g.line_segment(
            [c + vec2(-4.0, dy + 1.0), c + vec2(4.0, dy - 1.0)],
            Stroke::new(2.0, INK),
        );
    }
}

/// A flat sign centred at `c`: a stem and a belly.
pub(super) fn flat(g: &egui::Painter, c: Pos2) {
    let stroke = Stroke::new(1.2, INK);
    g.line_segment([c + vec2(-2.0, -7.0), c + vec2(-2.0, 3.5)], stroke);
    g.add(Shape::CubicBezier(CubicBezierShape::from_points_stroke(
        [
            c + vec2(-2.0, 3.5),
            c + vec2(5.5, 0.5),
            c + vec2(4.5, -4.5),
            c + vec2(-2.0, -1.0),
        ],
        false,
        Color32::TRANSPARENT,
        stroke,
    )));
}

/// A natural sign centred at `c`.
pub(super) fn natural(g: &egui::Painter, c: Pos2) {
    let stroke = Stroke::new(1.1, INK);
    g.line_segment([c + vec2(-2.5, -7.0), c + vec2(-2.5, 3.0)], stroke);
    g.line_segment([c + vec2(2.5, -3.0), c + vec2(2.5, 7.0)], stroke);
    g.line_segment(
        [c + vec2(-2.5, 3.0), c + vec2(2.5, 1.5)],
        Stroke::new(2.0, INK),
    );
    g.line_segment(
        [c + vec2(-2.5, -1.5), c + vec2(2.5, -3.0)],
        Stroke::new(2.0, INK),
    );
}

pub(super) fn curve(g: &egui::Painter, pts: [Pos2; 4], stroke: Stroke) {
    g.add(Shape::CubicBezier(CubicBezierShape::from_points_stroke(
        pts,
        false,
        Color32::TRANSPARENT,
        stroke,
    )));
}

/// The curves of the treble clef, in staff spaces from the G line: the tail below the staff,
/// the long stroke up to the top, the hump, the big loop round the G line and the small curl
/// inside it. Also what File > Print draws.
pub(crate) const TREBLE_CLEF: [[(f32, f32); 4]; 6] = [
    [(-0.9, 3.0), (-0.5, 3.9), (0.5, 3.8), (0.4, 2.6)],
    [(0.4, 2.6), (0.2, 0.0), (-0.4, -1.8), (0.1, -3.4)],
    [(0.1, -3.4), (0.6, -5.0), (1.4, -4.4), (1.0, -3.0)],
    [(1.0, -3.0), (0.4, -1.2), (-1.6, -0.2), (-1.4, 1.3)],
    [(-1.4, 1.3), (-1.0, 2.6), (1.6, 2.4), (1.3, 0.6)],
    [(1.3, 0.6), (1.0, -0.6), (-0.5, -0.7), (-0.3, 0.3)],
];
/// The curves of the bass clef, in staff spaces from the F line.
pub(crate) const BASS_CLEF: [[(f32, f32); 4]; 2] = [
    [(-0.7, 0.0), (0.0, -1.9), (2.0, -1.4), (1.8, 0.5)],
    [(1.8, 0.5), (1.5, 2.3), (0.4, 3.0), (-1.0, 3.8)],
];

/// The treble clef, curled round the G line, which is where `at` is.
pub(super) fn treble_clef(g: &egui::Painter, at: Pos2) {
    let stroke = Stroke::new(1.8, INK);
    let p = |(x, y): (f32, f32)| at + vec2(x, y) * SPACE;
    for points in TREBLE_CLEF {
        curve(g, points.map(p), stroke);
    }
    g.circle_filled(p(TREBLE_CLEF[0][0]), 1.8, INK);
}

/// The bass clef, with its dot on the F line, which is where `at` is.
pub(super) fn bass_clef(g: &egui::Painter, at: Pos2) {
    let stroke = Stroke::new(1.9, INK);
    let p = |(x, y): (f32, f32)| at + vec2(x, y) * SPACE;
    g.circle_filled(p((-0.7, 0.0)), 0.62 * SPACE, INK);
    for points in BASS_CLEF {
        curve(g, points.map(p), stroke);
    }
    for dy in [-0.65, 0.65] {
        g.circle_filled(p((2.45, dy)), 0.28 * SPACE, INK);
    }
}

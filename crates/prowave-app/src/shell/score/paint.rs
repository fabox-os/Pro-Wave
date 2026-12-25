//! Painting a score: the paper the region's bars are on, the sheet the studio composes, and
//! over it the braces, the selected note and its duration bar.

use gpui::Rgba;
use prowave_studio::piano_roll::Area as Rect;
use prowave_studio::score::marks::{Align, Ink, Mark, Shape};
use prowave_studio::score::sheet::Sheet;
use prowave_studio::score::SPACE;
use prowave_ui_kit::Theme;

use super::super::canvas::{Area, Canvas};

/// The tilt of a note head, in radians, as engraved music draws it.
const TILT: f32 = -0.33;

fn area(a: Rect) -> Area {
    Area::new(a.x, a.y, a.w.max(0.0), a.h.max(0.0))
}

fn colour(ink: Ink, t: &Theme) -> Rgba {
    match ink {
        Ink::Note | Ink::RulerText => t.score_ink,
        Ink::Staff => t.score_staff,
        Ink::Dim | Ink::RulerTick => t.score_dim,
        Ink::Chord => t.score_chord,
        Ink::Playhead => t.score_playhead,
        Ink::Ruler => t.score_ruler,
    }
}

/// A straight line along an axis as a rectangle on whole pixels, so that it stays sharp.
fn straight(c: &mut Canvas, from: (f32, f32), to: (f32, f32), width: f32, color: Rgba) {
    let point = c.point;
    let snap = |v: f32| (v * point).round() / point;
    let thick = (width * point).round().max(1.0) / point;
    let a = if from.1 == to.1 {
        let x = from.0.min(to.0);
        Area::new(x, snap(from.1 - thick / 2.0), (to.0 - from.0).abs(), thick)
    } else {
        let y = from.1.min(to.1);
        Area::new(snap(from.0 - thick / 2.0), y, thick, (to.1 - from.1).abs())
    };
    c.rect(a, color);
}

fn mark(c: &mut Canvas, m: &Mark, t: &Theme) {
    let color = colour(m.ink, t);
    match &m.shape {
        Shape::Rect(a) => c.rect(area(*a), color),
        &Shape::Line { from, to, width } => {
            if from.0 == to.0 || from.1 == to.1 {
                straight(c, from, to, width, color);
            } else if width >= 3.0 {
                // A sloped beam: its ends stand upright, along the stems.
                let h = width / 2.0;
                c.polygon(
                    &[
                        (from.0, from.1 - h),
                        (to.0, to.1 - h),
                        (to.0, to.1 + h),
                        (from.0, from.1 + h),
                    ],
                    color,
                );
            } else {
                c.line(&[from, to], width, color);
            }
        }
        Shape::Polyline { points, width } => c.line(points, *width, color),
        &Shape::Curve { points, width } => c.cubic(points, width, color),
        &Shape::Circle { at, radius } => {
            let a = Area::new(at.0 - radius, at.1 - radius, 2.0 * radius, 2.0 * radius);
            c.round(a, radius, color);
        }
        &Shape::Oval { at, rx, ry, stroke } => c.ellipse(at, (rx, ry), TILT, stroke, color),
        Shape::Text {
            at,
            align,
            size,
            text,
        } => {
            let (x, y) = *at;
            let (left, middle) = match align {
                Align::LeftCenter => (x, y),
                Align::Center => (x - c.width_of(text, *size) / 2.0, y),
                Align::RightCenter => (x - c.width_of(text, *size), y),
                Align::RightBottom => (x - c.width_of(text, *size), y - size * 0.65),
            };
            c.text(left, middle, *size, color, text);
        }
    }
}

/// The brace that joins the two staves of a grand staff, at the left of the staff lines.
fn brace(c: &mut Canvas, x: f32, top: f32, bottom: f32, color: Rgba) {
    let middle = (top + bottom) / 2.0;
    let quarter = (bottom - top) / 4.0;
    for (end, way) in [(top, 1.0), (bottom, -1.0)] {
        let by = |v: f32| end + way * v;
        c.cubic(
            [
                (x + 4.0, end),
                (x - 0.5, by(quarter * 0.4)),
                (x + 6.0, by(quarter * 1.5)),
                (x, middle),
            ],
            1.8,
            color,
        );
    }
}

/// Paints `sheet` over the canvas `whole`, with the duration bar of the selected note.
pub(super) fn sheet(
    c: &mut Canvas,
    sheet: &Sheet,
    whole: Area,
    selected: Option<((usize, usize), usize)>,
    bar: Option<prowave_studio::score::pointer::DurationBar>,
    t: &Theme,
) {
    c.rect(whole, t.score_ground);
    for &paper in &sheet.papers {
        c.rect(area(paper), t.score_paper);
    }
    for m in sheet.marks.iter().filter(|m| !m.clipped) {
        mark(c, m, t);
    }
    for row in &sheet.targets.rows {
        let top = row.lay.treble_bottom - 4.0 * SPACE;
        brace(c, whole.x + 1.5, top, row.lay.bass_bottom, t.score_ink);
    }
    // Notes that scrolled under the signatures are not drawn over them.
    let mut score = sheet.score;
    score.w = (score.right() - sheet.clear).max(0.0);
    score.x = sheet.clear;
    c.clip(area(score), |c| {
        for m in sheet.marks.iter().filter(|m| m.clipped) {
            mark(c, m, t);
        }
        let heads = sheet.targets.heads.iter();
        for head in heads.filter(|h| Some((h.region, h.note)) == selected) {
            c.ellipse(head.at, (5.8, 4.4), TILT, None, t.score_selected);
        }
        if let Some(bar) = bar {
            let (long, handle) = bar.areas();
            c.round(area(long), 1.5, t.score_duration);
            c.round(area(handle).shrunk(2.0, 1.0), 1.0, t.score_duration);
        }
    });
}

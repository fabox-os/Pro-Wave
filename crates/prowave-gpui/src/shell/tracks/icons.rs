//! The track icons, painted: the art is the studio's (`track_art`).

use gpui::{canvas, IntoElement, Rgba, Styled};
use prowave_document::rgb::Rgb;
use prowave_document::track_icons::IconKind;
use prowave_studio::track_art::{self, Ink};
use prowave_ui_kit::dp;

use crate::shell::canvas::{colour, Area, Canvas};

struct Brush<'a, 'b>(&'a mut Canvas<'b>);

fn towards(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let at = |a: f32, b: f32| a + (b - a) * t;
    Rgba {
        r: at(a.r, b.r),
        g: at(a.g, b.g),
        b: at(a.b, b.b),
        a: 1.0,
    }
}

fn area(min: (f32, f32), max: (f32, f32)) -> Area {
    Area::new(min.0, min.1, max.0 - min.0, max.1 - min.1)
}

impl Ink for Brush<'_, '_> {
    fn shaded(&mut self, pts: &[(f32, f32)], top: Rgb, bottom: Rgb) {
        self.0.shaded(pts, colour(top), colour(bottom));
    }

    fn flat(&mut self, pts: &[(f32, f32)], ink: Rgb) {
        self.0.polygon(pts, colour(ink));
    }

    fn tile(&mut self, min: (f32, f32), max: (f32, f32), radius: f32, ink: Rgb) {
        self.0.round(area(min, max), radius, colour(ink));
    }

    fn frame(&mut self, min: (f32, f32), max: (f32, f32), radius: f32, width: f32, ink: Rgb) {
        let a = area(min, max);
        let half = width / 2.0;
        let around = Area::new(a.x - half, a.y - half, a.w + width, a.h + width);
        self.0.outline(around, radius + half, width, colour(ink));
    }

    /// The gradient from the spot to the edge, as a few rings of growing colour.
    fn radial(&mut self, spot: (f32, f32), ring: &[(f32, f32)], inner: Rgb, outer: Rgb) {
        const RINGS: usize = 4;
        let (inner, outer) = (colour(inner), colour(outer));
        for k in 0..RINGS {
            let t = 1.0 - k as f32 / RINGS as f32;
            let points: Vec<(f32, f32)> = ring
                .iter()
                .map(|&(x, y)| (spot.0 + (x - spot.0) * t, spot.1 + (y - spot.1) * t))
                .collect();
            let mix = k as f32 / (RINGS - 1) as f32;
            self.0.polygon(&points, towards(outer, inner, mix));
        }
    }

    fn sideways(&mut self, xs: [f32; 3], (y0, y1): (f32, f32), inks: [Rgb; 3]) {
        for i in 0..2 {
            let half = Area::new(xs[i], y0, xs[i + 1] - xs[i], y1 - y0);
            self.0.across(half, colour(inks[i]), colour(inks[i + 1]));
        }
    }

    fn stroke(&mut self, pts: &[(f32, f32)], width: f32, ink: Rgb) {
        self.0.line(pts, width, colour(ink));
    }
}

/// The icon `kind`, `side` points square.
pub(in crate::shell) fn icon(kind: IconKind, side: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            let mut canvas = Canvas::new(window, cx, bounds.origin);
            let half = f32::from(bounds.size.width) / canvas.point / 2.0;
            track_art::draw(&mut Brush(&mut canvas), (half, half), 2.0 * half, kind);
        },
    )
    .size(dp(side))
    .flex_shrink_0()
}

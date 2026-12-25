//! Track icons: small shaded instrument illustrations in the style of Logic Pro's track icons
//! (drum kit, Drummer tile, electric guitar and bass, synth on an X stand, wooden vintage keys,
//! black piano, condenser microphone, audio waveform, violin, default note tile).
//!
//! Original vector drawings (no Apple artwork): every icon is designed on a 36×36 box and
//! scaled to the target rect. The shapes are handed to an [`Ink`], which the interface draws
//! with its own painter.

mod instruments;
mod tiles;

use crate::rgb::Rgb;
use crate::track_icons::IconKind;

/// What draws an icon. Points are in the coordinates of the drawing surface.
pub trait Ink {
    /// A convex or star-shaped polygon shaded from `top` at its highest point to `bottom` at its
    /// lowest, with smooth edges.
    fn shaded(&mut self, pts: &[(f32, f32)], top: Rgb, bottom: Rgb);
    /// A convex polygon of one colour.
    fn flat(&mut self, pts: &[(f32, f32)], colour: Rgb);
    /// A rounded rectangle from `min` to `max`.
    fn tile(&mut self, min: (f32, f32), max: (f32, f32), radius: f32, colour: Rgb);
    /// The outline of a rounded rectangle, the line centred on its edge.
    fn frame(&mut self, min: (f32, f32), max: (f32, f32), radius: f32, width: f32, colour: Rgb);
    /// The closed shape `ring`, shaded from `inner` at `spot` to `outer` at its edge.
    fn radial(&mut self, spot: (f32, f32), ring: &[(f32, f32)], inner: Rgb, outer: Rgb);
    /// The rectangle between `ys` shaded across through the three columns `xs`.
    fn sideways(&mut self, xs: [f32; 3], ys: (f32, f32), colours: [Rgb; 3]);
    /// An open line through `pts`.
    fn stroke(&mut self, pts: &[(f32, f32)], width: f32, colour: Rgb);
}

/// Draws the icon `kind` centred on `centre`, in a square `side` wide.
pub fn draw<I: Ink>(ink: &mut I, centre: (f32, f32), side: f32, kind: IconKind) {
    let p = &mut Pen {
        g: ink,
        c: centre,
        s: (side / 36.0).max(0.2),
    };
    use instruments as of;
    match kind {
        IconKind::Note => tiles::note_tile(p),
        IconKind::Waveform => tiles::waveform(p),
        IconKind::DrumKit => of::drum_kit(p),
        IconKind::DrummerTile => tiles::drummer_tile(p),
        IconKind::Piano => of::piano(p),
        IconKind::WoodKeys => of::wood_keys(p),
        IconKind::Synth => of::synth(p),
        IconKind::Bass => of::guitar(p, true),
        IconKind::Guitar => of::guitar(p, false),
        IconKind::Mic => of::mic(p),
        IconKind::Strings => of::violin(p),
        IconKind::Aux => tiles::aux(p),
        IconKind::Folder => tiles::folder(p),
        IconKind::Vca => tiles::vca(p),
        IconKind::ExternalMidi => tiles::external_midi(p),
    }
}

const WHITE: Rgb = Rgb(255, 255, 255);

const fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb(r, g, b)
}

/// Drawing context: design coordinates are a 36×36 box centred on `c`, scaled by `s`.
struct Pen<'a, I: Ink> {
    g: &'a mut I,
    c: (f32, f32),
    s: f32,
}

impl<I: Ink> Pen<'_, I> {
    fn p(&self, x: f32, y: f32) -> (f32, f32) {
        (self.c.0 + x * self.s, self.c.1 + y * self.s)
    }

    fn points(&self, pts: &[(f32, f32)]) -> Vec<(f32, f32)> {
        pts.iter().map(|&(x, y)| self.p(x, y)).collect()
    }

    /// Convex or star-shaped polygon with a vertical gradient.
    fn poly(&mut self, pts: &[(f32, f32)], top: Rgb, bottom: Rgb) {
        if pts.len() < 3 {
            return;
        }
        let pts = self.points(pts);
        self.g.shaded(&pts, top, bottom);
    }

    fn flat(&mut self, pts: &[(f32, f32)], colour: Rgb) {
        let pts = self.points(pts);
        self.g.flat(&pts, colour);
    }

    /// A rounded tile `size` wide and high on the centre of the box.
    fn tile(&mut self, size: (f32, f32), radius: f32, colour: Rgb) {
        let (min, max) = (
            self.p(-size.0 / 2.0, -size.1 / 2.0),
            self.p(size.0 / 2.0, size.1 / 2.0),
        );
        self.g.tile(min, max, radius * self.s, colour);
    }

    fn frame(&mut self, size: (f32, f32), radius: f32, width: f32, colour: Rgb) {
        let (min, max) = (
            self.p(-size.0 / 2.0, -size.1 / 2.0),
            self.p(size.0 / 2.0, size.1 / 2.0),
        );
        self.g
            .frame(min, max, radius * self.s, width * self.s, colour);
    }

    fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, top: Rgb, bottom: Rgb) {
        self.poly(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], top, bottom);
    }

    /// Horizontal gradient (left → right), for metal and cylinders.
    #[allow(clippy::too_many_arguments)]
    fn rect_h(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, left: Rgb, mid: Rgb, right: Rgb) {
        let xm = (x0 + x1) * 0.4 + x0 * 0.2;
        let xs = [self.p(x0, 0.0).0, self.p(xm, 0.0).0, self.p(x1, 0.0).0];
        let ys = (self.p(0.0, y0).1, self.p(0.0, y1).1);
        self.g.sideways(xs, ys, [left, mid, right]);
    }

    /// Points of an ellipse, `n` around.
    fn ring(&self, cx: f32, cy: f32, rx: f32, ry: f32, n: u32) -> Vec<(f32, f32)> {
        (0..n)
            .map(|i| {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                self.p(cx + a.cos() * rx, cy + a.sin() * ry)
            })
            .collect()
    }

    /// Ellipse with a radial gradient whose bright spot sits up and to the left.
    fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, inner: Rgb, outer: Rgb) {
        let spot = self.p(cx - rx * 0.25, cy - ry * 0.3);
        let ring = self.ring(cx, cy, rx, ry, 28);
        self.g.radial(spot, &ring, inner, outer);
    }

    fn ellipse_stroke(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, w: f32, col: Rgb) {
        let mut pts = self.ring(cx, cy, rx, ry, 28);
        pts.push(pts[0]);
        self.g.stroke(&pts, w * self.s, col);
    }

    fn line(&mut self, pts: &[(f32, f32)], w: f32, col: Rgb) {
        let pts = self.points(pts);
        self.g.stroke(&pts, w * self.s, col);
    }
}

/// Rotates design points around `pivot` by `deg` (clockwise on screen) and scales by `k`.
fn rot(pts: &[(f32, f32)], pivot: (f32, f32), deg: f32, k: f32) -> Vec<(f32, f32)> {
    let (s, c) = deg.to_radians().sin_cos();
    pts.iter()
        .map(|(x, y)| (pivot.0 + (x * c - y * s) * k, pivot.1 + (x * s + y * c) * k))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::rot;

    #[test]
    fn rotation_keeps_distances() {
        let pts = rot(&[(0.0, -10.0)], (0.0, 0.0), 90.0, 1.0);
        assert!(
            (pts[0].0 - 10.0).abs() < 1e-4 && pts[0].1.abs() < 1e-4,
            "{pts:?}"
        );
    }
}

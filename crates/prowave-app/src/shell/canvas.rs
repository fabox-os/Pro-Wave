//! Painting on a canvas in points: the shapes and text of the lanes, the ruler and the track
//! icons. Coordinates start at the canvas's own top left.

use gpui::{
    fill, linear_color_stop, linear_gradient, point, px, quad, size, App, BorderStyle, Bounds,
    ContentMask, Corners, Edges, PathBuilder, Pixels, Point, Rgba, SharedString, TextAlign,
    TextRun, Window,
};
use prowave_document::rgb::Rgb;
use prowave_ui_kit::FONT_FAMILY;

/// The colour of a document colour, opaque.
pub(crate) fn colour(c: Rgb) -> Rgba {
    Rgba {
        r: f32::from(c.0) / 255.0,
        g: f32::from(c.1) / 255.0,
        b: f32::from(c.2) / 255.0,
        a: 1.0,
    }
}

/// `color` at `alpha`.
pub(crate) fn alpha(color: Rgba, alpha: f32) -> Rgba {
    Rgba { a: alpha, ..color }
}

pub(crate) const WHITE: Rgba = Rgba {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};
pub(crate) const BLACK: Rgba = Rgba {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// A rectangle in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn intersect(&self, other: &Area) -> Area {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        Area {
            x,
            y,
            w: (self.right().min(other.right()) - x).max(0.0),
            h: (self.bottom().min(other.bottom()) - y).max(0.0),
        }
    }

    pub fn empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }

    /// Drawn in by `x` points at each side and `y` above and below.
    pub fn shrunk(&self, x: f32, y: f32) -> Area {
        Area::new(self.x + x, self.y + y, self.w - 2.0 * x, self.h - 2.0 * y)
    }
}

/// A canvas being painted.
pub(crate) struct Canvas<'a> {
    pub window: &'a mut Window,
    pub cx: &'a mut App,
    origin: Point<Pixels>,
    /// Pixels in a point.
    pub point: f32,
}

impl<'a> Canvas<'a> {
    pub fn new(window: &'a mut Window, cx: &'a mut App, origin: Point<Pixels>) -> Self {
        let point = f32::from(window.rem_size()) / 16.0;
        Self {
            window,
            cx,
            origin,
            point,
        }
    }

    /// What can be seen of the canvas.
    pub fn seen(&self) -> Area {
        let mask = self.window.content_mask().bounds;
        let p = self.point;
        Area::new(
            f32::from(mask.origin.x - self.origin.x) / p,
            f32::from(mask.origin.y - self.origin.y) / p,
            f32::from(mask.size.width) / p,
            f32::from(mask.size.height) / p,
        )
    }

    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        self.origin + point(px(x * self.point), px(y * self.point))
    }

    pub fn bounds(&self, a: Area) -> Bounds<Pixels> {
        Bounds {
            origin: self.at(a.x, a.y),
            size: size(px(a.w * self.point), px(a.h * self.point)),
        }
    }

    pub fn rect(&mut self, a: Area, color: Rgba) {
        if !a.empty() {
            let bounds = self.bounds(a);
            self.window.paint_quad(fill(bounds, color));
        }
    }

    /// A rectangle with corners of `radius`: top left, top right, bottom right, bottom left.
    pub fn corners(&mut self, a: Area, radius: [f32; 4], color: Rgba) {
        if a.empty() {
            return;
        }
        let mut face = fill(self.bounds(a), color);
        let at = |r: f32| px(r * self.point);
        face.corner_radii = Corners {
            top_left: at(radius[0]),
            top_right: at(radius[1]),
            bottom_right: at(radius[2]),
            bottom_left: at(radius[3]),
        };
        self.window.paint_quad(face);
    }

    pub fn round(&mut self, a: Area, radius: f32, color: Rgba) {
        self.corners(a, [radius; 4], color);
    }

    /// The outline of a rounded rectangle, `width` points thick, inside `a`.
    pub fn outline(&mut self, a: Area, radius: f32, width: f32, color: Rgba) {
        if a.empty() {
            return;
        }
        let bounds = self.bounds(a);
        self.window.paint_quad(quad(
            bounds,
            px(radius * self.point),
            gpui::transparent_black(),
            Edges::all(px(width * self.point)),
            color,
            BorderStyle::Solid,
        ));
    }

    /// A rounded rectangle with a line of one point inside its edge, as one primitive.
    pub fn framed(&mut self, a: Area, radius: f32, face: Rgba, edge: Rgba) {
        if a.empty() {
            return;
        }
        let bounds = self.bounds(a);
        self.window.paint_quad(quad(
            bounds,
            px(radius * self.point),
            face,
            Edges::all(px(self.point)),
            edge,
            BorderStyle::Solid,
        ));
    }

    /// A filled polygon.
    pub fn polygon(&mut self, points: &[(f32, f32)], color: impl Into<gpui::Background>) {
        let Some((&first, rest)) = points.split_first() else {
            return;
        };
        let mut path = PathBuilder::fill();
        path.move_to(self.at(first.0, first.1));
        for &(x, y) in rest {
            path.line_to(self.at(x, y));
        }
        path.close();
        // It only fails on coordinates that are not numbers: nothing is drawn then.
        if let Ok(path) = path.build() {
            self.window.paint_path(path, color);
        }
    }

    /// A polygon shaded from `top` at its highest point to `bottom` at its lowest.
    pub fn shaded(&mut self, points: &[(f32, f32)], top: Rgba, bottom: Rgba) {
        let paint = linear_gradient(
            180.0,
            linear_color_stop(top, 0.0),
            linear_color_stop(bottom, 1.0),
        );
        self.polygon(points, paint);
    }

    /// A rectangle shaded from `left` to `right`.
    pub fn across(&mut self, a: Area, left: Rgba, right: Rgba) {
        if a.empty() {
            return;
        }
        let paint = linear_gradient(
            90.0,
            linear_color_stop(left, 0.0),
            linear_color_stop(right, 1.0),
        );
        let bounds = self.bounds(a);
        self.window.paint_quad(fill(bounds, paint));
    }

    /// A line through `points`, `width` points thick.
    pub fn line(&mut self, points: &[(f32, f32)], width: f32, color: Rgba) {
        let Some((&first, rest)) = points.split_first() else {
            return;
        };
        let mut path = PathBuilder::stroke(px(width * self.point));
        path.move_to(self.at(first.0, first.1));
        for &(x, y) in rest {
            path.line_to(self.at(x, y));
        }
        if let Ok(path) = path.build() {
            self.window.paint_path(path, color);
        }
    }

    /// An ellipse of radii `rx` and `ry` tilted by `tilt` radians: filled, or an outline
    /// `stroke` points wide.
    pub fn ellipse(
        &mut self,
        (x, y): (f32, f32),
        (rx, ry): (f32, f32),
        tilt: f32,
        stroke: Option<f32>,
        color: Rgba,
    ) {
        // The control points of a quarter circle drawn as one cubic curve.
        const K: f32 = 0.552_285;
        let (sin, cos) = tilt.sin_cos();
        let origin = self.origin;
        let point_px = self.point;
        let at = |dx: f32, dy: f32| {
            let (dx, dy) = (dx * rx, dy * ry);
            origin
                + point(
                    px((x + dx * cos - dy * sin) * point_px),
                    px((y + dx * sin + dy * cos) * point_px),
                )
        };
        let mut path = match stroke {
            Some(width) => PathBuilder::stroke(px(width * point_px)),
            None => PathBuilder::fill(),
        };
        path.move_to(at(1.0, 0.0));
        path.cubic_bezier_to(at(0.0, 1.0), at(1.0, K), at(K, 1.0));
        path.cubic_bezier_to(at(-1.0, 0.0), at(-K, 1.0), at(-1.0, K));
        path.cubic_bezier_to(at(0.0, -1.0), at(-1.0, -K), at(-K, -1.0));
        path.cubic_bezier_to(at(1.0, 0.0), at(K, -1.0), at(1.0, -K));
        path.close();
        if let Ok(path) = path.build() {
            self.window.paint_path(path, color);
        }
    }

    /// A cubic curve from the first point to the last, `width` points thick.
    pub fn cubic(&mut self, p: [(f32, f32); 4], width: f32, color: Rgba) {
        let mut path = PathBuilder::stroke(px(width * self.point));
        path.move_to(self.at(p[0].0, p[0].1));
        path.cubic_bezier_to(
            self.at(p[3].0, p[3].1),
            self.at(p[1].0, p[1].1),
            self.at(p[2].0, p[2].1),
        );
        if let Ok(path) = path.build() {
            self.window.paint_path(path, color);
        }
    }

    fn shape(&mut self, text: &str, size: f32, color: Rgba) -> gpui::ShapedLine {
        let text: SharedString = text.replace('\n', " ").into();
        let run = TextRun {
            len: text.len(),
            font: gpui::font(FONT_FAMILY),
            color: color.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let size = px(size * self.point);
        self.window
            .text_system()
            .shape_line(text, size, &[run], None)
    }

    /// How wide `text` is at `size` points.
    pub fn width_of(&mut self, text: &str, size: f32) -> f32 {
        let line = self.shape(text, size, WHITE);
        f32::from(line.width) / self.point
    }

    /// A line of text of `size` points whose left edge is at `x` and middle at `y`. Returns its
    /// width.
    pub fn text(&mut self, x: f32, y: f32, size: f32, color: Rgba, text: &str) -> f32 {
        let line = self.shape(text, size, color);
        let height = size * 1.3;
        let origin = self.at(x, y - height / 2.0);
        let line_height = px(height * self.point);
        // Text is only lost, not the frame, when the glyphs cannot be drawn.
        let _ = line.paint(
            origin,
            line_height,
            TextAlign::Left,
            None,
            self.window,
            self.cx,
        );
        f32::from(line.width) / self.point
    }

    /// [`Canvas::text`] ending at `right`.
    pub fn text_right(&mut self, right: f32, y: f32, size: f32, color: Rgba, text: &str) {
        let width = self.width_of(text, size);
        self.text(right - width, y, size, color, text);
    }

    /// Paints with everything outside `a` cut away.
    pub fn clip(&mut self, a: Area, paint: impl FnOnce(&mut Canvas)) {
        let mask = ContentMask {
            bounds: self.bounds(a),
        };
        let (origin, point, cx) = (self.origin, self.point, &mut *self.cx);
        self.window.with_content_mask(Some(mask), |window| {
            paint(&mut Canvas {
                window,
                cx,
                origin,
                point,
            });
        });
    }

    /// Paints a group of its own above what is painted: its shapes and text keep their order
    /// against the other groups.
    pub fn layer(&mut self, paint: impl FnOnce(&mut Canvas)) {
        let (origin, point, cx) = (self.origin, self.point, &mut *self.cx);
        self.window.paint_layer(|window| {
            paint(&mut Canvas {
                window,
                cx,
                origin,
                point,
            });
        });
    }
}

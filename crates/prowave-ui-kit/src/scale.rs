//! One scale for the whole interface. GPUI has no zoom, so every length is a number of points
//! turned into rem units by [`dp`], painters included through [`Painter`], and
//! [`set_ui_scale`] changes what a rem is.

use gpui::{
    fill, linear_color_stop, linear_gradient, point, px, quad, rems, size, BorderStyle, Bounds,
    PathBuilder, Pixels, Point, Rems, Rgba, Styled, Window,
};

/// The rem size at 100 %.
const REM: f32 = 16.0;

/// A length of `points` points that follows the interface scale.
pub fn dp(points: f32) -> Rems {
    rems(points / REM)
}

/// Sets the interface scale of a window: 1.0 is 100 %.
pub fn set_ui_scale(window: &mut Window, scale: f32) {
    window.set_rem_size(px(REM * scale));
}

/// Scaled borders, which GPUI's own `border_1` and friends are not.
pub trait DpStyled: Styled {
    fn border_t_dp(mut self, points: f32) -> Self {
        self.style().border_widths.top = Some(dp(points).into());
        self
    }

    fn border_b_dp(mut self, points: f32) -> Self {
        self.style().border_widths.bottom = Some(dp(points).into());
        self
    }

    fn border_l_dp(mut self, points: f32) -> Self {
        self.style().border_widths.left = Some(dp(points).into());
        self
    }

    fn border_r_dp(mut self, points: f32) -> Self {
        self.style().border_widths.right = Some(dp(points).into());
        self
    }

    fn border_dp(self, points: f32) -> Self {
        self.border_t_dp(points)
            .border_b_dp(points)
            .border_l_dp(points)
            .border_r_dp(points)
    }
}

impl<T: Styled> DpStyled for T {}

/// Paints in points inside `bounds` (a canvas), at the window's scale. Coordinates start at the
/// top left of `bounds`.
pub struct Painter<'a> {
    window: &'a mut Window,
    bounds: Bounds<Pixels>,
    point: f32,
}

impl<'a> Painter<'a> {
    pub fn new(window: &'a mut Window, bounds: Bounds<Pixels>) -> Self {
        let point = f32::from(window.rem_size()) / REM;
        Self {
            window,
            bounds,
            point,
        }
    }

    /// The width and height of the area, in points.
    pub fn size(&self) -> (f32, f32) {
        (
            f32::from(self.bounds.size.width) / self.point,
            f32::from(self.bounds.size.height) / self.point,
        )
    }

    fn area(&self, x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        let at = |v: f32| px(v * self.point);
        Bounds {
            origin: self.bounds.origin + point(at(x), at(y)),
            size: size(at(w), at(h)),
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgba) {
        let area = self.area(x, y, w, h);
        self.window.paint_quad(fill(area, color));
    }

    /// A rectangle with rounded corners, shaded from the first colour at the top to the second
    /// at the bottom.
    pub fn shaded(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, shade: (Rgba, Rgba)) {
        let area = self.area(x, y, w, h);
        let paint = linear_gradient(
            180.0,
            linear_color_stop(shade.0, 0.0),
            linear_color_stop(shade.1, 1.0),
        );
        let mut face = fill(area, paint);
        face.corner_radii = px(radius * self.point).into();
        self.window.paint_quad(face);
    }

    /// A disc of radius `r` centred on (`x`, `y`).
    pub fn disc(&mut self, x: f32, y: f32, r: f32, color: Rgba) {
        self.round(x - r, y - r, 2.0 * r, 2.0 * r, r, color);
    }

    /// A straight line `width` points thick.
    pub fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32, color: Rgba) {
        self.path(&[from, to], width, color);
    }

    /// A line through `points`, `width` wide.
    pub fn polyline(&mut self, points: &[(f32, f32)], width: f32, color: Rgba) {
        self.path(points, width, color);
    }

    /// An arc of radius `r` round `centre`. The angles it runs between are in degrees, clockwise
    /// from 12 o'clock; nothing is drawn when they are equal.
    pub fn arc(&mut self, centre: (f32, f32), r: f32, angles: (f32, f32), width: f32, color: Rgba) {
        let ((x, y), (from, to)) = (centre, angles);
        let sweep = to - from;
        if sweep.abs() < 0.5 {
            return;
        }
        let steps = (sweep.abs() / 6.0).ceil() as usize;
        let points: Vec<_> = (0..=steps)
            .map(|i| {
                let angle = from + sweep * i as f32 / steps as f32;
                let (sin, cos) = angle.to_radians().sin_cos();
                (x + sin * r, y - cos * r)
            })
            .collect();
        self.path(&points, width, color);
    }

    fn at(&self, (x, y): (f32, f32)) -> Point<Pixels> {
        self.bounds.origin + point(px(x * self.point), px(y * self.point))
    }

    /// A line through `points`, `width` points thick.
    fn path(&mut self, points: &[(f32, f32)], width: f32, color: Rgba) {
        let Some((&first, rest)) = points.split_first() else {
            return;
        };
        let mut path = PathBuilder::stroke(px(width * self.point));
        path.move_to(self.at(first));
        for &p in rest {
            path.line_to(self.at(p));
        }
        // It only fails on coordinates that are not numbers: nothing is drawn then.
        if let Ok(path) = path.build() {
            self.window.paint_path(path, color);
        }
    }

    /// A rectangle with rounded corners.
    pub fn round(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Rgba) {
        let area = self.area(x, y, w, h);
        let radius = px(radius * self.point);
        self.window.paint_quad(quad(
            area,
            radius,
            color,
            px(0.0),
            color,
            BorderStyle::Solid,
        ));
    }
}

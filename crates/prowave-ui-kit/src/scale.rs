//! One scale for the whole interface. GPUI has no zoom, so every length is a number of points
//! turned into rem units by [`dp`], painters included through [`Painter`], and
//! [`set_ui_scale`] changes what a rem is.

use gpui::{
    fill, point, px, quad, rems, size, BorderStyle, Bounds, Pixels, Rems, Rgba, Styled, Window,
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

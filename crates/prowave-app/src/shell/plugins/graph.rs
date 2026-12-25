//! The graphs of the faces: a canvas in points, the well a graph sits in, its grid, curves and
//! bars. A face draws with these; the handles over a graph are the kit's `Node`.

use gpui::{
    canvas, div, App, Bounds, InteractiveElement, ParentElement, Pixels, Rgba, SharedString,
    Styled, Window,
};
use prowave_ui_kit::{dp, Theme};

use crate::shell::canvas::{alpha, Area, Canvas};

/// A graph `w` by `h` points named `name`, painted by `paint`, with `over` (nodes, labels of
/// their own) laid on top of it.
pub(super) fn graph(
    name: SharedString,
    (w, h): (f32, f32),
    paint: impl Fn(&mut Canvas, Area, Theme) + 'static,
    over: impl IntoIterator<Item = gpui::AnyElement>,
) -> gpui::Stateful<gpui::Div> {
    let surface = canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
            let theme = *cx.global::<Theme>();
            let mut c = Canvas::new(window, cx, bounds.origin);
            let area = Area::new(0.0, 0.0, w, h);
            c.clip(area, |c| paint(c, area, theme));
        },
    )
    .absolute()
    .size_full();
    let selector = name.clone();
    div()
        .id(name)
        .debug_selector(move || selector.to_string())
        .relative()
        .flex_shrink_0()
        .w(dp(w))
        .h(dp(h))
        .child(surface)
        .children(over)
}

/// The well a graph sits in.
pub(super) fn well(c: &mut Canvas, a: Area, theme: Theme) {
    c.framed(a, 5.0, theme.plugin_well, theme.plugin_line);
}

/// Lines across `a` at these fractions of its width and of its height.
pub(super) fn grid(c: &mut Canvas, a: Area, xs: &[f32], ys: &[f32], color: Rgba) {
    for x in xs {
        c.rect(Area::new(a.x + a.w * x, a.y, 1.0, a.h), color);
    }
    for y in ys {
        c.rect(Area::new(a.x, a.y + a.h * y, a.w, 1.0), color);
    }
}

/// The points of a curve across `a`: at `steps + 1` places, `height` gives the point's place
/// from the top, 0 to 1, of the place `0..=1` across.
pub(super) fn curve(a: Area, steps: usize, height: impl Fn(f32) -> f32) -> Vec<(f32, f32)> {
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps.max(1) as f32;
            (a.x + a.w * t, a.y + a.h * height(t).clamp(0.0, 1.0))
        })
        .collect()
}

/// Fills between `points` and the level `base`, on either side of it: one shape, which costs a
/// small part of a strip for each step.
pub(super) fn area_under(c: &mut Canvas, points: &[(f32, f32)], base: f32, color: Rgba) {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return;
    };
    let mut shape = points.to_vec();
    shape.extend([(last.0, base), (first.0, base)]);
    c.polygon(&shape, color);
}

/// A meter of the gain reduction, `range` dB of it, falling from the top of `a`.
pub(super) fn reduction_bar(c: &mut Canvas, a: Area, reduction: f32, range: f32, color: Rgba) {
    c.round(a, 2.0, crate::shell::canvas::BLACK);
    let amount = reduction.clamp(0.0, range) / range.max(1.0);
    if amount > 0.0 {
        c.round(Area::new(a.x, a.y, a.w, a.h * amount), 2.0, color);
    }
}

/// A faint wash of `color`.
pub(super) fn wash(color: Rgba) -> Rgba {
    alpha(color, 0.10)
}

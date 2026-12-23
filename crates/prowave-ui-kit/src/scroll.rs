//! Scrolling: the scrollbars GPUI does not draw, and an area that has them.
//!
//! The scrolling itself is GPUI's (`overflow_scroll` with a [`ScrollHandle`]); a scrollbar reads
//! the handle and moves it. Draw a scrollbar after what it scrolls, so that it knows this
//! frame's size. It shows only while the content does not fit.

use std::rc::Rc;

use gpui::{
    canvas, div, px, quad, size, App, BorderStyle, Bounds, DispatchPhase, ElementId, Entity,
    Hitbox, HitboxBehavior, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, RenderOnce, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Window,
};

use crate::control::point_of;
use crate::{dp, Metrics, Theme};

/// The way a scrollbar scrolls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollAxis {
    Vertical,
    Horizontal,
}

impl ScrollAxis {
    fn of(self, p: Point<Pixels>) -> Pixels {
        match self {
            ScrollAxis::Vertical => p.y,
            ScrollAxis::Horizontal => p.x,
        }
    }

    fn length(self, bounds: Bounds<Pixels>) -> Pixels {
        match self {
            ScrollAxis::Vertical => bounds.size.height,
            ScrollAxis::Horizontal => bounds.size.width,
        }
    }
}

/// Where the thumb is on a track: how far from its start, and how long.
fn thumb(track: f32, view: f32, most: f32, at: f32, least: f32) -> Option<(f32, f32)> {
    if most <= 0.5 || track <= 0.0 || view <= 0.0 {
        return None;
    }
    let length = (track * view / (view + most)).max(least).min(track);
    let from = (track - length) * (at / most).clamp(0.0, 1.0);
    Some((from, length))
}

/// Takes the position a scrollbar asks for, in points.
type ScrollTo = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// What a scrollbar scrolls.
#[derive(Clone)]
enum Source {
    /// GPUI's own scrolling.
    Handle(ScrollHandle),
    /// A view that keeps its position itself, all in points.
    Position {
        view: f32,
        most: f32,
        at: f32,
        to: ScrollTo,
    },
}

impl Source {
    /// What shows, how far it can scroll and where it is, in pixels.
    fn extent(&self, axis: ScrollAxis, point: f32) -> (Pixels, Pixels, Pixels) {
        match self {
            Source::Handle(handle) => (
                axis.length(handle.bounds()),
                axis.of(handle.max_offset()),
                -axis.of(handle.offset()),
            ),
            Source::Position { view, most, at, .. } => {
                (px(view * point), px(most * point), px(at * point))
            }
        }
    }

    fn move_to(&self, axis: ScrollAxis, to: Pixels, window: &mut Window, cx: &mut App) {
        match self {
            Source::Handle(handle) => scroll_to(handle, axis, to),
            Source::Position { most, to: tell, .. } => {
                let point = point_of(window);
                tell(
                    (f32::from(to) / point).clamp(0.0, most.max(0.0)),
                    window,
                    cx,
                );
            }
        }
    }
}

/// Moves `handle` along `axis` to `to` pixels from the start.
fn scroll_to(handle: &ScrollHandle, axis: ScrollAxis, to: Pixels) {
    let most = axis.of(handle.max_offset());
    let to = -to.max(Pixels::ZERO).min(most);
    let mut offset = handle.offset();
    match axis {
        ScrollAxis::Vertical => offset.y = to,
        ScrollAxis::Horizontal => offset.x = to,
    }
    handle.set_offset(offset);
}

/// What the scrollbar last drew.
#[derive(Clone, Default)]
struct Drawn {
    hitbox: Option<Hitbox>,
    thumb: Option<(Pixels, Pixels)>,
}

/// A scrollbar on the right or bottom edge of its parent, which must be `relative`.
#[derive(IntoElement)]
pub struct Scrollbar {
    id: ElementId,
    source: Source,
    axis: ScrollAxis,
    /// Room left at its far end, for the corner two scrollbars share.
    short: f32,
}

/// The scrollbar of what `handle` scrolls along `axis`.
pub fn scrollbar(id: impl Into<ElementId>, handle: &ScrollHandle, axis: ScrollAxis) -> Scrollbar {
    Scrollbar {
        id: id.into(),
        source: Source::Handle(handle.clone()),
        axis,
        short: 0.0,
    }
}

/// The scrollbar of a view that keeps its position itself: `view` points of `view + most` show,
/// from `at`; `to` is told where the user moves it.
pub fn scrollbar_at(
    id: impl Into<ElementId>,
    axis: ScrollAxis,
    (view, most, at): (f32, f32, f32),
    to: impl Fn(f32, &mut Window, &mut App) + 'static,
) -> Scrollbar {
    Scrollbar {
        id: id.into(),
        source: Source::Position {
            view,
            most,
            at,
            to: Rc::new(to),
        },
        axis,
        short: 0.0,
    }
}

impl Scrollbar {
    /// Stops `points` short of the far end of its edge.
    pub fn short_by(mut self, points: f32) -> Self {
        self.short = points;
        self
    }
}

impl RenderOnce for Scrollbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (theme, m) = (*cx.global::<Theme>(), *cx.global::<Metrics>());
        // Where on the thumb it was taken hold of.
        let held: Entity<Option<Pixels>> = window.use_keyed_state(self.id.clone(), cx, |_, _| None);
        let (source, axis) = (self.source, self.axis);
        let read = source.clone();
        let bar = canvas(
            move |bounds, window, _| {
                let point = point_of(window);
                let (view, most, at) = read.extent(axis, point);
                let (view, most, at) = (f32::from(view), f32::from(most), f32::from(at));
                let track = f32::from(axis.length(bounds));
                let least = m.thumb_min * point;
                let thumb = thumb(track, view, most, at, least).map(|(a, b)| (px(a), px(b)));
                // The track takes presses from what is under it, not the wheel.
                let hitbox = thumb
                    .map(|_| window.insert_hitbox(bounds, HitboxBehavior::BlockMouseExceptScroll));
                Drawn { hitbox, thumb }
            },
            move |bounds, drawn, window, cx| {
                paint_thumb(bounds, &drawn, axis, held.read(cx).is_some(), theme, window);
                listen(bounds, drawn, &source, axis, held.clone(), window);
            },
        )
        .size_full();
        let selector = self.id.clone();
        let strip = div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            .absolute()
            .child(bar);
        let width = dp(m.scrollbar_w);
        let short = dp(self.short);
        match axis {
            ScrollAxis::Vertical => strip.top_0().bottom(short).right_0().w(width),
            ScrollAxis::Horizontal => strip.left_0().right(short).bottom_0().h(width),
        }
    }
}

fn paint_thumb(
    bounds: Bounds<Pixels>,
    drawn: &Drawn,
    axis: ScrollAxis,
    dragged: bool,
    theme: Theme,
    window: &mut Window,
) {
    let (Some(hitbox), Some((from, length))) = (&drawn.hitbox, drawn.thumb) else {
        return;
    };
    let point = point_of(window);
    let lit = dragged || hitbox.is_hovered(window);
    let gap = px(2.0 * point);
    let color = gpui::Rgba {
        a: if lit { 0.95 } else { 0.6 },
        ..theme.scroll_thumb
    };
    let area = match axis {
        ScrollAxis::Vertical => Bounds::new(
            bounds.origin + gpui::point(gap, from + gap),
            size(bounds.size.width - gap * 2.0, length - gap * 2.0),
        ),
        ScrollAxis::Horizontal => Bounds::new(
            bounds.origin + gpui::point(from + gap, gap),
            size(length - gap * 2.0, bounds.size.height - gap * 2.0),
        ),
    };
    let radius = axis_radius(area, axis);
    window.paint_quad(quad(
        area,
        radius,
        color,
        px(0.0),
        color,
        BorderStyle::Solid,
    ));
}

fn axis_radius(area: Bounds<Pixels>, axis: ScrollAxis) -> Pixels {
    match axis {
        ScrollAxis::Vertical => area.size.width / 2.0,
        ScrollAxis::Horizontal => area.size.height / 2.0,
    }
}

fn listen(
    bounds: Bounds<Pixels>,
    drawn: Drawn,
    source: &Source,
    axis: ScrollAxis,
    held: Entity<Option<Pixels>>,
    window: &mut Window,
) {
    let (Some(hitbox), Some((from, length))) = (drawn.hitbox, drawn.thumb) else {
        return;
    };
    let start = axis.of(bounds.origin);
    let track = axis.length(bounds);
    let (pressed, scrolled, holding) = (hitbox.clone(), source.clone(), held.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble
            || event.button != MouseButton::Left
            || !pressed.is_hovered(window)
        {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
        let along = axis.of(event.position) - start;
        if along >= from && along < from + length {
            holding.update(cx, |held, _| *held = Some(along - from));
        } else {
            // Beside the thumb: one view further that way, as macOS does.
            let (view, _, at) = scrolled.extent(axis, point_of(window));
            let by = if along < from { -view } else { view };
            scrolled.move_to(axis, at + by, window, cx);
        }
        window.refresh();
    });
    let (moved, holding) = (source.clone(), held.clone());
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        let Some(grip) = *holding.read(cx) else {
            return;
        };
        if phase != DispatchPhase::Capture {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            holding.update(cx, |held, _| *held = None);
        } else if track > length {
            let along = axis.of(event.position) - start - grip;
            let fraction = f32::from(along) / f32::from(track - length);
            let (_, most, _) = moved.extent(axis, point_of(window));
            moved.move_to(axis, most * fraction.clamp(0.0, 1.0), window, cx);
            cx.stop_propagation();
        }
        window.refresh();
    });
    window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && held.read(cx).is_some() {
            held.update(cx, |held, _| *held = None);
            window.refresh();
        }
    });
}

/// Which ways an area scrolls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollAxes {
    Vertical,
    Horizontal,
    Both,
}

/// `content` in an area that scrolls, with its scrollbars. It fills its parent. `name` is its
/// identity; the scrollbars are `name-v` and `name-h`.
pub fn scroll_area(
    name: &'static str,
    handle: &ScrollHandle,
    axes: ScrollAxes,
    content: impl IntoElement,
    cx: &App,
) -> gpui::Div {
    let corner = match axes {
        ScrollAxes::Both => cx.global::<Metrics>().scrollbar_w,
        _ => 0.0,
    };
    let (x, y) = (axes != ScrollAxes::Vertical, axes != ScrollAxes::Horizontal);
    let mut view = div()
        .id(name)
        .debug_selector(move || name.to_string())
        .flex()
        .size_full()
        .restrict_scroll_to_axis()
        .track_scroll(handle);
    // Along a way it scrolls, the content keeps its own size; across, it fills the area.
    let mut holder = div().flex().flex_shrink_0();
    view = if x {
        view.overflow_x_scroll()
    } else {
        view.flex_col().overflow_x_hidden()
    };
    view = if y {
        view.overflow_y_scroll()
    } else {
        view.overflow_y_hidden()
    };
    if axes == ScrollAxes::Both {
        view = view.items_start();
    }
    if !y {
        holder = holder.h_full();
    }
    if !x {
        holder = holder.flex_col();
    }
    div()
        .relative()
        .size_full()
        .min_w_0()
        .min_h_0()
        .child(view.child(holder.child(content)))
        .children(y.then(|| {
            let id = SharedString::from(format!("{name}-v"));
            scrollbar(id, handle, ScrollAxis::Vertical).short_by(corner)
        }))
        .children(x.then(|| {
            let id = SharedString::from(format!("{name}-h"));
            scrollbar(id, handle, ScrollAxis::Horizontal).short_by(corner)
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_shows_how_much_is_seen_and_where() {
        assert_eq!(thumb(100.0, 100.0, 0.0, 0.0, 20.0), None, "it all fits");
        assert_eq!(thumb(100.0, 100.0, 100.0, 0.0, 20.0), Some((0.0, 50.0)));
        assert_eq!(thumb(100.0, 100.0, 100.0, 100.0, 20.0), Some((50.0, 50.0)));
        // Never shorter than can be taken hold of, and past the end stays at the end.
        assert_eq!(
            thumb(100.0, 100.0, 9_900.0, 9_900.0, 20.0),
            Some((80.0, 20.0))
        );
        assert_eq!(thumb(100.0, 100.0, 100.0, 400.0, 20.0), Some((50.0, 50.0)));
    }
}

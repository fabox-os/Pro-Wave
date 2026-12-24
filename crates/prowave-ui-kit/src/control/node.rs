//! A handle over a graph, dragged to set two values at once: an EQ band's frequency and gain.
//! It covers the graph it is put on, which gives it the area its place is a fraction of, and
//! takes the pointer only where the handle is.

use std::rc::Rc;

use gpui::{
    canvas, div, relative, App, Bounds, Context, CursorStyle, DispatchPhase, ElementId, Entity,
    HitboxBehavior, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, RenderOnce, Rgba, Role, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, Window,
};

use super::point_of;
use crate::{dp, Painter, Theme};

/// What a node tells its owner while it is dragged. As with a value control, `End` always
/// follows `Begin`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeEdit {
    Begin,
    /// Where it was dragged, as fractions of the graph from its left and top.
    Move {
        x: f32,
        y: f32,
    },
    End,
}

type OnNode = Rc<dyn Fn(&NodeEdit, &mut Window, &mut App)>;
type OnWheel = Rc<dyn Fn(f32, &mut Window, &mut App)>;
type OnReset = Rc<dyn Fn(&mut Window, &mut App)>;

/// A draggable handle of a graph.
#[derive(IntoElement)]
pub struct Node {
    id: ElementId,
    x: f32,
    y: f32,
    radius: f32,
    color: Rgba,
    text: SharedString,
    label: SharedString,
    locked: bool,
    solid: bool,
    on_edit: Option<OnNode>,
    on_wheel: Option<OnWheel>,
    on_reset: Option<OnReset>,
}

impl Node {
    /// A handle at the fractions `x` and `y` of the graph from its left and top.
    pub fn new(id: impl Into<ElementId>, x: f32, y: f32, color: Rgba) -> Self {
        Self {
            id: id.into(),
            x: x.clamp(0.0, 1.0),
            y: y.clamp(0.0, 1.0),
            radius: 9.0,
            color,
            text: SharedString::default(),
            label: SharedString::default(),
            locked: false,
            solid: false,
            on_edit: None,
            on_wheel: None,
            on_reset: None,
        }
    }

    /// Its radius in points.
    pub fn radius(mut self, points: f32) -> Self {
        self.radius = points;
        self
    }

    /// Filled with its colour, not a ring around the figure.
    pub fn solid(mut self) -> Self {
        self.solid = true;
        self
    }

    /// The figure in it.
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = text.into();
        self
    }

    /// Its name for screen readers.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// It is shown and cannot be dragged, as while its lane plays.
    pub fn locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }

    pub fn on_edit(mut self, on_edit: impl Fn(&NodeEdit, &mut Window, &mut App) + 'static) -> Self {
        self.on_edit = Some(Rc::new(on_edit));
        self
    }

    /// Called for each notch of the wheel over it, 1 away from the user and -1 towards.
    pub fn on_wheel(mut self, on_wheel: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_wheel = Some(Rc::new(on_wheel));
        self
    }

    /// Called on a double click.
    pub fn on_reset(mut self, on_reset: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_reset = Some(Rc::new(on_reset));
        self
    }
}

/// The drag under way.
#[derive(Default)]
struct Held {
    grabbed: bool,
    /// `Begin` was reported and `End` is owed.
    begun: bool,
    on_edit: Option<OnNode>,
}

fn state(id: ElementId, window: &mut Window, cx: &mut App) -> Entity<Held> {
    window.use_keyed_state(id, cx, |window, cx: &mut Context<Held>| {
        let handle = window.window_handle();
        // A node that stops being drawn during a drag still ends it.
        cx.on_release(move |held, cx| {
            if let Some(on_edit) = held.on_edit.take().filter(|_| held.begun) {
                cx.defer(move |cx| {
                    // A closed window has no one left to tell.
                    let _ = handle.update(cx, |_, window, cx| {
                        on_edit(&NodeEdit::End, window, cx);
                    });
                });
            }
        })
        .detach();
        Held::default()
    })
}

fn release(held: &Entity<Held>, on_edit: &Option<OnNode>, window: &mut Window, cx: &mut App) {
    let ended = held.update(cx, |held, cx| {
        held.grabbed = false;
        cx.notify();
        std::mem::take(&mut held.begun)
    });
    if ended {
        if let Some(on_edit) = on_edit {
            on_edit(&NodeEdit::End, window, cx);
        }
    }
    window.refresh();
}

/// The fractions of `bounds` where `position` is.
fn within(bounds: Bounds<Pixels>, position: Point<Pixels>) -> (f32, f32) {
    let part = |at: Pixels, from: Pixels, size: Pixels| {
        (f32::from(at - from) / f32::from(size).max(1.0)).clamp(0.0, 1.0)
    };
    (
        part(position.x, bounds.origin.x, bounds.size.width),
        part(position.y, bounds.origin.y, bounds.size.height),
    )
}

impl RenderOnce for Node {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let held = state(self.id.clone(), window, cx);
        held.update(cx, |held, _| held.on_edit = self.on_edit.clone());
        let grabbed = held.read(cx).grabbed;
        let (x, y, radius, color) = (self.x, self.y, self.radius, self.color);
        let (locked, solid) = (self.locked, self.solid);
        let (on_edit, on_wheel, on_reset) = (self.on_edit, self.on_wheel, self.on_reset);
        let area = move |bounds: Bounds<Pixels>, window: &Window| {
            let reach = gpui::px((radius + 4.0) * point_of(window));
            let at = |fraction: f32, from: Pixels, size: Pixels| from + size * fraction;
            Bounds {
                origin: gpui::point(
                    at(x, bounds.origin.x, bounds.size.width) - reach,
                    at(y, bounds.origin.y, bounds.size.height) - reach,
                ),
                size: gpui::size(reach * 2.0, reach * 2.0),
            }
        };
        let picture = canvas(
            move |bounds, window, _| {
                window.insert_hitbox(area(bounds, window), HitboxBehavior::Normal)
            },
            move |bounds, hitbox, window, _| {
                let lit = !locked && (grabbed || hitbox.is_hovered(window));
                let mut p = Painter::new(window, bounds);
                let (w, h) = p.size();
                let at = (x * w, y * h);
                p.disc(at.0, at.1, radius + if lit { 2.0 } else { 1.0 }, color);
                if !solid {
                    p.disc(at.0, at.1, radius - 1.0, theme.plugin_well);
                }
                if !locked {
                    window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
                    let (down, on_edit_down, on_reset) =
                        (held.clone(), on_edit.clone(), on_reset.clone());
                    let spot = hitbox.clone();
                    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble
                            || event.button != MouseButton::Left
                            || !spot.is_hovered(window)
                        {
                            return;
                        }
                        window.prevent_default();
                        cx.stop_propagation();
                        if event.click_count == 2 {
                            release(&down, &on_edit_down, window, cx);
                            if let Some(reset) = &on_reset {
                                reset(window, cx);
                            }
                            return;
                        }
                        window.capture_pointer(spot.id);
                        down.update(cx, |held, cx| {
                            held.grabbed = true;
                            cx.notify();
                        });
                    });
                    if let Some(on_wheel) = on_wheel.clone() {
                        let spot = hitbox.clone();
                        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble || !spot.is_hovered(window) {
                                return;
                            }
                            cx.stop_propagation();
                            let delta = event.delta.pixel_delta(window.line_height()).y;
                            let delta = f32::from(delta);
                            if delta != 0.0 {
                                on_wheel(delta.signum(), window, cx);
                            }
                        });
                    }
                }
                let (moving, on_move) = (held.clone(), on_edit.clone());
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || !moving.read(cx).grabbed {
                        return;
                    }
                    if event.pressed_button != Some(MouseButton::Left) {
                        window.release_pointer();
                        release(&moving, &on_move, window, cx);
                        return;
                    }
                    let (x, y) = within(bounds, event.position);
                    let first =
                        moving.update(cx, |held, _| !std::mem::replace(&mut held.begun, true));
                    if let Some(on_edit) = &on_move {
                        if first {
                            on_edit(&NodeEdit::Begin, window, cx);
                        }
                        on_edit(&NodeEdit::Move { x, y }, window, cx);
                    }
                    window.refresh();
                });
                let (up, on_up) = (held.clone(), on_edit.clone());
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && up.read(cx).grabbed
                    {
                        window.release_pointer();
                        release(&up, &on_up, window, cx);
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let selector = self.id.clone();
        let name = self.label;
        let figure = div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            .role(Role::Slider)
            .aria_label(name)
            .absolute()
            .left(dp(-radius))
            .top(dp(-radius))
            .size(dp(2.0 * radius))
            .flex()
            .items_center()
            .justify_center()
            .text_size(dp(10.0))
            .line_height(dp(12.0))
            .text_color(theme.text)
            .child(self.text);
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(picture)
            .child(
                div()
                    .absolute()
                    .left(relative(x))
                    .top(relative(y))
                    .child(figure),
            )
    }
}

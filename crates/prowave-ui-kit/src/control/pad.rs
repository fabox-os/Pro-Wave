//! A surface the pointer works on by place: a display where a click makes a thing and a drag
//! moves one, or a fader that goes where it is pressed. It covers the element it is put on and
//! tells its owner where the pointer is, in points from that element's top left.

use std::rc::Rc;

use gpui::{
    canvas, App, Bounds, Context, CursorStyle, DispatchPhase, ElementId, Entity, HitboxBehavior,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Point, RenderOnce, Styled, Window,
};

use super::point_of;

/// How far in points the pointer goes before a press is a drag, as in the egui app.
pub const DRAG_AFTER: f32 = 6.0;

/// What the pointer does on a pad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadEvent {
    /// The left button went down; `clicks` is 2 for a double click.
    Down { at: (f32, f32), clicks: usize },
    /// The pointer moved more than [`DRAG_AFTER`] from where it was pressed, and moves on with
    /// the button down. `from` is where it was pressed.
    Drag { from: (f32, f32), at: (f32, f32) },
    /// The button went up, or the pad stopped being drawn (`at` is then the last place known);
    /// `dragged` says whether there was a `Drag`. It follows every `Down`.
    Up { at: (f32, f32), dragged: bool },
    /// The right button was let go.
    Secondary { at: (f32, f32) },
}

type OnPad = Rc<dyn Fn(&PadEvent, &mut Window, &mut App)>;

/// A surface that reports the pointer by place.
#[derive(IntoElement)]
pub struct Pad {
    id: ElementId,
    cursor: CursorStyle,
    disabled: bool,
    on_event: Option<OnPad>,
}

impl Pad {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            cursor: CursorStyle::PointingHand,
            disabled: false,
            on_event: None,
        }
    }

    pub fn cursor(mut self, cursor: CursorStyle) -> Self {
        self.cursor = cursor;
        self
    }

    /// It takes no press.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_event(
        mut self,
        on_event: impl Fn(&PadEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_event = Some(Rc::new(on_event));
        self
    }
}

/// The press under way.
#[derive(Clone, Copy)]
struct Press {
    from: (f32, f32),
    last: (f32, f32),
    dragged: bool,
}

#[derive(Default)]
struct Held {
    press: Option<Press>,
    on_event: Option<OnPad>,
}

fn state(id: ElementId, window: &mut Window, cx: &mut App) -> Entity<Held> {
    window.use_keyed_state(id, cx, |window, cx: &mut Context<Held>| {
        let handle = window.window_handle();
        // A pad that stops being drawn during a press still ends it.
        cx.on_release(move |held, cx| {
            let (Some(press), Some(on_event)) = (held.press.take(), held.on_event.take()) else {
                return;
            };
            cx.defer(move |cx| {
                // A closed window has no one left to tell.
                let _ = handle.update(cx, |_, window, cx| {
                    let up = PadEvent::Up {
                        at: press.last,
                        dragged: press.dragged,
                    };
                    on_event(&up, window, cx);
                });
            });
        })
        .detach();
        Held::default()
    })
}

/// Where `position` is in `bounds`, in points, kept inside it.
fn within(bounds: Bounds<Pixels>, position: Point<Pixels>, point: f32) -> (f32, f32) {
    let part = |at: Pixels, from: Pixels, size: Pixels| {
        f32::from(at - from).clamp(0.0, f32::from(size).max(0.0)) / point
    };
    (
        part(position.x, bounds.origin.x, bounds.size.width),
        part(position.y, bounds.origin.y, bounds.size.height),
    )
}

fn release(held: &Entity<Held>, on_event: &Option<OnPad>, window: &mut Window, cx: &mut App) {
    let press = held.update(cx, |held, _| held.press.take());
    if let (Some(press), Some(on_event)) = (press, on_event) {
        let up = PadEvent::Up {
            at: press.last,
            dragged: press.dragged,
        };
        on_event(&up, window, cx);
    }
    window.refresh();
}

impl RenderOnce for Pad {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let held = state(self.id.clone(), window, cx);
        held.update(cx, |held, _| held.on_event = self.on_event.clone());
        let (cursor, disabled, on_event) = (self.cursor, self.disabled, self.on_event);
        let surface = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                if !disabled {
                    window.set_cursor_style(cursor, &hitbox);
                    let (down, on_down, spot) = (held.clone(), on_event.clone(), hitbox.clone());
                    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble || !spot.is_hovered(window) {
                            return;
                        }
                        if event.button == MouseButton::Right {
                            window.prevent_default();
                            cx.stop_propagation();
                            return;
                        }
                        if event.button != MouseButton::Left {
                            return;
                        }
                        window.prevent_default();
                        cx.stop_propagation();
                        window.capture_pointer(spot.id);
                        let at = within(bounds, event.position, point_of(window));
                        down.update(cx, |held, _| {
                            held.press = Some(Press {
                                from: at,
                                last: at,
                                dragged: false,
                            });
                        });
                        if let Some(on_event) = &on_down {
                            let clicks = event.click_count;
                            on_event(&PadEvent::Down { at, clicks }, window, cx);
                        }
                        window.refresh();
                    });
                    let (on_side, spot) = (on_event.clone(), hitbox.clone());
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble
                            || event.button != MouseButton::Right
                            || !spot.is_hovered(window)
                        {
                            return;
                        }
                        cx.stop_propagation();
                        if let Some(on_event) = &on_side {
                            let at = within(bounds, event.position, point_of(window));
                            on_event(&PadEvent::Secondary { at }, window, cx);
                        }
                        window.refresh();
                    });
                }
                let (moving, on_move) = (held.clone(), on_event.clone());
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || moving.read(cx).press.is_none() {
                        return;
                    }
                    if event.pressed_button != Some(MouseButton::Left) {
                        window.release_pointer();
                        release(&moving, &on_move, window, cx);
                        return;
                    }
                    let at = within(bounds, event.position, point_of(window));
                    let drag = moving.update(cx, |held, _| {
                        let press = held.press.as_mut()?;
                        press.last = at;
                        let far = (at.0 - press.from.0).hypot(at.1 - press.from.1) > DRAG_AFTER;
                        press.dragged |= far;
                        press.dragged.then_some(press.from)
                    });
                    if let (Some(from), Some(on_event)) = (drag, &on_move) {
                        on_event(&PadEvent::Drag { from, at }, window, cx);
                        window.refresh();
                    }
                });
                let (up, on_up) = (held.clone(), on_event.clone());
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && up.read(cx).press.is_some()
                    {
                        window.release_pointer();
                        let at = within(bounds, event.position, point_of(window));
                        up.update(cx, |held, _| {
                            if let Some(press) = held.press.as_mut() {
                                press.last = at;
                            }
                        });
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
        gpui::div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(surface)
    }
}

//! A canvas of an editor: painted by its owner, which also hears the pointer over it, in
//! points from its top left.

use gpui::{
    canvas, px, Context, DispatchPhase, Entity, Hitbox, HitboxBehavior, IntoElement, Modifiers,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, Styled,
    Window,
};

use super::{Part, Slot, Surface};
use crate::shell::{Look, Shell};

/// The points one notch of a wheel scrolls, as in the egui app.
const LINE: f32 = 40.0;

/// What the pointer does on a canvas.
#[derive(Clone, Copy, Debug)]
pub(in crate::shell) enum Mouse {
    Down {
        at: (f32, f32),
        button: MouseButton,
        clicks: usize,
        modifiers: Modifiers,
    },
    Move {
        at: (f32, f32),
        pressed: Option<MouseButton>,
        hovered: bool,
        modifiers: Modifiers,
    },
    Up {
        at: (f32, f32),
        button: MouseButton,
    },
    /// The wheel turned over it, by points.
    Wheel {
        by: (f32, f32),
        shift: bool,
    },
}

/// The points of the canvas under window position `at`, its top left being at `origin`.
fn local(at: Point<Pixels>, origin: Point<Pixels>, window: &Window) -> (f32, f32) {
    let point = f32::from(window.rem_size()) / 16.0;
    (
        f32::from(at.x - origin.x) / point,
        f32::from(at.y - origin.y) / point,
    )
}

/// The canvas of `part`, which fills what holds it: `paint` is given its bounds, and the
/// pointer over it goes to [`Shell::canvas_mouse`].
pub(in crate::shell) fn surface(
    look: &Look,
    part: Part,
    on: Surface,
    paint: impl FnOnce(&mut Shell, gpui::Bounds<Pixels>, &mut Window, &mut Context<Shell>) + 'static,
) -> impl IntoElement {
    let Slot { bounds, point } = look.editors.slot(part, on);
    let (bounds, point) = (bounds.clone(), point.clone());
    let (resized, shell) = (look.shell.clone(), look.shell.clone());
    canvas(
        move |area, window, cx| {
            point.set(f32::from(window.rem_size()) / 16.0);
            // Scrollbars and what is laid out beside it are sized from it.
            if bounds.replace(area) != area {
                let shell = resized.clone();
                cx.defer(move |cx| shell.update(cx, |_, cx| cx.notify()));
            }
            window.insert_hitbox(area, HitboxBehavior::Normal)
        },
        move |area, hitbox, window, cx| {
            let cursor = shell.update(cx, |shell, cx| {
                paint(shell, area, window, cx);
                let mine = shell.editors.cursor.filter(|c| (c.0, c.1) == (part, on));
                mine.map(|c| c.2)
            });
            if let Some(cursor) = cursor {
                window.set_cursor_style(cursor, &hitbox);
            }
            listen(&shell, part, on, hitbox, area.origin, window);
        },
    )
    .size_full()
}

/// Hears the pointer over a canvas: registered each time it is painted.
fn listen(
    shell: &Entity<Shell>,
    part: Part,
    surface: Surface,
    hitbox: Hitbox,
    origin: Point<Pixels>,
    window: &mut Window,
) {
    let (entity, over) = (shell.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !over.is_hovered(window) {
            return;
        }
        let mouse = Mouse::Down {
            at: local(event.position, origin, window),
            button: event.button,
            clicks: event.click_count,
            modifiers: event.modifiers,
        };
        entity.update(cx, |shell, cx| {
            shell.canvas_mouse(part, surface, mouse, window, cx);
        });
    });
    let (entity, over) = (shell.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let mouse = Mouse::Move {
            at: local(event.position, origin, window),
            pressed: event.pressed_button,
            hovered: over.is_hovered(window),
            modifiers: event.modifiers,
        };
        entity.update(cx, |shell, cx| {
            shell.canvas_mouse(part, surface, mouse, window, cx);
        });
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let mouse = Mouse::Up {
            at: local(event.position, origin, window),
            button: event.button,
        };
        entity.update(cx, |shell, cx| {
            shell.canvas_mouse(part, surface, mouse, window, cx);
        });
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
            return;
        }
        let point = f32::from(window.rem_size()) / 16.0;
        let delta = event.delta.pixel_delta(px(LINE * point));
        let mouse = Mouse::Wheel {
            by: (f32::from(delta.x) / point, f32::from(delta.y) / point),
            shift: event.modifiers.shift,
        };
        cx.stop_propagation();
        entity.update(cx, |shell, cx| {
            shell.canvas_mouse(part, surface, mouse, window, cx);
        });
    });
}

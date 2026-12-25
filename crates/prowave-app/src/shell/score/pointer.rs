//! The pointer on a score: a click selects or adds a note, a right click deletes what is under
//! it, the handle of the selected note's duration bar is dragged, and the wheel scrolls or
//! zooms. A gesture is one undo step.

use gpui::{
    px, Context, DispatchPhase, Entity, Hitbox, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ScrollEvent, Window,
};
use prowave_studio::score::pointer::{self as studio, DurationBar};

use super::{on_surface, shown};
use crate::shell::piano::Surface;
use crate::shell::Shell;

/// How far the pointer goes before a press is no longer a click, in points.
const DRAG_FROM: f32 = 6.0;
/// The points one notch of a wheel scrolls, as in the egui app.
const LINE: f32 = 40.0;

/// A press on a score, until its release.
pub(super) struct Gesture {
    surface: Surface,
    button: MouseButton,
    origin: (f32, f32),
    /// The duration bar whose handle was pressed.
    length: Option<DurationBar>,
    moved: bool,
}

/// The points of the canvas under window position `at`, its top left being at `origin`.
fn local(at: Point<Pixels>, origin: Point<Pixels>, window: &Window) -> (f32, f32) {
    let point = f32::from(window.rem_size()) / 16.0;
    (
        f32::from(at.x - origin.x) / point,
        f32::from(at.y - origin.y) / point,
    )
}

/// Hears the pointer over a score: registered each time it is painted.
pub(super) fn listen(
    shell: &Entity<Shell>,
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
        let at = local(event.position, origin, window);
        entity.update(cx, |shell, cx| {
            shell.score_down(surface, at, event.button, cx);
        });
    });
    let (entity, over) = (shell.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let at = local(event.position, origin, window);
        let hovered = over.is_hovered(window);
        entity.update(cx, |shell, cx| {
            shell.score_moved(surface, at, event.pressed_button, hovered, window, cx);
        });
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        let held = entity
            .read(cx)
            .score
            .gesture
            .as_ref()
            .is_some_and(|g| g.surface == surface && g.button == event.button);
        if phase != DispatchPhase::Bubble || !held {
            return;
        }
        let at = local(event.position, origin, window);
        entity.update(cx, |shell, cx| shell.score_up(at, window, cx));
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
            return;
        }
        cx.stop_propagation();
        let point = f32::from(window.rem_size()) / 16.0;
        let delta = event.delta.pixel_delta(px(LINE * point));
        let by = (f32::from(delta.x) / point, f32::from(delta.y) / point);
        let zoom = event.modifiers.secondary(cx);
        let shift = event.modifiers.shift;
        entity.update(cx, |shell, cx| {
            shell.score_wheel(surface, by, zoom, shift, cx);
        });
    });
}

impl Shell {
    /// The duration bar whose handle is at `at`.
    fn score_handle(&self, surface: Surface, at: (f32, f32)) -> Option<DurationBar> {
        let (p, s) = (&self.session.project, &self.session.ui);
        let targets = &self.score.view(surface).targets;
        let bar = targets.duration_bar(p, s.score.selected)?;
        let (_, handle) = bar.areas();
        handle.contains(at.0, at.1).then_some(bar)
    }

    fn score_down(
        &mut self,
        surface: Surface,
        at: (f32, f32),
        button: MouseButton,
        cx: &mut Context<Self>,
    ) {
        self.score_pressed(surface);
        if !matches!(button, MouseButton::Left | MouseButton::Right) || self.score.gesture.is_some()
        {
            return;
        }
        let length = (button == MouseButton::Left)
            .then(|| self.score_handle(surface, at))
            .flatten();
        self.driver.dragging |= length.is_some();
        self.score.gesture = Some(Gesture {
            surface,
            button,
            origin: at,
            length,
            moved: false,
        });
        cx.notify();
    }

    fn score_moved(
        &mut self,
        surface: Surface,
        at: (f32, f32),
        pressed: Option<MouseButton>,
        hovered: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A release outside the window is not heard: the next move without the button is it.
        let lost = self
            .score
            .gesture
            .as_ref()
            .is_some_and(|g| g.surface == surface && pressed != Some(g.button));
        if lost && self.drop_score_gesture(surface) {
            self.drag_dropped(window, cx);
        }
        let held = self.score.gesture.as_mut().filter(|g| g.surface == surface);
        let Some(g) = held else {
            let over = hovered && self.score_handle(surface, at).is_some();
            let now = over.then_some(surface);
            if self.score.handle != now && (over || self.score.handle == Some(surface)) {
                self.score.handle = now;
                cx.notify();
            }
            return;
        };
        let (dx, dy) = (at.0 - g.origin.0, at.1 - g.origin.1);
        g.moved |= dx * dx + dy * dy > DRAG_FROM * DRAG_FROM;
        let Some(bar) = g.length else {
            return;
        };
        // The bar is read again: the score may have scrolled under the drag.
        let targets = &self.score.view(surface).targets;
        let bar = targets
            .duration_bar(&self.session.project, Some(bar.at))
            .unwrap_or(bar);
        if studio::drag_length(&mut self.session.project, bar.at, bar.beat_at(at.0)) {
            self.tick(window, cx);
        }
    }

    fn score_up(&mut self, at: (f32, f32), window: &mut Window, cx: &mut Context<Self>) {
        let Some(g) = self.score.gesture.take() else {
            return;
        };
        if g.length.is_some() {
            self.driver.dragging = false;
            self.acted(window, cx);
            return;
        }
        if g.moved {
            return;
        }
        let now = self.seconds(cx);
        let targets = self.score.view(g.surface).targets.clone();
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        if !matches!(shown(p, s, g.surface), Some(Ok(_))) {
            return;
        }
        on_surface(s, g.surface, |s| {
            if g.button == MouseButton::Right {
                studio::secondary_click(p, s, &targets, at);
            } else {
                studio::click(p, s, &targets, at, now);
            }
        });
        self.acted(window, cx);
    }

    /// Ends the gesture of `surface` without a release. Returns whether it was a drag, which
    /// then has to be recorded.
    pub(super) fn drop_score_gesture(&mut self, surface: Surface) -> bool {
        let held = self.score.gesture.as_ref();
        if !held.is_some_and(|g| g.surface == surface) {
            return false;
        }
        let gesture = self.score.gesture.take();
        gesture.is_some_and(|g| g.length.is_some())
    }

    fn score_wheel(
        &mut self,
        surface: Surface,
        (mut dx, mut dy): (f32, f32),
        zoom: bool,
        shift: bool,
        cx: &mut Context<Self>,
    ) {
        let (p, s) = (&self.session.project, &mut self.session.ui);
        let Some(Ok((t, r))) = shown(p, s, surface) else {
            return;
        };
        // Shift turns the wheel along the song, as egui reports it.
        if shift && !zoom {
            (dx, dy) = (dx + dy, 0.0);
        }
        let lanes = prowave_studio::score::lanes(p, t, r).len();
        let page_view = p.extras.score.page_view;
        on_surface(s, surface, |s| {
            studio::wheel(&mut s.score, page_view, lanes, (dx, dy), zoom);
        });
        cx.notify();
    }

    /// The pointer's shape over the score of `surface`.
    pub(super) fn score_cursor(&self, surface: Surface) -> gpui::CursorStyle {
        let dragged = self
            .score
            .gesture
            .as_ref()
            .is_some_and(|g| g.surface == surface && g.length.is_some());
        if dragged || self.score.handle == Some(surface) {
            gpui::CursorStyle::ResizeLeftRight
        } else {
            gpui::CursorStyle::Arrow
        }
    }
}

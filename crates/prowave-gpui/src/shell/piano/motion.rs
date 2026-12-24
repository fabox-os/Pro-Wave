//! The pointer over the roll without a button down, the wheel and the pinch: the pointer's
//! shape, scrolling and zooming.

use gpui::{Context, CursorStyle, Modifiers};
use prowave_studio::piano_handles::Part;
use prowave_studio::piano_roll::{Drag, Tool};

use super::pointer::handle_at;
use super::{on_surface, view_of, Surface};
use crate::shell::Shell;

impl Shell {
    /// The pointer's shape over the roll, without a gesture.
    pub(super) fn roll_hover(
        &mut self,
        surface: Surface,
        (x, y): (f32, f32),
        cx: &mut Context<Self>,
    ) {
        let shape = self.on_roll(surface, cx, |c| {
            if c.areas.grid.contains(x, y) {
                if c.v.tool == Tool::Velocity {
                    CursorStyle::ResizeUpDown
                } else if c.hand().resizes((x, y)) {
                    CursorStyle::ResizeLeftRight
                } else {
                    CursorStyle::Arrow
                }
            } else {
                match handle_at(c, x, y) {
                    Some(Part::Body) => CursorStyle::OpenHand,
                    Some(_) => CursorStyle::ResizeLeftRight,
                    None => CursorStyle::Arrow,
                }
            }
        });
        let shape = shape.map(|shape| (surface, shape));
        if self.piano.cursor != shape {
            self.piano.cursor = shape;
            self.redraw_piano(cx);
        }
    }

    pub(super) fn roll_cursor(&self, surface: Surface) -> CursorStyle {
        let resizing = matches!(view_of(&self.session.ui, surface).drag, Drag::Resize { .. });
        if resizing {
            return CursorStyle::ResizeLeftRight;
        }
        match self.piano.cursor {
            Some((at, shape)) if at == surface => shape,
            _ => CursorStyle::Arrow,
        }
    }

    pub(super) fn roll_wheel(
        &mut self,
        surface: Surface,
        by: (f32, f32),
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let (command, shift) = (modifiers.secondary(cx), modifiers.shift);
        on_surface(&mut self.session.ui, surface, |s| {
            s.piano.wheel(by, command, shift);
        });
        self.prepare_piano(cx);
        self.redraw_piano(cx);
        cx.notify();
    }

    pub(super) fn roll_pinch(
        &mut self,
        surface: Surface,
        x: f32,
        factor: f32,
        cx: &mut Context<Self>,
    ) {
        let Some(areas) = self.piano_areas(surface, cx) else {
            return;
        };
        on_surface(&mut self.session.ui, surface, |s| {
            s.piano.zoom_around(factor, x - areas.grid.x);
        });
        self.prepare_piano(cx);
        self.redraw_piano(cx);
        cx.notify();
    }
}

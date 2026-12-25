//! A cell dragged up and down: the press is remembered, and the pointer is followed wherever
//! it goes until the button is let go.

use gpui::{
    canvas, px, Context, DispatchPhase, Entity, IntoElement, MouseButton, MouseMoveEvent,
    MouseUpEvent, Pixels, Styled, Window,
};

use super::{Table, TableEvent};

/// Points of drag that change a value by one step.
pub const DRAG_STEP: f32 = 4.0;

/// A press on a draggable cell.
pub(super) struct Held {
    row: usize,
    column: usize,
    /// The other selected rows are dropped when the button is let go without a drag.
    collapse: bool,
    /// Where the pointer was last, once it has been heard from.
    last: Option<Pixels>,
    /// Points moved that are not a step yet.
    rest: f32,
    moved: bool,
}

impl Held {
    pub(super) fn new(row: usize, column: usize, collapse: bool) -> Self {
        Self {
            row,
            column,
            collapse,
            last: None,
            rest: 0.0,
            moved: false,
        }
    }
}

impl Table {
    /// Where the button went down, so that the first move counts from there.
    pub(super) fn held_at(&mut self, y: Pixels) {
        if let Some(held) = self.held.as_mut() {
            held.last = Some(y);
        }
    }

    fn drag_to(&mut self, event: &MouseMoveEvent, point: f32, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            // The button was let go where we could not see it.
            self.drag_end(cx);
            return;
        }
        let Some(held) = self.held.as_mut() else {
            return;
        };
        let y = event.position.y;
        let last = *held.last.get_or_insert(y);
        held.last = Some(y);
        held.rest += f32::from(last - y) / point.max(0.01);
        let steps = (held.rest / DRAG_STEP).trunc();
        held.rest -= steps * DRAG_STEP;
        if steps != 0.0 {
            held.moved = true;
            let (row, column) = (held.row, held.column);
            cx.emit(TableEvent::Drag {
                row,
                column,
                steps: steps as i32,
            });
            cx.notify();
        }
    }

    fn drag_end(&mut self, cx: &mut Context<Self>) {
        let Some(held) = self.held.take() else {
            return;
        };
        if held.moved {
            cx.emit(TableEvent::DragEnd);
        } else if held.collapse {
            let before = self.selection.clone();
            self.selection.click(held.row, false, false);
            self.selection_changed(&before, cx);
        }
        cx.notify();
    }
}

/// An element that follows the pointer for the table while a cell is held.
pub(super) fn listeners(table: &Entity<Table>) -> impl IntoElement {
    let table = table.clone();
    canvas(
        |_, _, _| (),
        move |_, (), window: &mut Window, _| {
            let moved = table.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    let point = f32::from(window.rem_size()) / 16.0;
                    moved.update(cx, |table, cx| table.drag_to(event, point, cx));
                }
            });
            let up = table.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    up.update(cx, |table, cx| table.drag_end(cx));
                }
            });
        },
    )
    .absolute()
    .size(px(0.0))
}

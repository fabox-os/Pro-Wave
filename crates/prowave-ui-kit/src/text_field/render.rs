//! The field's box, and the pointer on it.

use gpui::{
    div, Context, CursorStyle, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, Pixels, Point, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Window,
};

use super::element::TextElement;
use super::mono;
use super::{typing_in_field, CommitBy, Drag, TextField, TEXT_CONTEXT};
use crate::{dp, scrollbar, DpStyled, Metrics, ScrollAxis, Theme};

impl TextField {
    fn offset_at(&self, at: Point<Pixels>) -> usize {
        self.layout
            .as_ref()
            .map_or(self.model.text().len(), |s| s.index_at(at - s.origin))
    }

    /// The piece a press of `clicks` clicks selects at `offset`.
    fn piece(&self, clicks: usize, offset: usize) -> std::ops::Range<usize> {
        match clicks {
            1 => offset..offset,
            2 => self.model.word_at(offset),
            _ if self.model.multiline() => self.model.line_at(offset),
            _ => 0..self.model.text().len(),
        }
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        // Keeps the parent from taking the focus or the press.
        window.prevent_default();
        cx.stop_propagation();
        self.focus(window, cx);
        let offset = self.offset_at(event.position);
        let origin = if event.modifiers.shift {
            self.model.move_to(offset, true);
            offset..offset
        } else {
            let piece = self.piece(event.click_count, offset);
            self.model.select(piece.start, piece.end);
            piece
        };
        self.drag = Some(Drag {
            clicks: event.click_count,
            origin,
        });
        self.goal_x = None;
        window.notify_text_selection_changed(&self.focus);
        self.touched(cx);
    }

    pub(super) fn drag_to(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = &self.drag else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag_end(cx);
            return;
        }
        let offset = self.offset_at(event.position);
        let (clicks, origin) = (drag.clicks, drag.origin.clone());
        let before = (self.model.selection(), self.model.head());
        if clicks < 2 {
            self.model.move_to(offset, true);
        } else {
            // Whole words or lines, from the one first pressed.
            let piece = self.piece(clicks, offset);
            if piece.start < origin.start {
                self.model.select(origin.end, piece.start);
            } else {
                self.model.select(origin.start, piece.end.max(origin.end));
            }
        }
        if before != (self.model.selection(), self.model.head()) {
            window.notify_text_selection_changed(&self.focus);
            self.touched(cx);
        }
    }

    pub(super) fn drag_end(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    /// A press anywhere else ends the edit, as the controls of this kit never take the focus.
    fn pressed_outside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.focus.is_focused(window) {
            self.finish(Some(CommitBy::Blur), cx);
            self.give_back(window, cx);
        }
    }
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let m = *cx.global::<Metrics>();
        let multiline = self.model.multiline();
        let focused = !self.disabled && self.focus.is_focused(window);
        // A field reached with Tab has not seen where the focus came from.
        if !self.focus.is_focused(window) && !typing_in_field(window, cx) {
            self.elsewhere = window.focused(cx);
        }
        let name = self.name.clone();
        let label = if self.placeholder.is_empty() {
            name.clone()
        } else {
            self.placeholder.clone()
        };
        let text = TextElement { field: cx.entity() };
        let selector = name.clone();
        let mut field = div()
            .id(name.clone())
            .debug_selector(move || selector.to_string())
            .flex()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .px(dp(m.field_pad))
            .role(if multiline {
                Role::MultilineTextInput
            } else {
                Role::TextInput
            })
            .aria_label(label)
            .aria_value(SharedString::from(self.model.text().to_string()));
        field = if multiline {
            let scroll = SharedString::from(format!("{name}-scroll"));
            field
                .relative()
                .h_full()
                .py(dp(m.field_pad - 1.0))
                .child(
                    div()
                        .id(scroll)
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .child(text),
                )
                .child(scrollbar(
                    SharedString::from(format!("{name}-bar")),
                    &self.scroll,
                    ScrollAxis::Vertical,
                ))
        } else {
            field.h(dp(m.field_h)).items_center().child(text)
        };
        // A bare field has a border only while it is typed in, to show where.
        let border = if focused {
            theme.focus_line
        } else {
            theme.button_line
        };
        field = field.bg(theme.field);
        if self.code {
            field = field.font_family(mono::family(cx));
        }
        if !self.bare || focused {
            field = field
                .rounded(dp(m.radius - 1.0))
                .border_dp(1.0)
                .border_color(border);
        }
        if self.disabled {
            return field.opacity(0.4);
        }
        field
            .key_context(TEXT_CONTEXT)
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down_out(cx.listener(|field, _, window, cx| {
                field.pressed_outside(window, cx);
            }))
    }
}

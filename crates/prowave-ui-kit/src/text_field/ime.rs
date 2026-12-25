//! What the platform's text input asks of a field: the typing, the input method's composition
//! and where it is on screen. Positions here are in UTF-16 units.

use std::ops::Range;

use gpui::{
    point, size, Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window,
};

use super::TextField;

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.model.utf16_bytes(&range);
        adjusted.replace(self.model.to_utf16(&range));
        Some(self.model.text()[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.model.to_utf16(&self.model.selection()),
            reversed: self.model.reversed(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.model.marked().map(|range| self.model.to_utf16(&range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.model.text().to_string();
        if self.model.unmark() {
            self.after_edit(&before, window, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        let before = self.model.text().to_string();
        let range = range.map(|range| self.model.utf16_bytes(&range));
        self.model.replace(range, text);
        self.goal_x = None;
        self.after_edit(&before, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        let before = self.model.text().to_string();
        let range = range.map(|range| self.model.utf16_bytes(&range));
        self.model.compose(range, text, selected);
        self.goal_x = None;
        self.after_edit(&before, window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let shaped = self.layout.as_ref()?;
        let range = self.model.utf16_bytes(&range);
        let start = shaped.position(range.start);
        let end = shaped.position(range.end);
        let width = if end.y == start.y {
            end.x - start.x
        } else {
            shaped.width - start.x
        };
        Some(Bounds::new(
            shaped.origin + start,
            size(width, shaped.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        at: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let shaped = self.layout.as_ref()?;
        let inside = point(at.x - shaped.origin.x, at.y - shaped.origin.y);
        let offset = shaped.index_at(inside);
        Some(self.model.to_utf16(&(0..offset)).end)
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.model.utf16_bytes(&range);
        self.model.select(range.start, range.end);
        self.touched(cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.model.text().encode_utf16().count())
    }

    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        !self.disabled
    }
}

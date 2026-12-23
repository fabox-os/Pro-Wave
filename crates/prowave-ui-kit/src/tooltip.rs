//! The short box that says what a button does, shown when the pointer rests on it. GPUI places
//! it by the pointer, inside the window, after half a second.

use gpui::{
    div, AnyView, App, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, Window,
};

use crate::{dp, DpStyled, Theme, FONT_FAMILY};

pub(crate) struct Tooltip(pub SharedString);

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = *cx.global::<Theme>();
        // The margin keeps it clear of the pointer.
        div().pt(dp(6.0)).child(
            div()
                .debug_selector(|| "tooltip".to_string())
                .max_w(dp(320.0))
                .px(dp(7.0))
                .py(dp(3.0))
                .rounded(dp(4.0))
                .bg(t.tooltip)
                .border_dp(1.0)
                .border_color(t.tooltip_line)
                .font_family(FONT_FAMILY)
                .text_size(dp(11.0))
                .line_height(dp(14.0))
                .text_color(t.text)
                .child(self.0.clone()),
        )
    }
}

/// A builder for GPUI's `tooltip`, showing `text`.
pub fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Tooltip(text.clone())).into()
}

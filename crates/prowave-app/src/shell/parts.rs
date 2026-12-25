//! The pieces the shell's areas share: the kit's buttons in their places.

use gpui::{div, Div, ParentElement, Styled};
use prowave_ui_kit::{dp, Button, DpStyled, Icon};

use super::choices::say;
use super::Look;

/// The rounded capsule behind a group of control bar buttons.
pub(super) fn capsule(look: &Look) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(dp(look.m.control_group_h))
        .rounded(dp(look.m.radius + 2.0))
        .bg(look.theme.control_group)
}

/// A small square button with an icon, for the toolbars.
pub(super) fn tool(id: &'static str, name: Icon, label: &'static str) -> Button {
    Button::new(id).icon(name, 13.0).label(say(label))
}

/// A grey caption such as "Snap:".
pub(super) fn caption(look: &Look, text: &'static str) -> Div {
    div()
        .flex_shrink_0()
        .text_color(look.theme.label)
        .child(say(text))
}

/// A row of a toolbar.
pub(super) fn toolbar(look: &Look) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .overflow_hidden()
        .gap(dp(6.0))
        .px(dp(8.0))
        .h(dp(look.m.toolbar_h))
        .bg(look.theme.toolbar)
        .border_b_dp(1.0)
        .border_color(look.theme.split)
}

/// Pushes what follows to the far end of a row.
pub(super) fn spacer() -> Div {
    div().flex_1()
}

//! Stand-ins for the controls of lot G2 and G3: they only draw, in Logic's shapes, so that the
//! shell's sizes can be judged. Each goes away when the real control arrives.

use gpui::{div, Div, ParentElement, Rgba, Styled};
use prowave_ui_kit::{dp, icon, DpStyled, Icon};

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

/// A button of the control bar; `lit` is its background when it is on.
pub(super) fn bar_button(look: &Look, name: Icon, ink: Rgba, lit: Option<Rgba>) -> Div {
    let mut b = div()
        .flex()
        .items_center()
        .justify_center()
        .w(dp(look.m.control_button_w))
        .h(dp(look.m.control_group_h))
        .rounded(dp(look.m.radius + 1.0))
        .child(icon(name, 16.0, ink));
    if let Some(bg) = lit {
        b = b.bg(bg);
    }
    b
}

fn face(look: &Look) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .h(dp(look.m.popup_h))
        .rounded(dp(look.m.radius))
        .bg(look.theme.button)
        .border_dp(0.5)
        .border_color(look.theme.button_line)
}

/// A menu button such as "Edit" with its chevron.
pub(super) fn menu_button(look: &Look, label: &'static str) -> Div {
    face(look).px(dp(8.0)).gap(dp(5.0)).child(label).child(icon(
        Icon::ChevronDown,
        9.0,
        look.theme.text_dim,
    ))
}

/// A popup button showing its value, `width` points wide.
pub(super) fn popup(look: &Look, value: &'static str, width: f32) -> Div {
    face(look)
        .w(dp(width))
        .px(dp(7.0))
        .justify_between()
        .child(value)
        .child(icon(Icon::ChevronUpDown, 10.0, look.theme.text_dim))
}

/// A small square button with an icon, blue when `on`.
pub(super) fn tool(look: &Look, name: Icon, on: bool) -> Div {
    let b = face(look)
        .w(dp(26.0))
        .child(icon(name, 13.0, look.theme.text));
    if on {
        b.bg(look.theme.button_on)
    } else {
        b
    }
}

/// A grey caption such as "Snap:".
pub(super) fn caption(look: &Look, text: &'static str) -> Div {
    div()
        .flex_shrink_0()
        .text_color(look.theme.label)
        .child(text)
}

/// A letter button (M, S, R, I).
pub(super) fn letter(look: &Look, text: &'static str, width: f32) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .w(dp(width))
        .h(dp(14.0))
        .rounded(dp(look.m.radius - 1.0))
        .bg(look.theme.header_button)
        .text_size(dp(10.0))
        .child(text)
}

/// A horizontal slider with its knob at `at` (0 to 1).
pub(super) fn slider(look: &Look, width: f32, at: f32) -> Div {
    div()
        .relative()
        .flex_shrink_0()
        .w(dp(width))
        .h(dp(12.0))
        .child(
            div()
                .absolute()
                .top(dp(5.0))
                .left_0()
                .w(dp(width))
                .h(dp(2.0))
                .rounded(dp(1.0))
                .bg(look.theme.field),
        )
        .child(
            div()
                .absolute()
                .top(dp(1.0))
                .left(dp((width - 10.0) * at))
                .size(dp(10.0))
                .rounded(dp(5.0))
                .bg(look.theme.text_dim),
        )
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

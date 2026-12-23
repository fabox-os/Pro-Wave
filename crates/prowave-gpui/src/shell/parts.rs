//! The pieces the shell's areas share: the kit's buttons in their places, and stand-ins for the
//! menus of lot G3, which only draw.

use gpui::{div, Div, ParentElement, Styled};
use prowave_ui_kit::{dp, icon, Button, ButtonLook, DpStyled, Icon};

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

/// A button of the control bar.
pub(super) fn bar_button(id: &'static str, name: Icon, label: &'static str) -> Button {
    Button::new(id)
        .look(ButtonLook::Bar)
        .icon(name, 16.0)
        .label(label)
}

/// A small square button with an icon, for the toolbars.
pub(super) fn tool(id: &'static str, name: Icon, label: &'static str) -> Button {
    Button::new(id).icon(name, 13.0).label(label)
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

/// A grey caption such as "Snap:".
pub(super) fn caption(look: &Look, text: &'static str) -> Div {
    div()
        .flex_shrink_0()
        .text_color(look.theme.label)
        .child(text)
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

//! The docked pane of an editor, and the message of one with nothing to show.

use gpui::{div, Div, InteractiveElement, ParentElement, Styled};
use prowave_studio::editor_pane::Pane;
use prowave_studio::Bottom;
use prowave_ui_kit::{dp, Button, ButtonLook, DpStyled};

use super::super::choices::say;
use super::super::Look;

/// The bottom pane with an editor in it, under its title and close button.
pub(in crate::shell) fn pane(look: &Look, which: Pane, body: impl gpui::IntoElement) -> Div {
    let t = look.theme;
    let close = Button::new("editor-close")
        .look(ButtonLook::Plain)
        .text("×")
        .label(say("Close"))
        .height(18.0)
        .width(20.0)
        .on_click(look.on_shell(|shell, window, cx| {
            shell.session.ui.bottom = Bottom::Mixer;
            shell.acted(window, cx);
        }));
    let header = div()
        .debug_selector(|| "editor-header".to_string())
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .h(dp(look.m.piano_tab_h))
        .px(dp(10.0))
        .bg(t.toolbar)
        .border_b_dp(1.0)
        .border_color(t.split)
        .child(which.title())
        .child(close);
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        // The divider above it is the last point of its height.
        .h(dp(look.editor_h - 1.0))
        .overflow_hidden()
        .bg(t.mixer_bg)
        .child(header)
        .child(body)
}

/// What stands where an editor would be, saying why it is not.
pub(in crate::shell) fn message(look: &Look, text: &'static str) -> Div {
    div()
        .debug_selector(|| "editor-message".to_string())
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .gap(dp(8.0))
        .px(dp(16.0))
        .text_color(look.theme.text_dim)
        .child(say(text))
}

/// [`message`] with the button of the menu entry `entry`, which makes what is missing.
pub(in crate::shell) fn empty(look: &Look, text: &'static str, entry: &'static str) -> Div {
    let can = prowave_studio::menus::enabled(entry, look.project(), look.view());
    let button = Button::new("editor-new-region")
        .text(say(entry))
        .disabled(!can)
        .height(22.0)
        .min_width(24.0)
        .on_click(look.on_shell(move |shell, window, cx| {
            shell.pick(entry, window, cx);
        }));
    message(look, text).child(div().child(button))
}

//! What these sheets and windows are made of.

use gpui::{
    div, relative, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    SharedString, Styled, Window,
};
use prowave_studio::ViewState;
use prowave_ui_kit::{dp, Button, DpStyled, TextField};

use super::super::choices::say;
use super::super::{Look, Shell};
use super::questions::Field;

/// The frame of a sheet, `width` points wide.
pub(super) fn frame(look: &Look, id: &'static str, width: f32) -> Div {
    let t = look.theme;
    div()
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .gap(dp(8.0))
        .w(dp(width))
        .p(dp(16.0))
        .rounded(dp(8.0))
        .bg(t.inspector)
        .border_dp(1.0)
        .border_color(t.split)
}

/// A title of a sheet, translated already.
pub(super) fn heading(title: impl Into<SharedString>) -> Div {
    div().text_size(dp(13.0)).child(title.into())
}

/// The row of buttons at the foot of a sheet.
pub(super) fn buttons() -> Div {
    div().flex().justify_end().gap(dp(8.0)).pt(dp(4.0))
}

pub(super) fn button(
    look: &Look,
    id: &'static str,
    text: &str,
    enabled: bool,
    run: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> Button {
    Button::new(id)
        .text(say(text))
        .min_width(90.0)
        .disabled(!enabled)
        .on_click(look.on_shell(run))
}

/// Cancel: what Escape does too.
pub(super) fn cancel(look: &Look, id: &'static str) -> Button {
    button(look, id, "Cancel", true, |shell, window, cx| {
        shell.cancel_file_sheet(window, cx);
    })
}

/// A button that changes a choice of the view state, on while it is the one chosen.
pub(super) fn choice(
    look: &Look,
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    on: bool,
    enabled: bool,
    set: impl Fn(&mut ViewState) + 'static,
) -> Button {
    Button::new(id.into())
        .text(text.into())
        .min_width(48.0)
        .disabled(!enabled)
        .on(on)
        .on_click(look.act(move |s| set(&mut s.ui)))
}

/// Text that only explains.
pub(super) fn weak(look: &Look, text: impl Into<SharedString>) -> Div {
    div().text_color(look.theme.text_dim).child(text.into())
}

/// Text that warns.
pub(super) fn warning(look: &Look, text: impl Into<SharedString>) -> Div {
    div().text_color(look.theme.slot_missing).child(text.into())
}

/// A bar filled to `share`, 0 to 1, with its figure.
pub(super) fn bar(look: &Look, share: f32) -> Div {
    let share = share.clamp(0.0, 1.0);
    let t = look.theme;
    div()
        .flex()
        .items_center()
        .gap(dp(8.0))
        .child(
            div()
                .flex_1()
                .h(dp(8.0))
                .rounded(dp(4.0))
                .bg(t.field)
                .child(
                    div()
                        .h_full()
                        .w(relative(share))
                        .rounded(dp(4.0))
                        .bg(t.button_on),
                ),
        )
        .child(
            div()
                .w(dp(36.0))
                .flex_shrink_0()
                .child(format!("{:.0}%", share * 100.0)),
        )
}

/// The sheet's text field, `width` points wide.
pub(super) fn field(field: Option<&Field>, width: f32) -> impl IntoElement {
    let entity: Option<Entity<TextField>> = field.map(|f| f.entity.clone());
    div().w(dp(width)).children(entity)
}

//! What the three panes are made of: their frame, a list's rows, the column headings and the
//! footer with the preview's level.

use gpui::{
    div, App, Div, ElementId, Entity, InteractiveElement, ParentElement, SharedString, Stateful,
    Styled,
};
use prowave_ui_kit::{dp, icon, Button, DpStyled, Edit, Icon, Slider, Taper, TextField, Theme};

use crate::shell::choices::say;
use crate::shell::Look;

/// The frame of a pane, `width` points wide.
pub(super) fn pane(look: &Look, width: f32) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .min_h_0()
        .h_full()
        .overflow_hidden()
        .w(dp(width))
        .bg(look.theme.browser_head)
        .border_color(look.theme.split)
}

/// A pane's title row.
pub(super) fn title(text: &str) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .h(dp(30.0))
        .px(dp(8.0))
        .child(div().flex_1().text_size(dp(13.0)).child(say(text)))
}

/// A row of a list, `height` points high, lit in `picked` when it is the chosen one.
pub(in crate::shell) fn row(
    id: impl Into<ElementId>,
    selector: String,
    height: f32,
    picked: Option<gpui::Rgba>,
    theme: Theme,
) -> Stateful<Div> {
    let row = div()
        .id(id)
        .debug_selector(move || selector.clone())
        .flex()
        .w_full()
        .items_center()
        .gap(dp(6.0))
        .h(dp(height))
        .px(dp(8.0))
        .text_size(dp(12.0))
        .whitespace_nowrap();
    match picked {
        Some(color) => row.bg(color),
        None => row.hover(move |style| style.bg(theme.browser_hover)),
    }
}

/// Text that is cut off with "…" where its room ends.
pub(super) fn cut(text: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .child(text.into())
}

/// A figure or a word in a column `width` points wide.
pub(super) fn cell(theme: &Theme, width: f32, text: impl Into<SharedString>) -> Div {
    div()
        .w(dp(width))
        .flex_shrink_0()
        .overflow_hidden()
        .text_ellipsis()
        .text_color(theme.label)
        .child(text.into())
}

/// The line of column headings.
pub(super) fn headings(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(6.0))
        .h(dp(22.0))
        .px(dp(8.0))
        .text_size(dp(11.0))
        .bg(theme.browser_bar)
        .border_b_dp(1.0)
        .border_color(theme.split)
}

/// What is said where a list has nothing to show.
pub(super) fn message(theme: &Theme, text: &str) -> Div {
    div()
        .p(dp(12.0))
        .text_color(theme.text_dim)
        .child(say(text))
}

/// The footer of the browsers: the preview's level, and what is counted at the right.
pub(in crate::shell) fn footer(look: &Look, note: SharedString) -> Div {
    let t = look.theme;
    let gain = look.view().browser.preview.gain;
    let shell = look.shell.clone();
    let level = Slider::new("preview-volume", gain, Taper::linear(0.0, 1.0))
        .width(100.0)
        .default_value(0.8)
        .label(say("Preview Volume"))
        .on_edit(move |edit, window, cx: &mut App| {
            if let &Edit::Change(gain) = edit {
                shell.update(cx, |shell, cx| {
                    shell.session.ui.browser.preview.gain = gain;
                    // The next tick gives it to the engine.
                    shell.tick(window, cx);
                });
            }
        });
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .h(dp(32.0))
        .px(dp(8.0))
        .bg(t.browser_bar)
        .border_t_dp(1.0)
        .border_color(t.split)
        .child(icon(Icon::Speaker, 13.0, t.label))
        .child(level)
        .child(icon(Icon::SpeakerLoud, 13.0, t.label))
        .child(div().flex_1())
        .child(div().text_color(t.text_dim).text_size(dp(11.0)).child(note))
}

/// A small square button with an icon and what it does when the pointer rests on it.
pub(super) fn tool(id: &'static str, name: Icon, tip: &str) -> Button {
    Button::new(id)
        .icon(name, 13.0)
        .label(say(tip))
        .tooltip(say(tip))
}

/// The search field with its magnifying glass, in a rounded box.
pub(super) fn search(field: &Entity<TextField>, theme: &Theme, height: f32) -> Div {
    let holder = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(4.0))
        .h(dp(height))
        .pl(dp(7.0))
        .rounded(dp(5.0))
        .bg(theme.browser_search)
        .border_dp(1.0)
        .border_color(theme.button_line);
    holder
        .child(icon(Icon::Search, 11.0, theme.text_dim))
        .child(div().flex_1().min_w_0().child(field.clone()))
}

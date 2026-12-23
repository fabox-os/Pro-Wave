//! The inspector: the region and track boxes, then the selected track's strip and its output.

use gpui::{div, Div, ParentElement, SharedString, Styled};
use prowave_ui_kit::{dp, icon, DpStyled, Icon};

use super::demo::{AUDIO, STEREO_OUT};
use super::strip::{strip, Rows};
use super::Look;

fn head(look: &Look, title: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(4.0))
        .h(dp(20.0))
        .px(dp(6.0))
        .bg(look.theme.inspector_head)
        .border_b_dp(1.0)
        .border_color(look.theme.split)
        .child(icon(Icon::ChevronRight, 9.0, look.theme.label))
        .child(title.into())
}

pub(super) fn inspector(look: &Look) -> Div {
    let t = look.theme;
    let height = look.layout.pane_h.max(330.0);
    // The strips keep the Mixer's rows but sit at the bottom of the window, below the boxes.
    let rows = Rows::fitting(height);
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(look.m.inspector_w))
        .bg(t.inspector)
        .border_r_dp(1.0)
        .border_color(t.split)
        .child(head(look, "Region: Nothing selected"))
        .child(head(
            look,
            format!("Track: {}", look.demo.channels[AUDIO].name),
        ))
        .child(div().flex_1().min_h_0())
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .justify_center()
                .h(dp((height + 40.0).min(470.0)))
                .border_t_dp(1.0)
                .border_color(t.split)
                .child(strip(look, "inspector", AUDIO, rows))
                .child(strip(look, "inspector", STEREO_OUT, rows)),
        )
}

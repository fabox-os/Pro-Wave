//! Every colour, icon and text style on one page, to check them by eye.

use gpui::{div, Context, FontWeight, IntoElement, ParentElement, Render, Styled, Window};
use prowave_ui_kit::{dp, icon, Icon, Theme, FONT_FAMILY};

pub(super) struct Gallery;

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = *cx.global::<Theme>();
        let swatches = t.swatches().into_iter().fold(
            div().flex().flex_wrap().gap(dp(8.0)),
            |row, (name, color)| {
                row.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(dp(3.0))
                        .w(dp(92.0))
                        .child(
                            div()
                                .w(dp(76.0))
                                .h(dp(28.0))
                                .rounded(dp(4.0))
                                .border_1()
                                .border_color(t.label)
                                .bg(color),
                        )
                        .child(div().text_size(dp(9.0)).child(name)),
                )
            },
        );
        let icons = Icon::ALL
            .iter()
            .fold(div().flex().flex_wrap().gap(dp(8.0)), |row, &name| {
                row.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(dp(4.0))
                        .w(dp(92.0))
                        .child(
                            div()
                                .flex()
                                .gap(dp(8.0))
                                .items_center()
                                .child(icon(name, 16.0, t.text))
                                .child(icon(name, 32.0, t.text)),
                        )
                        .child(div().text_size(dp(9.0)).child(format!("{name:?}"))),
                )
            });
        let text = div()
            .flex()
            .flex_col()
            .gap(dp(4.0))
            .child("Regular: The quick brown fox jumps over 0123456789 — ⌘⌥⇧⌃ ± −∞ dB")
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("SemiBold: Мікшер, редактор, доріжки — Żółć, ærø, Ελληνικά"),
            )
            .child(
                div()
                    .text_size(dp(9.5))
                    .child("Small 9.5: Audio FX  Sends  Output  Group"),
            )
            .child(
                div()
                    .text_size(dp(24.0))
                    .child("001 1 1 001   120.0000   4/4"),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(dp(18.0))
            .p(dp(16.0))
            .bg(t.mixer_bg)
            .font_family(FONT_FAMILY)
            .text_size(dp(13.0))
            .text_color(t.text)
            .child(swatches)
            .child(icons)
            .child(text)
    }
}

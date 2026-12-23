//! The control bar: view buttons, transport, the LCD in the middle, then solo, count-in,
//! metronome, master level and the list and browser buttons.

use gpui::{canvas, div, Div, ParentElement, Styled};
use prowave_ui_kit::{dp, icon, DpStyled, Icon, Painter};

use super::layout::{LEFT_GROUPS_W, RIGHT_GROUPS_W};
use super::parts::{bar_button, capsule, spacer};
use super::{Look, Pane};

pub(super) fn control_bar(look: &Look, pane: Pane) -> Div {
    let t = look.theme;
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(dp(look.m.control_bar_h))
        .px(dp(12.0))
        .gap(dp(12.0))
        .bg(t.control_bar)
        .border_b_dp(1.0)
        .border_color(t.split)
        .child(
            div()
                .flex()
                .flex_1()
                .items_center()
                .gap(dp(14.0))
                .min_w(dp(LEFT_GROUPS_W))
                .child(views(look))
                .child(panes(look, pane))
                .child(spacer())
                .child(transport(look)),
        )
        .child(lcd(look))
        .child(
            div()
                .flex()
                .flex_1()
                .items_center()
                .gap(dp(10.0))
                .min_w(dp(RIGHT_GROUPS_W))
                .child(capsule(look).child(bar_button(look, Icon::Solo, t.control_icon, None)))
                .child(
                    capsule(look)
                        .child(
                            div()
                                .w(dp(look.m.control_button_w))
                                .flex()
                                .justify_center()
                                .text_color(t.control_icon)
                                .child("1234"),
                        )
                        .child(bar_button(look, Icon::Metronome, t.control_icon, None)),
                )
                .children(look.layout.master_meter.then(|| master_meter(look)))
                .child(spacer())
                .child(lists(look)),
        )
}

fn group(look: &Look, icons: &[Icon], on: Option<Icon>) -> Div {
    let t = look.theme;
    icons.iter().fold(capsule(look), |row, &name| {
        if Some(name) == on {
            row.child(bar_button(
                look,
                name,
                t.control_icon_selected,
                Some(t.control_selected),
            ))
        } else {
            row.child(bar_button(look, name, t.control_icon, None))
        }
    })
}

fn views(look: &Look) -> Div {
    let inspector = look.layout.inspector.then_some(Icon::Inspector);
    group(
        look,
        &[
            Icon::Library,
            Icon::Inspector,
            Icon::QuickHelp,
            Icon::Toolbar,
        ],
        inspector,
    )
}

fn panes(look: &Look, pane: Pane) -> Div {
    let on = match pane {
        Pane::Mixer => Icon::Mixer,
        Pane::Editor => Icon::Editors,
    };
    group(
        look,
        &[Icon::SmartControls, Icon::Mixer, Icon::Editors],
        Some(on),
    )
}

fn transport(look: &Look) -> Div {
    let t = look.theme;
    let button = |name, ink| bar_button(look, name, ink, None).w(dp(34.0));
    capsule(look)
        .child(button(Icon::Stop, t.control_icon))
        .child(button(Icon::Play, t.control_icon))
        .child(button(Icon::Record, t.record))
        .child(button(Icon::Cycle, t.control_icon))
}

fn lists(look: &Look) -> Div {
    group(
        look,
        &[
            Icon::ListEditors,
            Icon::NotePad,
            Icon::Loops,
            Icon::Browsers,
        ],
        None,
    )
}

/// A figure of the LCD over its caption.
fn readout(look: &Look, value: &'static str, label: &'static str, width: f32) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .items_center()
        .whitespace_nowrap()
        .w(dp(width))
        .child(div().text_size(dp(17.0)).line_height(dp(20.0)).child(value))
        .child(
            div()
                .text_size(dp(7.5))
                .line_height(dp(9.0))
                .text_color(look.theme.lcd_label)
                .child(label),
        )
}

fn lcd(look: &Look) -> Div {
    let w = look.layout.lcd_w;
    let line = || div().w(dp(1.0)).h(dp(26.0)).bg(look.theme.lcd_dim);
    let position = div()
        .flex()
        .gap(dp(4.0))
        .child(readout(look, "001", "BAR", 34.0))
        .child(readout(look, "1", "BEAT", 22.0))
        .child(readout(look, "1", "DIV", 18.0))
        .child(readout(look, "001", "TICK", 34.0));
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .overflow_hidden()
        .w(dp(w))
        .h(dp(look.m.lcd_h))
        .px(dp(14.0))
        .rounded(dp(look.m.radius + 2.0))
        .bg(look.theme.lcd_bg)
        .text_color(look.theme.lcd_text)
        .child(position)
        .child(line())
        .child(readout(look, "120", "TEMPO", 40.0))
        .child(line())
        .child(readout(look, "4/4", "TIME", 30.0))
        .children((w >= 320.0).then(line))
        .children((w >= 320.0).then(|| readout(look, "Cmaj", "KEY", 46.0)))
        .child(icon(Icon::ChevronDown, 10.0, look.theme.lcd_label))
}

fn master_meter(look: &Look) -> Div {
    let t = look.theme;
    let paint = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let mut p = Painter::new(window, bounds);
            let (w, _) = p.size();
            for y in [0.0, 6.0] {
                p.rect(0.0, y, w, 3.0, t.meter_bg);
            }
        },
    )
    .w_full()
    .h(dp(9.0));
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .w(dp(look.m.master_meter_w))
        .h(dp(22.0))
        .px(dp(8.0))
        .rounded(dp(look.m.radius + 1.0))
        .bg(t.lcd_bg)
        .child(paint)
}

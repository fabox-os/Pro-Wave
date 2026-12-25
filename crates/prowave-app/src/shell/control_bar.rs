//! The control bar: view buttons, transport, the LCD in the middle, then the modes, count-in and
//! metronome, the master volume and the list and browser buttons. A narrow window moves the
//! lesser buttons to a menu at the right end (see [`fit`]).

pub(in crate::shell) mod fit;
mod items;
mod lcd;
mod menus;

use gpui::{div, Div, InteractiveElement, ParentElement, Styled};
use prowave_ui_kit::{dp, Button, ButtonLook, DpStyled, Icon, Slider, Taper};

use super::choices::say;
use super::controls::Param;
use super::parts::{capsule, spacer};
use super::{texts, Look, StripKey};
use fit::BarFit;
use items::BarItem;

/// A capsule with the buttons of `group` the bar has room for, `width` points each.
fn group(look: &Look, fit: &BarFit, group: &[BarItem], width: f32) -> Option<Div> {
    let buttons: Vec<Button> = fit
        .shown(group)
        .map(|item| item.button(look, width))
        .collect();
    (!buttons.is_empty()).then(|| capsule(look).children(buttons))
}

/// The master volume with the output's meter inside, as in the egui app.
fn master_volume(look: &Look, width: f32) -> Slider {
    let levels = look.meters.strip(StripKey::StereoOut).levels();
    Slider::new(
        "master-volume",
        look.project().master_vol,
        Taper::linear(0.0, 1.0),
    )
    .pill(look.m.master_meter_h)
    .width(width)
    .meter(levels, Taper::linear(-60.0, 6.0))
    .label(say("Master volume"))
    .format(texts::master_volume)
    .on_edit(look.edit(Param::MasterVolume))
}

/// The button that lists what the bar has no room for.
fn overflow(look: &Look, fit: &BarFit) -> Div {
    let shell = look.shell.clone();
    let fit = fit.clone();
    let button = Button::new("bar-overflow")
        .look(ButtonLook::Bar)
        .icon(Icon::Overflow, 14.0)
        .width(fit::BUTTON_W)
        .label(say("More controls"))
        .on_click(move |window, cx| {
            let at = window.mouse_position();
            shell.update(cx, |shell, cx| {
                shell.open_bar_overflow(&fit, at, window, cx);
            });
        });
    capsule(look).child(button)
}

fn left_side(look: &Look, fit: &BarFit, least: f32) -> Div {
    let views = [
        group(look, fit, &BarItem::VIEWS, look.m.control_button_w),
        group(look, fit, &BarItem::PANES, look.m.control_button_w),
    ];
    div()
        .flex()
        .flex_1()
        .items_center()
        .min_w(dp(least))
        .pl(dp(fit::EDGE))
        .pr(dp(fit::LCD_GAP))
        .child(
            div()
                .flex()
                .items_center()
                .gap(dp(fit.gaps.views))
                .children(views.into_iter().flatten()),
        )
        .child(spacer().min_w(dp(fit.gaps.side)))
        .children(group(look, fit, &BarItem::TRANSPORT, fit::TRANSPORT_W))
}

fn right_side(look: &Look, fit: &BarFit, least: f32) -> Div {
    let near: Vec<Div> = [
        group(look, fit, &BarItem::MODES, look.m.control_button_w),
        group(look, fit, &BarItem::CLICKS, look.m.control_button_w),
    ]
    .into_iter()
    .flatten()
    .collect();
    let far: Vec<Div> = [
        group(look, fit, &BarItem::LISTS, look.m.control_button_w),
        (!fit.hidden.is_empty()).then(|| overflow(look, fit)),
    ]
    .into_iter()
    .flatten()
    .collect();
    let gap = || spacer().min_w(dp(fit.gaps.groups));
    let meter = fit.meter_w.map(|width| master_volume(look, width));
    let mut side = div()
        .flex()
        .flex_1()
        .items_center()
        .min_w(dp(least))
        .pl(dp(fit::LCD_GAP))
        .pr(dp(fit::EDGE))
        .child(
            div()
                .flex()
                .items_center()
                .gap(dp(fit.gaps.groups))
                .children(near),
        );
    if let Some(meter) = meter {
        side = side.child(gap()).child(meter);
    }
    side.child(gap()).child(
        div()
            .flex()
            .items_center()
            .gap(dp(fit.gaps.groups))
            .children(far),
    )
}

pub(super) fn control_bar(look: &Look) -> gpui::Stateful<Div> {
    let t = look.theme;
    let fit = BarFit::new(look.layout.width, look.view().lcd_mode, &look.m);
    let (left, right) = fit.sides();
    div()
        .id("control-bar")
        .debug_selector(|| "control-bar".to_string())
        .flex()
        .flex_shrink_0()
        .items_center()
        .overflow_hidden()
        .h(dp(look.m.control_bar_h))
        .bg(t.control_bar)
        .border_b_dp(1.0)
        .border_color(t.split)
        .child(left_side(look, &fit, left))
        .child(lcd::lcd(look, fit.lcd_w))
        .child(right_side(look, &fit, right))
}

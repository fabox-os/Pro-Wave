//! The pieces of an inspector box: its head, a labelled row and the fields in it.

use gpui::{
    div, Div, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled,
};
use prowave_studio::inspector::number::Number;
use prowave_studio::session::Session;
use prowave_ui_kit::{dp, icon, Button, ButtonLook, DpStyled, DragValue, Icon, MenuButton};

use super::InspectorMenu;
use crate::shell::choices::say;
use crate::shell::controls::Param;
use crate::shell::Look;

pub(super) const HEAD_H: f32 = 22.0;
pub(super) const ROW_H: f32 = 20.0;
const LABEL_W: f32 = 87.0;
const VALUE_LEFT: f32 = 90.0;
const RIGHT: f32 = 4.0;
/// The boxes' text, small enough for "MIDI Out Channel:".
pub(super) const TEXT: f32 = 10.0;
/// The width of the value column.
pub(super) const VALUE_W: f32 = 180.0 - VALUE_LEFT - RIGHT;
/// Points of drag for one step of a field, as in the egui app.
const POINTS_PER_STEP: f32 = 4.0;

/// The head of a box, which opens and closes it.
pub(super) fn head(
    look: &Look,
    id: &'static str,
    title: SharedString,
    open: bool,
    toggle: fn(&mut Session),
) -> Stateful<Div> {
    let triangle = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let click = look.act(toggle);
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(4.0))
        .h(dp(HEAD_H))
        .px(dp(6.0))
        .overflow_hidden()
        .whitespace_nowrap()
        .bg(look.theme.inspector_head)
        .border_b_dp(1.0)
        .border_color(look.theme.split)
        .child(icon(triangle, 9.0, look.theme.label))
        .child(title)
        .on_click(move |_, window, cx| click(window, cx))
}

/// A row: the label, right aligned, and the field.
pub(super) fn line(look: &Look, label: &str, enabled: bool, field: impl IntoElement) -> Div {
    let ink = if enabled {
        look.theme.text
    } else {
        look.theme.text_dim
    };
    let name = div()
        .absolute()
        .left_0()
        .top_0()
        .flex()
        .items_center()
        .justify_end()
        .w(dp(LABEL_W))
        .h_full()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_color(ink)
        .child(say(label));
    let value = div()
        .absolute()
        .left(dp(VALUE_LEFT))
        .top_0()
        .flex()
        .items_center()
        .gap(dp(4.0))
        .h_full()
        .child(field);
    div()
        .relative()
        .flex_shrink_0()
        .w_full()
        .h(dp(ROW_H))
        .child(name)
        .child(value)
}

/// A check box; `change` is one undo step.
pub(super) fn check(
    look: &Look,
    id: &'static str,
    label: &str,
    on: bool,
    enabled: bool,
    change: impl Fn(&mut Session) + 'static,
) -> Button {
    let button = Button::new(id)
        .look(ButtonLook::Field)
        .width(13.0)
        .height(13.0)
        .label(say(label))
        .disabled(!enabled)
        .lit(look.theme.button_on);
    let button = if on {
        button.icon(Icon::Check, 10.0)
    } else {
        button
    };
    look.toggle(button, on, move |session, _| change(session))
}

/// A number dragged up and down, `width` wide.
pub(super) fn number(
    look: &Look,
    id: impl Into<gpui::ElementId>,
    n: Number,
    param: Param,
    width: f32,
) -> DragValue {
    let text = SharedString::from(n.text);
    let (min, max) = n.range;
    DragValue::new(
        id,
        n.value as f32,
        min as f32,
        max as f32,
        1.0 / POINTS_PER_STEP,
    )
    .step(1.0)
    .default_value(n.default as f32)
    .width(width)
    .height(ROW_H - 4.0)
    .disabled(!n.enabled)
    .format(move |_| text.clone())
    .on_edit(look.edit(param))
}

/// A pop-up of the inspector.
pub(super) fn popup(
    look: &Look,
    id: &'static str,
    label: &str,
    text: impl Into<SharedString>,
    enabled: bool,
    menu: InspectorMenu,
) -> MenuButton {
    let shell = look.shell.clone();
    MenuButton::pop_up(id, text.into())
        .width(VALUE_W)
        .label(say(label))
        .disabled(!enabled)
        .on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_inspector_menu(menu, target, window, cx);
            });
        })
}

/// A field Logic has that the program does not: it reads and does nothing.
pub(super) fn dim(id: &'static str, label: &str, text: impl Into<SharedString>) -> MenuButton {
    MenuButton::pop_up(id, text.into())
        .width(VALUE_W)
        .label(say(label))
        .disabled(true)
}

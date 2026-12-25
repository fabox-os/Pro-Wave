//! The pieces the instrument windows are made of: value controls whose drag is one undo step,
//! boxes to tick, choices, pop-up lists and titled boxes.

use std::rc::Rc;

use gpui::{
    div, App, Div, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    Window,
};
use prowave_document::i18n::tr;
use prowave_studio::instruments::sound_rows::Row;
use prowave_studio::native_popup::Item;
use prowave_studio::session::Session;
use prowave_ui_kit::{
    dp, Anchoring, Button, ButtonLook, DpStyled, DragValue, Edit, Icon, Knob, MenuButton, MenuSpec,
    Slider, Taper, Target, Theme,
};

use crate::shell::{choices as menus, Look, Shell};

/// The handler of a value control: `change` runs while it is held, and what it did is one undo
/// step when it is let go, after `released`.
pub(super) fn held_until(
    shell: &Entity<Shell>,
    change: impl Fn(&mut Session, f32) + 'static,
    released: impl Fn(&mut Session) + 'static,
) -> impl Fn(&Edit, &mut Window, &mut App) + 'static {
    let shell = shell.clone();
    move |&edit, window, cx| {
        shell.update(cx, |shell, cx| match edit {
            Edit::Begin => shell.driver.dragging = true,
            Edit::Change(value) => {
                change(&mut shell.session, value);
                shell.tick(window, cx);
            }
            Edit::End => {
                released(&mut shell.session);
                shell.driver.dragging = false;
                shell.acted(window, cx);
            }
        });
    }
}

pub(super) fn held(
    shell: &Entity<Shell>,
    change: impl Fn(&mut Session, f32) + 'static,
) -> impl Fn(&Edit, &mut Window, &mut App) + 'static {
    held_until(shell, change, |_| {})
}

/// A text button that does `change`, one undo step.
pub(super) fn push(
    look: &Look,
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    change: impl Fn(&mut Session) + 'static,
) -> Button {
    let text = text.into();
    button(id, text).on_click(look.act(change))
}

/// A push button as wide as its text asks.
pub(super) fn button(id: impl Into<SharedString>, text: impl Into<SharedString>) -> Button {
    let text = text.into();
    let width = 16.0 + text.chars().count() as f32 * 6.6;
    Button::new(id.into()).text(text).width(width.max(24.0))
}

/// One of a row of choices, lit while chosen.
pub(super) fn tab(
    look: &Look,
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    on: bool,
    choose: impl Fn(&mut Session) + 'static,
) -> Button {
    let text = text.into();
    button(id, text).on(on).on_click(look.act(choose))
}

/// A box to tick with `name` beside it, when it has one.
pub(super) fn check(
    look: &Look,
    id: impl Into<SharedString>,
    name: &str,
    on: bool,
    set: impl Fn(&mut Session, bool) + 'static,
) -> Div {
    let square = Button::new(id.into())
        .look(ButtonLook::Field)
        .width(13.0)
        .height(13.0)
        .label(name.to_string())
        .lit(look.theme.button_on);
    let square = if on {
        square.icon(Icon::Check, 10.0)
    } else {
        square
    };
    let row = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(6.0))
        .child(look.toggle(square, on, set));
    if name.is_empty() {
        row
    } else {
        row.child(div().child(name.to_string()))
    }
}

/// A button that opens `items`; `pick` does what is chosen, one undo step.
pub(super) fn combo<A: Clone + 'static>(
    shell: &Entity<Shell>,
    id: impl Into<SharedString>,
    shown: impl Into<SharedString>,
    width: f32,
    items: impl Fn(&Session) -> Vec<Item<A>> + 'static,
    pick: impl Fn(&mut Session, A) + 'static,
) -> MenuButton {
    let chosen = move |shell: &mut Shell, a| pick(&mut shell.session, a);
    menu(shell, id, shown, width, items, chosen)
}

/// [`combo`] whose choice needs more of the shell than its session.
pub(super) fn menu<A: Clone + 'static>(
    shell: &Entity<Shell>,
    id: impl Into<SharedString>,
    shown: impl Into<SharedString>,
    width: f32,
    items: impl Fn(&Session) -> Vec<Item<A>> + 'static,
    pick: impl Fn(&mut Shell, A) + 'static,
) -> MenuButton {
    let shell = shell.clone();
    let pick = Rc::new(pick);
    MenuButton::pop_up(id.into(), shown)
        .width(width)
        .on_open(move |target: Target, window, cx| {
            let pick = pick.clone();
            shell.update(cx, |shell, cx| {
                let menu = menus::studio_menu(items(&shell.session));
                let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Below(target));
                shell.show(
                    spec,
                    move |shell, id, window, cx| {
                        if let Some(chosen) = menu.action(id) {
                            pick(shell, chosen);
                            shell.acted(window, cx);
                        }
                    },
                    window,
                    cx,
                );
            });
        })
}

/// [`combo`] of a plain list of names, `selected` marked; `set` is told the place chosen.
pub(super) fn list(
    shell: &Entity<Shell>,
    id: impl Into<SharedString>,
    names: Vec<String>,
    selected: usize,
    width: f32,
    set: impl Fn(&mut Session, usize) + 'static,
) -> MenuButton {
    let shown = names.get(selected).cloned().unwrap_or_default();
    combo(
        shell,
        id,
        shown,
        width,
        move |_| {
            let line = |(i, name): (usize, &String)| Item::checked(name.clone(), i == selected, i);
            names.iter().enumerate().map(line).collect()
        },
        set,
    )
}

/// The short name over a control, cut short when too long.
pub(super) fn caption(theme: Theme, name: impl Into<SharedString>) -> Div {
    div()
        .w_full()
        .min_w_0()
        .text_size(dp(10.0))
        .text_color(theme.text)
        .flex()
        .justify_center()
        .child(div().truncate().child(name.into()))
}

/// A knob with its name over it and its value under it, in a cell `KNOB_SIZE` large.
pub(super) fn knob_cell(
    theme: Theme,
    name: impl Into<SharedString>,
    knob: Knob,
    value: impl Into<SharedString>,
) -> Div {
    let (w, h) = prowave_studio::synth_window::dials::KNOB_SIZE;
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .items_center()
        .w(dp(w))
        .h(dp(h))
        .child(caption(theme, name))
        .child(div().flex().justify_center().child(knob.size(36.0)))
        .child(caption(theme, value))
}

/// A box with a title.
pub(super) fn boxed(theme: Theme, title: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(4.0))
        .p(dp(6.0))
        .border_dp(1.0)
        .border_color(theme.plugin_line)
        .rounded(dp(4.0))
        .child(strong(title))
}

pub(super) fn strong(text: impl Into<SharedString>) -> Div {
    div()
        .flex_shrink_0()
        .font_weight(gpui::FontWeight::BOLD)
        .child(text.into())
}

pub(super) fn weak(theme: Theme, text: impl Into<SharedString>) -> Div {
    div()
        .flex_shrink_0()
        .text_color(theme.text_dim)
        .child(text.into())
}

/// What went wrong, in red.
pub(super) fn error(theme: Theme, text: impl Into<SharedString>) -> Div {
    div()
        .flex_shrink_0()
        .text_color(theme.slot_missing)
        .child(text.into())
}

/// A row of controls.
pub(super) fn line() -> Div {
    div().flex().flex_shrink_0().items_center().gap(dp(6.0))
}

/// The column a window's parts are stacked in.
pub(super) fn body() -> Div {
    div().flex().flex_col().flex_none().gap(dp(6.0)).p(dp(10.0))
}

/// A named row: the name in a column `name_w` wide, then the control.
pub(super) fn row(name: impl Into<SharedString>, name_w: f32, control: impl IntoElement) -> Div {
    let name = name.into();
    line()
        .min_h(dp(20.0))
        .child(div().w(dp(name_w)).flex_shrink_0().child(name))
        .child(control)
}

/// The number as a slider of a range this wide shows it.
pub(super) fn figure(value: f32, min: f32, max: f32, unit: &str) -> String {
    let span = max - min;
    let digits = if span >= 100.0 {
        0
    } else if span > 10.0 {
        1
    } else {
        2
    };
    format!("{value:.digits$}{unit}")
}

/// A named slider with its value, from `min` to `max`, logarithmic with `log`.
#[allow(clippy::too_many_arguments)]
pub(super) fn slide(
    look: &Look,
    id: impl Into<SharedString>,
    name: &str,
    value: f32,
    (min, max): (f32, f32),
    unit: &str,
    log: bool,
    change: impl Fn(&mut Session, f32) + 'static,
) -> Div {
    let id: SharedString = id.into();
    let taper = if log && min > 0.0 {
        let span = (max / min).ln();
        Taper::mapped(
            move |v| (v / min).max(1.0).ln() / span,
            move |n| min * (span * n).exp(),
        )
    } else {
        Taper::linear(min, max)
    };
    let slider = Slider::new(id.clone(), value, taper)
        .width(120.0)
        .label(name.to_string())
        .on_edit(held(&look.shell, change));
    row(
        name.to_string(),
        96.0,
        line()
            .child(slider)
            .child(div().w(dp(72.0)).child(figure(value, min, max, unit))),
    )
}

/// The slider of a row of settings of `T`, which `of` finds in the session.
pub(super) fn setting<T: Clone + 'static>(
    look: &Look,
    id: impl Into<SharedString>,
    row: &'static Row<T>,
    held_value: &T,
    of: impl Fn(&mut Session, &mut dyn FnMut(&mut T)) + 'static,
) -> Div {
    let at = row.at;
    slide(
        look,
        id,
        tr(row.name),
        row.get(held_value),
        (row.min, row.max),
        row.unit,
        row.log,
        move |session, value| of(session, &mut |t| *at(t) = value),
    )
}

/// A number to drag or type.
#[allow(clippy::too_many_arguments)]
pub(super) fn number(
    look: &Look,
    id: impl Into<SharedString>,
    value: f32,
    (min, max): (f32, f32),
    per_point: f32,
    width: f32,
    show: impl Fn(f32) -> String + 'static,
    change: impl Fn(&mut Session, f32) + 'static,
) -> DragValue {
    DragValue::new(id.into(), value, min, max, per_point)
        .typed()
        .width(width)
        .height(18.0)
        .format(show)
        .on_edit(held(&look.shell, change))
}

/// [`number`] of whole values.
pub(super) fn whole(
    look: &Look,
    id: impl Into<SharedString>,
    value: f32,
    (min, max): (f32, f32),
    change: impl Fn(&mut Session, f32) + 'static,
) -> DragValue {
    let per_point = ((max - min) / 200.0).clamp(0.1, 100.0);
    number(
        look,
        id,
        value,
        (min, max),
        per_point,
        48.0,
        |v| format!("{v:.0}"),
        change,
    )
    .step(1.0)
}

/// A scrolling list of rows to pick from, `rows` of them, `height` points high.
pub(super) fn picker(
    theme: Theme,
    id: &'static str,
    handle: &gpui::ScrollHandle,
    height: f32,
    rows: Vec<gpui::AnyElement>,
    cx: &App,
) -> Div {
    let inner = div().flex().flex_col().flex_none().w_full().children(rows);
    div()
        .flex_shrink_0()
        .h(dp(height))
        .bg(theme.plugin_well)
        .rounded(dp(3.0))
        .child(prowave_ui_kit::scroll_area(
            id,
            handle,
            prowave_ui_kit::ScrollAxes::Vertical,
            inner,
            cx,
        ))
}

/// A row of a [`picker`] that does `choose` when clicked.
pub(super) fn choice_row(
    look: &Look,
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    on: bool,
    choose: impl Fn(&mut Session) + 'static,
) -> gpui::AnyElement {
    use gpui::StatefulInteractiveElement;
    let id: SharedString = id.into();
    let selector = id.clone();
    let act = look.act(choose);
    div()
        .id(id)
        .debug_selector(move || selector.to_string())
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(dp(18.0))
        .px(dp(6.0))
        .when_selected(on, look.theme)
        .on_click(move |_, window, cx| act(window, cx))
        .child(div().truncate().child(text.into()))
        .into_any_element()
}

trait Selected: Styled + Sized {
    fn when_selected(self, on: bool, theme: Theme) -> Self {
        if on {
            self.bg(theme.row_selected)
        } else {
            self
        }
    }
}

impl<E: Styled> Selected for E {}

//! Pedalboard: Input, Output and the eight macro knobs over the pedals, each a stompbox in its
//! group's colour with its knobs, its macro pop-ups and its footswitch. A knob set to a macro
//! follows that macro instead of its own position. The pedals scroll sideways.

use gpui::{
    div, AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Rgba,
    StatefulInteractiveElement, Styled, Window,
};
use prowave_document::i18n::{tr, trf};
use prowave_document::model::Insert;
use prowave_fx::pedalboard::{bank_of, idx, slots, SlotSettings, GROUPS, MAX_SLOTS, PEDALS};
use prowave_studio::fxp_pedalboard::{add, apply, group_colour, knob_value, swap, RowEdit, MACROS};
use prowave_studio::native_popup::Item;
use prowave_ui_kit::{
    dp, Anchoring, Button, ButtonLook, Knob, MenuButton, MenuSpec, Taper, Target,
};

use super::super::face::{Face, CELL_H};
use crate::shell::canvas::{alpha, colour};
use crate::shell::choices::{studio_menu, swatches};
use crate::shell::Shell;

const WIDTH: f32 = 968.0;
const PAD: f32 = 12.0;
const BOARD_H: f32 = 282.0;
const BOX_W: f32 = 132.0;
const BOX_H: f32 = 258.0;
const FOOT_H: f32 = 34.0;

pub(crate) fn size(_: &Insert) -> (f32, f32) {
    (WIDTH, 2.0 * PAD + CELL_H + BOARD_H + FOOT_H + 16.0)
}

fn row_of(bank: &[f32]) -> Vec<SlotSettings> {
    slots(bank).collect()
}

fn group_of(pedal: usize) -> Rgba {
    let group = pedal.checked_sub(1).and_then(|i| PEDALS.get(i));
    group.map_or_else(
        || colour(prowave_document::rgb::Rgb(0x60, 0x60, 0x66)),
        |p| colour(group_colour(p.group)),
    )
}

pub(crate) fn draw(face: &Face) -> AnyElement {
    let row = row_of(&face.bank());
    let knobs = [idx::INPUT, idx::OUTPUT]
        .into_iter()
        .chain((0..8).map(|m| idx::MACRO_A + m))
        .map(|p| face.knob_cell(p));
    let pedals = div()
        .id(face.id("board"))
        .debug_selector({
            let name = face.id("board");
            move || name.to_string()
        })
        .flex()
        .items_center()
        .gap(dp(10.0))
        .px(dp(10.0))
        .h(dp(BOARD_H))
        .w_full()
        .rounded(dp(6.0))
        .bg(prowave_ui_kit::hex(0x121214))
        .overflow_x_scroll()
        .children(
            row.iter()
                .enumerate()
                .map(|(at, slot)| pedal(face, at, *slot)),
        );
    let add = {
        let (shell, key) = (face.shell.clone(), face.key);
        MenuButton::pull_down(face.id("add-pedal"), tr("Add Pedal"))
            .width(120.0)
            .disabled(row.len() >= MAX_SLOTS)
            .on_open(move |target, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.open_pedal_list(key, None, target, window, cx);
                });
            })
    };
    let count = div()
        .id(face.id("pedal-count"))
        .debug_selector({
            let name = face.id("pedal-count");
            move || name.to_string()
        })
        .text_color(face.theme.text_dim)
        .child(trf("Pedals: {} of {}", &[&row.len(), &MAX_SLOTS]));
    div()
        .flex()
        .flex_col()
        .gap(dp(8.0))
        .p(dp(PAD))
        .child(div().flex().justify_between().children(knobs))
        .child(pedals)
        .child(
            div()
                .flex()
                .items_center()
                .gap(dp(10.0))
                .h(dp(FOOT_H))
                .child(add)
                .child(count),
        )
        .into_any_element()
}

/// One stompbox.
fn pedal(face: &Face, at: usize, slot: SlotSettings) -> gpui::Div {
    let info = slot.pedal.checked_sub(1).and_then(|i| PEDALS.get(i));
    let tint = group_of(slot.pedal);
    let body = if slot.on {
        alpha(tint, 0.6)
    } else {
        alpha(tint, 0.18)
    };
    let edit = |what: &str, text: &str, tip: &str, edit: RowEdit| {
        let run = face.on_shell(move |shell, key, window, cx| {
            shell.change_row(key, window, cx, |row| apply(row, edit));
        });
        Button::new(face.id(format!("pedal{at}-{what}")))
            .text(text.to_string())
            .width(22.0)
            .height(18.0)
            .label(tr(tip))
            .tooltip(tr(tip))
            .on_click(move |window, cx| run(window, cx))
    };
    let top = div()
        .flex()
        .justify_between()
        .child(
            div()
                .flex()
                .gap(dp(2.0))
                .child(edit("left", "‹", "Move Left", RowEdit::Left(at)))
                .child(edit("right", "›", "Move Right", RowEdit::Right(at))),
        )
        .child(edit("remove", "×", "Remove", RowEdit::Remove(at)));
    let knobs = info.map(|pedal| {
        div()
            .flex()
            .flex_wrap()
            .justify_center()
            .content_start()
            .h(dp(140.0))
            .children(
                pedal
                    .knobs
                    .iter()
                    .enumerate()
                    .filter(|(_, label)| !label.is_empty())
                    .map(|(k, label)| knob(face, at, k, label, slot)),
            )
    });
    let name = info.map_or_else(|| tr("Empty"), |p| p.name);
    let pick = {
        let shell = face.shell.clone();
        let key = face.key;
        MenuButton::pop_up(face.id(format!("pedal{at}-name")), name)
            .width(BOX_W - 16.0)
            .label(name)
            .on_open(move |target, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.open_pedal_list(key, Some(at), target, window, cx);
                });
            })
    };
    let footswitch = {
        let run = face.on_shell(move |shell, key, window, cx| {
            shell.change_row(key, window, cx, |row| {
                if let Some(s) = row.get_mut(at) {
                    s.on = !s.on;
                }
            });
        });
        Button::new(face.id(format!("pedal{at}-on")))
            .look(ButtonLook::Face)
            .text(if slot.on { tr("On") } else { tr("Off") })
            .width(BOX_W - 16.0)
            .height(30.0)
            .on(slot.on)
            .lit(alpha(tint, 0.9))
            .on_toggle(move |_, window, cx| run(window, cx))
    };
    let led = div()
        .size(dp(7.0))
        .rounded(dp(3.5))
        .bg(prowave_ui_kit::hex(if slot.on {
            0xff5040
        } else {
            0x40201c
        }));
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .items_center()
        .gap(dp(4.0))
        .w(dp(BOX_W))
        .h(dp(BOX_H))
        .p(dp(8.0))
        .rounded(dp(9.0))
        .border_2()
        .border_color(tint)
        .bg(body)
        .child(top.w_full())
        .child(led)
        .child(knobs.unwrap_or_else(|| div().h(dp(140.0))))
        .child(pick)
        .child(footswitch)
}

/// A knob of a pedal, with its name and the macro that drives it.
fn knob(face: &Face, at: usize, k: usize, label: &str, slot: SlotSettings) -> gpui::Div {
    let value = slot.knobs[k];
    let name: gpui::SharedString = label.to_string().into();
    let knob = Knob::new(
        face.id(format!("pedal{at}-knob{k}")),
        value / 10.0,
        Taper::linear(0.0, 1.0),
    )
    .arc(face.accent)
    .size(30.0)
    .label(name.clone())
    .format(|n| format!("{:.1}", knob_value(n)))
    .on_edit(face.bank_edit(move |bank, norm| {
        let mut row = row_of(bank);
        if let Some(s) = row.get_mut(at) {
            s.knobs[k] = knob_value(norm);
            *bank = bank_of(&row);
        }
    }));
    let shell = face.shell.clone();
    let key = face.key;
    let driven = slot.macros[k].min(MACROS.len() - 1);
    let macros = MenuButton::pop_up(face.id(format!("pedal{at}-macro{k}")), MACROS[driven])
        .width(40.0)
        .label(name.clone())
        .on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_macro_list(key, (at, k), driven, target, window, cx);
            });
        });
    div()
        .flex()
        .flex_col()
        .items_center()
        .w(dp(56.0))
        .h(dp(70.0))
        .child(knob)
        .child(div().text_size(dp(9.0)).whitespace_nowrap().child(name))
        .child(macros)
}

impl Shell {
    /// Changes the row of the window's Pedalboard in one step.
    fn change_row(
        &mut self,
        key: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Vec<SlotSettings>),
    ) {
        let Some((_, insert)) = self.plugin(key) else {
            return;
        };
        let mut row = row_of(&prowave_document::fx_banks::of(insert.kind, insert.bank));
        change(&mut row);
        self.plugin_bank(key, &bank_of(&row), window, cx);
    }

    /// The list of all pedals by group: to add one, or to swap the one in a slot for another.
    fn open_pedal_list(
        &mut self,
        key: u32,
        at: Option<usize>,
        under: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut items: Vec<Item<usize>> = Vec::new();
        for group in GROUPS {
            items.push(Item::Label(group.to_string()));
            let pedals = PEDALS.iter().enumerate().filter(|(_, p)| p.group == group);
            items.extend(pedals.map(|(i, p)| Item::action(p.name, i + 1)));
        }
        let mut menu = studio_menu(items);
        swatches(&mut menu, |&n| Some(group_of(n)));
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Below(under));
        self.show(
            spec,
            move |shell, id, window, cx| {
                let Some(number) = menu.action(id) else {
                    return;
                };
                shell.change_row(key, window, cx, |row| match at {
                    Some(at) => {
                        if let Some(s) = row.get_mut(at) {
                            swap(s, number);
                        }
                    }
                    None => add(row, number),
                });
            },
            window,
            cx,
        );
    }

    /// The macros a knob can follow.
    fn open_macro_list(
        &mut self,
        key: u32,
        (at, knob): (usize, usize),
        now: usize,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items: Vec<Item<usize>> = MACROS
            .iter()
            .enumerate()
            .map(|(m, name)| Item::checked(*name, m == now, m))
            .collect();
        let menu = studio_menu(items);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Over(target, now));
        self.show(
            spec,
            move |shell, id, window, cx| {
                let Some(m) = menu.action(id) else {
                    return;
                };
                shell.change_row(key, window, cx, |row| {
                    if let Some(s) = row.get_mut(at) {
                        s.macros[knob] = m;
                    }
                });
            },
            window,
            cx,
        );
    }
}

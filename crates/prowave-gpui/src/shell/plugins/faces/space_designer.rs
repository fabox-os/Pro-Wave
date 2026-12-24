//! Space Designer, laid out as Logic's and as the egui app draws it: the Sampled IR and
//! Synthesized IR tabs, the display mode bar, the response with its envelopes and the figures
//! under it, the parameter bar, the input, predelay, length, spread and output controls, and the
//! Output EQ along the foot. The window's View pop-up sets its size.

mod display;
mod panel;

use gpui::{
    div, AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, Rgba, Styled,
    Window,
};
use prowave_document::i18n::tr;
use prowave_document::model::Insert;
use prowave_engine::{sd, IR_NAMES};
use prowave_studio::native_popup::Item;
use prowave_studio::space_designer_ui::{ir_file_error, ir_index, ir_kind, response_name};
use prowave_ui_kit::{
    dp, hex, Anchoring, Button, ButtonLook, DragValue, Icon, MenuButton, MenuSpec, Target,
};

use super::super::face::Face;
use crate::shell::choices::studio_menu;
use crate::shell::Shell;

pub(crate) const WIDTH: f32 = 760.0;
pub(crate) use display::PLOT_W;
const TAB_H: f32 = 30.0;
const SUB_H: f32 = 34.0;
const OPTIONS_H: f32 = 34.0;
const FOOT_H: f32 = 36.0;

/// The colours of Logic's window.
pub(super) const PANEL: u32 = 0xe8e8e8;
pub(super) const ORANGE: u32 = 0xff6a30;
pub(super) const CURVE: u32 = 0x7ac0e0;
pub(super) const DARK: u32 = 0x16202c;
pub(super) const INK: u32 = 0x303030;
pub(super) const TEXT_DIM: u32 = 0x707070;

pub(crate) fn size(_: &Insert) -> (f32, f32) {
    let height = TAB_H + SUB_H + display::HEIGHT + display::READOUT_H + OPTIONS_H;
    (WIDTH, height + panel::HEIGHT + FOOT_H)
}

/// The size of the window, as a factor.
pub(super) fn factor(face: &Face) -> f32 {
    face.memory.zoom as f32 / 100.0
}

pub(crate) fn draw(face: &Face) -> AnyElement {
    let k = factor(face);
    let window = div()
        .flex()
        .flex_col()
        .w(dp(WIDTH * k))
        .bg(hex(PANEL))
        .text_color(hex(INK))
        .child(tabs(face, k))
        .child(mode_bar(face, k))
        .child(display::display(face, k))
        .child(display::readouts(face, k))
        .child(options(face, k))
        .child(panel::panel(face, k))
        .child(footer(face, k));
    // At a small size the header is the wider of the two.
    div()
        .flex()
        .justify_center()
        .child(window)
        .into_any_element()
}

/// Text of `size` points at `x`, `y` of its row, both at 100 %.
pub(super) fn label(k: f32, x: f32, y: f32, size: f32, colour: u32, text: impl IntoElement) -> Div {
    div()
        .absolute()
        .left(dp(x * k))
        .top(dp(y * k))
        .text_size(dp(size * k))
        .line_height(dp(size * 1.3 * k))
        .text_color(hex(colour))
        .whitespace_nowrap()
        .child(text)
}

/// Something at `x`, `y` of its row.
pub(super) fn at(k: f32, x: f32, y: f32, child: impl IntoElement) -> Div {
    div().absolute().left(dp(x * k)).top(dp(y * k)).child(child)
}

/// A figure of `param` in a box, dragged up and down; double click for its default.
#[allow(clippy::too_many_arguments)]
pub(super) fn figure(
    face: &Face,
    k: f32,
    param: usize,
    (lo, hi): (f32, f32),
    per_point: f32,
    width: f32,
    ink: Rgba,
    text: impl Fn(f32) -> String + 'static,
) -> DragValue {
    let info = face.info(param);
    DragValue::new(
        face.id(format!("box{param}")),
        face.values.value(param),
        lo.max(info.min),
        hi.min(info.max),
        per_point,
    )
    .bare()
    .ink(ink)
    .default_value(info.default)
    .disabled(!face.values.free(param))
    .width(width * k)
    .height(22.0 * k)
    .text_size(11.5 * k)
    .label(info.name)
    .format(text)
    .on_edit(face.edit(param))
}

/// A light box round a figure on the light panel.
fn boxed(k: f32, child: impl IntoElement) -> Div {
    div()
        .rounded(dp(4.0 * k))
        .bg(hex(0xf4f4f4))
        .border_1()
        .border_color(hex(0xaaaaaa))
        .child(child)
}

/// Sampled IR and Synthesized IR.
fn tabs(face: &Face, k: f32) -> Div {
    let kind = ir_kind(&face.values.insert.params);
    let tab = |n: u8, text: &'static str| {
        let on = (kind == 1) == (n == 1);
        let run = face.on_shell(move |shell, key, window, cx| {
            shell.plugin_set_many(key, &[(sd::IR_TYPE, f32::from(n))], window, cx);
        });
        Button::new(face.id(format!("tab{n}")))
            .look(ButtonLook::Plain)
            .text(tr(text))
            .grow()
            .height(TAB_H * k)
            .on(on)
            .lit(hex(PANEL))
            .lit_ink(hex(ORANGE))
            .ink(hex(TEXT_DIM))
            .disabled(!face.values.free(sd::IR_TYPE))
            .on_toggle(move |now, window, cx| {
                if now {
                    run(window, cx);
                }
            })
    };
    div()
        .flex()
        .h(dp(TAB_H * k))
        .bg(hex(0xc0c0c0))
        .child(tab(0, "SAMPLED IR"))
        .child(tab(1, "SYNTHESIZED IR"))
}

/// A button with a power symbol: the symbol switches the thing on or off, the rest of the
/// button shows its envelope in the display (`show`, the Filter Envelope when `true`).
fn toggle(
    face: &Face,
    k: f32,
    what: &'static str,
    text: &'static str,
    param: usize,
    width: f32,
    show: Option<bool>,
) -> Div {
    let on = face.values.insert.params[param] >= 0.5;
    let shown = show.is_some_and(|filter| face.memory.filter_view == filter);
    let ink = if on { CURVE } else { 0x808080 };
    let power = face.on_shell(move |shell, key, window, cx| {
        let Some((_, insert)) = shell.plugin(key) else {
            return;
        };
        let value = 1.0 - insert.params[param].round();
        shell.plugin_set_many(key, &[(param, value)], window, cx);
        if let Some(filter) = show {
            shell.remember(key, |m| m.filter_view = filter, window, cx);
        }
    });
    let select = face.on_shell(move |shell, key, window, cx| {
        if let Some(filter) = show {
            shell.remember(key, |m| m.filter_view = filter, window, cx);
        }
    });
    let button = Button::new(face.id(format!("{what}-power")))
        .look(ButtonLook::Plain)
        .icon(Icon::Power, 11.0 * k)
        .width(24.0 * k)
        .height(22.0 * k)
        .ink(hex(ink))
        .label(tr(text))
        .disabled(!face.values.free(param))
        .on_click(move |window, cx| power(window, cx));
    let name = Button::new(face.id(what.to_string()))
        .look(ButtonLook::Plain)
        .text(tr(text))
        .width((width - 24.0) * k)
        .height(22.0 * k)
        .ink(hex(if on { CURVE } else { 0x9a9a9a }))
        .on_click(move |window, cx| select(window, cx));
    div()
        .flex()
        .rounded(dp(3.0 * k))
        .bg(hex(0x24303e))
        .border_b_2()
        .border_color(if shown { hex(CURVE) } else { hex(0x24303e) })
        .text_size(dp(11.5 * k))
        .child(button)
        .child(name)
}

/// The envelope buttons, the response's name and the Output EQ.
fn mode_bar(face: &Face, k: f32) -> Div {
    let (shell, key) = (face.shell.clone(), face.key);
    let response = MenuButton::pop_up(face.id("ir"), response_name(&face.values.insert))
        .width(250.0 * k)
        .label(tr("Settings"))
        .on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_ir_list(key, target, window, cx);
            });
        });
    let error = ir_file_error(face.values.insert.ir_file).map(|e| {
        div()
            .id(face.id("ir-error"))
            .debug_selector({
                let name = face.id("ir-error");
                move || name.to_string()
            })
            .absolute()
            .left(dp(262.0 * k))
            .top(dp(27.0 * k))
            .text_size(dp(9.0 * k))
            .text_color(hex(0xe07060))
            .whitespace_nowrap()
            .child(e)
    });
    div()
        .relative()
        .h(dp(SUB_H * k))
        .bg(hex(DARK))
        .text_color(hex(0xd0d0d0))
        .child(at(
            k,
            10.0,
            6.0,
            toggle(
                face,
                k,
                "volume-env",
                "Volume Env",
                sd::VOLUME_ENV,
                120.0,
                Some(false),
            ),
        ))
        .child(at(
            k,
            138.0,
            6.0,
            toggle(
                face,
                k,
                "filter-env",
                "Filter Env",
                sd::FILTER_ENV,
                110.0,
                Some(true),
            ),
        ))
        .child(at(k, 262.0, 7.0, response))
        .child(label(k, 528.0, 9.0, 11.5, 0x9a9a9a, tr("Stereo")))
        .child(at(
            k,
            612.0,
            6.0,
            toggle(
                face,
                k,
                "output-eq",
                "Output EQ",
                sd::OUTPUT_EQ,
                134.0,
                None,
            ),
        ))
        .children(error)
}

/// Quality, IR Offset, Reverse and the settings of a synthesized response.
fn options(face: &Face, k: f32) -> Div {
    let params = face.values.insert.params;
    let high = face.values.value(sd::QUALITY) >= 0.5;
    let quality = {
        let (shell, key) = (face.shell.clone(), face.key);
        MenuButton::pop_up(
            face.id("quality"),
            if high { tr("High") } else { tr("Low") },
        )
        // Narrower than this, the word would be cut.
        .width((64.0 * k).max(60.0))
        .label(tr("Quality:"))
        .disabled(!face.values.free(sd::QUALITY))
        .on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_quality(key, high, target, window, cx);
            });
        })
    };
    let reverse = {
        let run = face.on_shell(move |shell, key, window, cx| {
            let Some((_, insert)) = shell.plugin(key) else {
                return;
            };
            let value = 1.0 - insert.params[sd::REVERSE].round();
            shell.plugin_set_many(key, &[(sd::REVERSE, value)], window, cx);
        });
        Button::new(face.id("reverse"))
            .text(tr("Reverse"))
            .width(74.0 * k)
            .height(22.0 * k)
            .on(params[sd::REVERSE] >= 0.5)
            .lit(hex(0xff8a50))
            .disabled(!face.values.free(sd::REVERSE))
            .on_toggle(move |_, window, cx| run(window, cx))
    };
    let offset = figure(
        face,
        k,
        sd::IR_OFFSET,
        (0.0, 2.0),
        0.005,
        60.0,
        hex(ORANGE),
        |v| format!("{v:.2} s"),
    );
    let mut row = div()
        .relative()
        .h(dp(OPTIONS_H * k))
        .bg(hex(0xd4d4d4))
        .child(label(k, 18.0, 9.0, 11.5, INK, tr("Quality:")))
        // The pop-up is dark, on a panel with dark ink.
        .child(at(
            k,
            72.0,
            6.0,
            div().text_color(face.theme.text).child(quality),
        ))
        .child(label(k, 176.0, 9.0, 11.5, INK, tr("IR Offset:")))
        .child(at(k, 236.0, 6.0, boxed(k, offset)))
        .child(at(k, 316.0, 6.0, reverse));
    if ir_kind(&params) == 1 {
        let mut synth = div().flex().items_center().gap(dp(10.0 * k));
        for (param, text) in [
            (sd::DENSITY, "Density"),
            (sd::DIFFUSE, "Diffuse"),
            (sd::EARLY, "Early Reflections"),
        ] {
            let value = figure(face, k, param, (0.0, 1.0), 0.004, 44.0, hex(ORANGE), |v| {
                format!("{:.0} %", v * 100.0)
            });
            let name = div()
                .text_size(dp(10.5 * k))
                .whitespace_nowrap()
                .child(tr(text));
            let pair = div().flex().items_center().gap(dp(4.0 * k));
            synth = synth.child(pair.child(name).child(boxed(k, value)));
        }
        row = row.child(at(k, 402.0, 6.0, synth));
    }
    row
}

/// The Output EQ's two shelves, while it is on, and the plug-in's name.
fn footer(face: &Face, k: f32) -> Div {
    let mut row = div()
        .relative()
        .h(dp(FOOT_H * k))
        .bg(hex(0xdcdcdc))
        .child(label(k, 322.0, 8.0, 17.0, 0x666666, "Space Designer"));
    if face.values.insert.params[sd::OUTPUT_EQ] >= 0.5 {
        row = row.child(label(k, 18.0, 11.0, 10.5, TEXT_DIM, tr("Output EQ")));
        for (n, (param, text)) in [(sd::OUT_LO, "Low"), (sd::OUT_HI, "High")]
            .into_iter()
            .enumerate()
        {
            let x = 88.0 + n as f32 * 104.0;
            let value = figure(
                face,
                k,
                param,
                (-12.0, 12.0),
                0.05,
                58.0,
                hex(ORANGE),
                |v| format!("{v:+.1} dB"),
            );
            row = row.child(label(k, x, 11.0, 10.5, INK, tr(text))).child(at(
                k,
                x + 30.0,
                7.0,
                boxed(k, value),
            ));
        }
    }
    row
}

impl Shell {
    /// The display mode bar's list: the built-in responses and a file.
    fn open_ir_list(
        &mut self,
        key: u32,
        under: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, insert)) = self.plugin(key) else {
            return;
        };
        let kind = ir_kind(&insert.params);
        let index = ir_index(&insert.params);
        let mut items: Vec<Item<Option<usize>>> = IR_NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| Item::checked(*name, kind == 0 && i == index, Some(i)))
            .collect();
        items.push(Item::Separator);
        items.push(Item::action(tr("Load Impulse Response File…"), None));
        if let Some(error) = ir_file_error(insert.ir_file) {
            items.push(Item::Label(error));
        }
        let menu = studio_menu(items);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Below(under));
        self.show(
            spec,
            move |shell, id, window, cx| match menu.action(id) {
                // Only the response changes; the envelope and the rest stay.
                Some(Some(i)) => {
                    let values = [(sd::IR_TYPE, 0.0), (sd::IR_INDEX, i as f32)];
                    shell.plugin_set_many(key, &values, window, cx);
                }
                Some(None) => shell.plugin_load_ir(key, window, cx),
                None => {}
            },
            window,
            cx,
        );
    }

    fn open_quality(
        &mut self,
        key: u32,
        high: bool,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = vec![
            Item::checked(tr("High"), high, 1.0_f32),
            Item::checked(tr("Low"), !high, 0.0),
        ];
        let menu = studio_menu(items);
        let spec = MenuSpec::new(
            menu.entries.clone(),
            Anchoring::Over(target, usize::from(!high)),
        );
        self.show(
            spec,
            move |shell, id, window, cx| {
                if let Some(value) = menu.action(id) {
                    shell.plugin_set_many(key, &[(sd::QUALITY, value)], window, cx);
                }
            },
            window,
            cx,
        );
    }
}

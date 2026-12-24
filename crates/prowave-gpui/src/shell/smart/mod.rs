//! Smart Controls: eight knobs on the selected track or the Stereo Out, and what each moves.

mod mapping;

use gpui::{
    div, App, Div, InteractiveElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled,
};
use prowave_document::smart_layout::KNOBS;
use prowave_studio::smart_controls::{self, KNOB_TRAVEL};
use prowave_studio::smart_targets::Scope;
use prowave_studio::Bottom;
use prowave_ui_kit::{dp, scroll_area, Button, ButtonLook, DpStyled, Knob, ScrollAxes, Taper};

use super::choices::say;
use super::controls::Param;
use super::parts::{spacer, tool, toolbar};
use super::Look;

pub(super) use mapping::MappingName;

const KNOB_ROW_H: f32 = 112.0;
/// The widest a knob's cell gets.
const CELL_W: f32 = 130.0;
const KNOB_SIZE: f32 = 44.0;

fn header(look: &Look, scope: Scope) -> Div {
    let smart = &look.view().smart;
    let master = smart.master || look.project().tracks.is_empty();
    let pick = |id, text: &'static str, on: bool, to_master: bool| {
        let button = Button::new(id).look(ButtonLook::Plain).text(say(text));
        look.toggle(button, on, move |s, _| s.ui.smart.master = to_master)
    };
    let name = match scope {
        Scope::Track(t) => look.project().tracks[t].name.clone(),
        Scope::Master => say("Stereo Out").to_string(),
    };
    let mapping = Button::new("smart-mapping")
        .look(ButtonLook::Plain)
        .text(say("Mapping"))
        .tooltip(say("Choose what each knob moves"));
    let mapping = look.toggle(mapping, smart.mapping, |s, on| {
        s.ui.smart.mapping = on;
        if !on {
            s.ui.smart.learn = None;
        }
    });
    let close = tool("smart-close", prowave_ui_kit::Icon::Close, "Close")
        .on_click(look.act(|s| s.ui.bottom = Bottom::Mixer));
    toolbar(look)
        .child(close)
        .child(say("Smart Controls"))
        .child(spacer())
        .child(pick("smart-track", "Track", !master, false))
        .child(pick("smart-master", "Master", master, true))
        .child(div().font_weight(gpui::FontWeight::BOLD).child(name))
        .child(mapping)
        .child(spacer())
}

/// The cell of knob `i`.
fn cell(look: &Look, scope: Scope, i: usize) -> gpui::Stateful<Div> {
    let p = look.project();
    let smart = &look.view().smart;
    let knob = smart_controls::knobs(p, scope)[i].clone();
    let value = smart_controls::knob_value(p, scope, &knob);
    let held = smart.drag.filter(|(k, _)| *k == i).map(|(_, v)| v);
    let name = smart_controls::knob_name(p, scope, &knob);
    let name = if value.is_none() && name.is_empty() {
        "\u{2014}".to_string()
    } else {
        name
    };
    let learning = smart.learn.is_some();
    let mut control = Knob::new(
        SharedString::from(format!("smart-knob-{i}")),
        held.or(value).unwrap_or(0.0),
        Taper::linear(0.0, 1.0),
    )
    .size(KNOB_SIZE)
    .travel(KNOB_TRAVEL)
    .bipolar()
    .label(name.clone())
    .disabled(value.is_none());
    // Learn listens for a control moved elsewhere, not for these knobs.
    if !learning {
        let reset = look.on_shell(move |shell, window, cx| shell.reset_smart_knob(i, window, cx));
        control = control.on_edit(look.edit(Param::Smart(i))).on_reset(reset);
    }
    let select = look.on_shell(move |shell, window, cx| {
        if shell.session.ui.smart.knob != i {
            shell.session.ui.smart.knob = i;
            shell.tick(window, cx);
        }
    });
    let line = |text: String, color| {
        div()
            .w_full()
            .text_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_color(color)
            .child(text)
    };
    let ink = if value.is_some() {
        look.theme.text
    } else {
        look.theme.text_dim
    };
    let tip = smart_controls::tooltip(p, scope, i, &knob);
    let id = SharedString::from(format!("smart-cell-{i}"));
    let cell = div()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .max_w(dp(CELL_W))
        .items_center()
        .gap(dp(4.0))
        .py(dp(10.0))
        .px(dp(4.0))
        .rounded(dp(6.0))
        .tooltip(prowave_ui_kit::tooltip(tip))
        .capture_any_mouse_down(move |_, window, cx| select(window, cx))
        .child(control)
        .child(line(name, ink))
        .children(
            smart_controls::knob_text(p, scope, &knob)
                .map(|text| line(text, look.theme.text_dim).text_size(dp(10.5))),
        );
    if smart.mapping && smart.knob == i {
        cell.bg(look.theme.button)
    } else {
        cell
    }
}

/// The pane, as high as the editors'.
pub(super) fn pane(look: &Look, mapping_name: Option<&MappingName>, cx: &App) -> Div {
    let scope = smart_controls::scope(look.project(), look.view());
    let knobs = (0..KNOBS).fold(
        div()
            .flex()
            .flex_shrink_0()
            .justify_center()
            .gap(dp(4.0))
            .px(dp(8.0))
            .h(dp(KNOB_ROW_H)),
        |row, i| row.child(cell(look, scope, i)),
    );
    let mapping = look.view().smart.mapping.then(|| {
        div()
            .flex_1()
            .min_h_0()
            .border_t_dp(1.0)
            .border_color(look.theme.split)
            .child(scroll_area(
                "smart-mappings",
                &look.scrolls.mappings,
                ScrollAxes::Vertical,
                mapping::view(look, scope, mapping_name),
                cx,
            ))
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .h(dp(look.editor_h - 1.0))
        .bg(look.theme.mixer_bg)
        .child(header(look, scope))
        .child(knobs)
        .children(mapping)
}

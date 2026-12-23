//! The Mixer pane: its menu bar, the column of row labels and the strips.

use gpui::{div, Div, ParentElement, Styled};
use prowave_ui_kit::{dp, icon, DpStyled, Icon};

use super::parts::{caption, menu_button, popup, spacer, tool, toolbar};
use super::strip::{
    strip, Kind, Rows, DB_H, FADER_SCALE, GROUP_H, INPUT_H, OUTPUT_H, PAN_H, SENDS_H,
};
use super::Look;

/// The strips area below the menu bar.
pub(super) fn mixer(look: &Look) -> Div {
    let t = look.theme;
    let height = look.layout.pane_h - look.m.toolbar_h;
    let rows = Rows::fitting(height);
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .h(dp(look.layout.pane_h))
        .bg(t.mixer_bg)
        .border_t_dp(1.0)
        .border_color(t.split)
        .child(bar(look))
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(labels(look, rows))
                .child(strip(look, Kind::Audio, "Audio 1", rows))
                .child(strip(look, Kind::Output, "Stereo Out", rows))
                .child(strip(look, Kind::Master, "Master", rows)),
        )
}

fn bar(look: &Look) -> Div {
    let w = look.layout.main_w;
    let t = look.theme;
    let modes = ["Single", "Tracks", "All"];
    let mode = modes
        .iter()
        .enumerate()
        .fold(div().flex(), |row, (i, name)| {
            let b = div()
                .flex()
                .justify_center()
                .w(dp(52.0))
                .rounded(dp(look.m.radius))
                .child(*name);
            row.child(if i == 1 { b.bg(t.button_on) } else { b })
        });
    let chips = [
        "Audio",
        "Inst",
        "Aux",
        "Bus",
        "Input",
        "Output",
        "Master/VCA",
        "MIDI",
    ];
    let filters = chips.iter().fold(div().flex().gap(dp(1.0)), |row, name| {
        row.child(
            div()
                .flex()
                .flex_shrink_0()
                .px(dp(7.0))
                .rounded(dp(look.m.radius - 1.0))
                .bg(t.button_on)
                .child(*name),
        )
    });
    toolbar(look)
        .child(tool(look, Icon::BackUp, false))
        .child(menu_button(look, "Edit"))
        .child(menu_button(look, "Options"))
        .child(menu_button(look, "View"))
        .children((w >= 1400.0).then(|| caption(look, "Sends on Faders:")))
        .children((w >= 1400.0).then(|| tool(look, Icon::Power, false)))
        .children((w >= 1400.0).then(|| popup(look, "Off", 90.0)))
        .child(spacer())
        .child(mode)
        .child(spacer())
        .children((w >= 1000.0).then_some(filters))
        .children((w < 1000.0).then(|| icon(Icon::ChevronRight, 12.0, t.text_dim)))
}

fn labels(look: &Look, rows: Rows) -> Div {
    let t = look.theme;
    let line = |text: &'static str, height: f32| {
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_end()
            .h(dp(height))
            .pr(dp(6.0))
            .child(text)
    };
    // A short Mixer has room for every other figure only.
    let step = if look.layout.pane_h < 420.0 { 2 } else { 1 };
    let scale = FADER_SCALE.iter().step_by(step).fold(
        div().relative().flex_1().min_h_0(),
        |col, &(db, at)| {
            // As the fader places its ticks: the ends are half a cap inside the area.
            let cap = look.m.fader_cap_h;
            col.child(
                div()
                    .absolute()
                    .right(dp(6.0))
                    .top(gpui::relative(at))
                    .mt(dp(cap / 2.0 - at * cap - 5.0))
                    .text_size(dp(8.0))
                    .line_height(dp(10.0))
                    .child(db),
            )
        },
    );
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(look.m.mixer_label_w))
        .h_full()
        .border_r_dp(1.0)
        .border_color(t.split)
        .text_size(dp(10.0))
        .text_color(t.label)
        .child(line("Input", INPUT_H))
        .child(line(
            "Audio FX",
            rows.inserts as f32 * look.m.slot_pitch - (look.m.slot_pitch - look.m.slot_h),
        ))
        .children(rows.sends.then(|| line("Sends", SENDS_H)))
        .child(line("Output", OUTPUT_H))
        .child(line("Group", GROUP_H))
        .child(line("Pan", PAN_H))
        .child(line("dB", DB_H))
        .child(scale)
        // R I, M S and the name block below the faders.
        .child(div().h(dp(16.0 + 20.0 + 3.0 + look.m.name_block_h)))
}

//! The Mixer pane: its menu bar, the column of row labels and the strips.

use gpui::{div, App, Div, ParentElement, Styled};
use prowave_document::fader::db_to_frac;
use prowave_ui_kit::{dp, icon, scroll_area, Button, ButtonLook, DpStyled, Icon, ScrollAxes};

use super::choices::{Choice, Toolbar};
use super::demo::{MASTER, STEREO_OUT};
use super::parts::{caption, spacer, tool, toolbar};
use super::strip::{strip, Rows, ARM_H, DB_H, GROUP_H, INPUT_H, MUTE_H, OUTPUT_H, PAN_H, SENDS_H};
use super::Look;

/// The dB figures beside the faders, after Logic.
const FIGURES: [(f32, &str); 9] = [
    (6.0, "6"),
    (3.0, "3"),
    (0.0, "0"),
    (-3.0, "-3"),
    (-6.0, "-6"),
    (-10.0, "-10"),
    (-20.0, "-20"),
    (-40.0, "-40"),
    (-60.0, "∞"),
];

const MODES: [&str; 3] = ["single", "tracks", "all"];

/// The strips area below the menu bar.
pub(super) fn mixer(look: &Look, cx: &App) -> Div {
    let t = look.theme;
    let height = look.layout.pane_h - look.m.toolbar_h;
    let rows = Rows::fitting(height);
    let tracks = look.demo.tracks().map(|track| (track, "filter Audio"));
    let outputs = [(STEREO_OUT, "filter Output"), (MASTER, "filter Master/VCA")];
    let strips = div().flex().h_full().children(
        tracks
            .chain(outputs)
            .filter(|&(_, filter)| look.demo.is_lit(filter))
            .map(|(channel, _)| strip(look, "mixer", channel, rows)),
    );
    // The row names stay; the strips scroll sideways under the pointer.
    let area = div()
        .flex()
        .flex_1()
        .min_h_0()
        .child(labels(look, rows))
        .child(div().flex_1().min_w_0().h_full().child(scroll_area(
            "strips",
            &look.scrolls.mixer,
            ScrollAxes::Horizontal,
            strips,
            cx,
        )));
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .h(dp(look.layout.pane_h))
        .bg(t.mixer_bg)
        .border_t_dp(1.0)
        .border_color(t.split)
        .child(bar(look))
        .child(area)
}

fn bar(look: &Look) -> Div {
    let w = look.layout.main_w;
    let t = look.theme;
    let mode = [
        ("Single", MODES[0]),
        ("Tracks", MODES[1]),
        ("All", MODES[2]),
    ]
    .into_iter()
    .fold(div().flex(), |row, (text, name)| {
        let button = Button::new(name)
            .look(ButtonLook::Plain)
            .text(text)
            .width(52.0);
        row.child(look.choice(button, &MODES, name))
    });
    let chips = [
        ("Audio", "filter Audio"),
        ("Inst", "filter Inst"),
        ("Aux", "filter Aux"),
        ("Bus", "filter Bus"),
        ("Input", "filter Input"),
        ("Output", "filter Output"),
        ("Master/VCA", "filter Master/VCA"),
        ("MIDI", "filter MIDI"),
    ];
    let filters = chips
        .into_iter()
        .fold(div().flex().gap(dp(1.0)), |row, (text, name)| {
            let button = Button::new(name).look(ButtonLook::Plain).text(text);
            row.child(look.switch(button, name))
        });
    let power = tool("sends-on-faders", Icon::Power, "Sends on Faders");
    toolbar(look)
        .child(tool("mixer-up", Icon::BackUp, "Back"))
        .child(look.pull_down("mixer-edit", "Edit", Toolbar::MixerEdit))
        .child(look.pull_down("mixer-options", "Options", Toolbar::MixerOptions))
        .child(look.pull_down("mixer-view", "View", Toolbar::MixerView))
        .children((w >= 1400.0).then(|| caption(look, "Sends on Faders:")))
        .children((w >= 1400.0).then(|| look.switch(power, "sends on faders")))
        .children((w >= 1400.0).then(|| {
            look.pop_up("sends-bus", Choice::SendsOnFaders)
                .width(90.0)
                .label("Sends on Faders")
        }))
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
    let figures = FIGURES.iter().step_by(step).fold(
        div().relative().flex_1().min_h_0(),
        |column, &(db, figure)| {
            // As the fader places its ticks: the ends are half a cap inside the area.
            let (cap, at) = (look.m.fader_cap_h, 1.0 - db_to_frac(db));
            column.child(
                div()
                    .absolute()
                    .right(dp(6.0))
                    .top(gpui::relative(at))
                    .mt(dp(cap / 2.0 - at * cap - 5.0))
                    .text_size(dp(8.0))
                    .line_height(dp(10.0))
                    .child(figure),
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
        .child(figures)
        // R I, M S and the name block below the faders.
        .child(div().h(dp(ARM_H + MUTE_H + 3.0 + look.m.name_block_h)))
}

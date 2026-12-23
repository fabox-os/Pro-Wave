//! The control bar: view buttons, transport, the LCD in the middle, then solo, count-in,
//! metronome, master level and the list and browser buttons.

use gpui::{div, Div, IntoElement, ParentElement, Styled};
use prowave_ui_kit::{dp, icon, Button, ButtonLook, DpStyled, DragValue, Icon, Slider, Taper};

use super::choices::bar_tip;
use super::demo::{Demo, Param, MASTER};
use super::layout::{LEFT_GROUPS_W, RIGHT_GROUPS_W};
use super::parts::{bar_button, capsule, spacer};
use super::{texts, Look, Pane};

pub(super) fn control_bar(look: &Look) -> Div {
    let t = look.theme;
    let solo = bar_button("solo", Icon::Solo, "Solo");
    let count = Button::new("count-in")
        .look(ButtonLook::Bar)
        .text("1234")
        .label("Count-in")
        .tooltip(bar_tip("countin"));
    let metronome =
        bar_button("metronome", Icon::Metronome, "Metronome").tooltip(bar_tip("metronome"));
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
                .child(panes(look))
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
                .child(capsule(look).child(look.switch(solo, "solo mode")))
                .child(
                    capsule(look)
                        .child(look.switch(count, "count-in"))
                        .child(look.switch(metronome, "metronome")),
                )
                .children(look.layout.master_meter.then(|| master_volume(look)))
                .child(spacer())
                .child(lists(look)),
        )
}

fn views(look: &Look) -> Div {
    let inspector =
        bar_button("view-inspector", Icon::Inspector, "Inspector").tooltip(bar_tip("view1"));
    let inspector = look.toggle(inspector, look.layout.inspector, |demo, on| {
        demo.inspector = on;
    });
    let library = bar_button("view-library", Icon::Library, "Library").tooltip(bar_tip("view0"));
    let help = bar_button("view-help", Icon::QuickHelp, "Quick Help").tooltip(bar_tip("view2"));
    let toolbar = bar_button("view-toolbar", Icon::Toolbar, "Toolbar").tooltip(bar_tip("view3"));
    capsule(look)
        .child(look.switch(library, "library"))
        .child(inspector)
        .child(look.switch(help, "quick help"))
        .child(look.switch(toolbar, "toolbar"))
}

fn panes(look: &Look) -> Div {
    let pane = |button: Button, shows: Pane| {
        look.toggle(button, look.demo.pane == shows, move |demo, _| {
            demo.pane = shows;
        })
    };
    let smart =
        bar_button("pane-smart", Icon::SmartControls, "Smart Controls").tooltip(bar_tip("panes0"));
    capsule(look)
        .child(look.switch(smart, "smart controls"))
        .child(pane(
            bar_button("pane-mixer", Icon::Mixer, "Mixer").tooltip(bar_tip("panes1")),
            Pane::Mixer,
        ))
        .child(pane(
            bar_button("pane-editors", Icon::Editors, "Editors").tooltip(bar_tip("panes2")),
            Pane::Editor,
        ))
}

fn transport(look: &Look) -> Div {
    let t = look.theme;
    let button = |id, name, label| bar_button(id, name, label).width(34.0);
    let stop = button("stop", Icon::Stop, "Stop").on_click(look.act(|demo| {
        demo.playing = false;
        demo.recording = false;
    }));
    let play = look.toggle(
        button("play", Icon::Play, "Play")
            .lit(t.play_on)
            .lit_ink(t.text)
            .tooltip(bar_tip("play")),
        look.demo.playing,
        |demo, on| demo.playing = on,
    );
    let record = look.toggle(
        button("record", Icon::Record, "Record")
            .ink(t.record)
            .lit(t.record)
            .lit_ink(t.text)
            .tooltip(bar_tip("rec")),
        look.demo.recording,
        |demo: &mut Demo, on| {
            demo.recording = on;
            demo.playing |= on;
        },
    );
    let cycle = look.toggle(
        button("cycle", Icon::Cycle, "Cycle").tooltip(bar_tip("cycle")),
        look.demo.cycle,
        |demo, on| demo.cycle = on,
    );
    capsule(look)
        .child(stop)
        .child(play)
        .child(record)
        .child(cycle)
}

fn lists(look: &Look) -> Div {
    [
        ("lists", Icon::ListEditors, "List Editors", "right0"),
        ("note-pad", Icon::NotePad, "Note Pad", "right1"),
        ("loops", Icon::Loops, "Loop Browser", "right2"),
        ("browsers", Icon::Browsers, "Browsers", "right3"),
    ]
    .into_iter()
    .fold(capsule(look), |row, (id, name, label, tip)| {
        row.child(look.switch(bar_button(id, name, label).tooltip(bar_tip(tip)), id))
    })
}

/// A figure of the LCD over its caption.
fn readout(look: &Look, value: impl IntoElement, label: &'static str, width: f32) -> Div {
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

/// The tempo and the upper figure of the signature, dragged up and down like Logic's.
fn lcd_value(look: &Look, value: DragValue, param: Param) -> DragValue {
    value
        .bare()
        .height(20.0)
        .text_size(17.0)
        .ink(look.theme.lcd_text)
        .on_edit(look.edit(param))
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
    // The egui LCD's tempo moves half a BPM per point.
    let tempo = DragValue::new("lcd-tempo", look.demo.tempo, 5.0, 990.0, 0.5)
        .step(0.5)
        .width(40.0)
        .label("Tempo")
        .format(|bpm| {
            if bpm.fract() == 0.0 {
                format!("{bpm:.0}")
            } else {
                format!("{bpm:.1}")
            }
        });
    // Ten points of drag a beat, as in the egui LCD.
    let beats = DragValue::new("lcd-beats", look.demo.beats, 1.0, 32.0, 0.1)
        .step(1.0)
        .width(30.0)
        .label("Beats per bar")
        .format(|beats| format!("{beats:.0}/4"));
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
        .child(readout(
            look,
            lcd_value(look, tempo, Param::Tempo),
            "TEMPO",
            40.0,
        ))
        .child(line())
        .child(readout(
            look,
            lcd_value(look, beats, Param::Beats),
            "TIME",
            30.0,
        ))
        .children((w >= 320.0).then(line))
        .children((w >= 320.0).then(|| readout(look, "Cmaj", "KEY", 46.0)))
        .child(icon(Icon::ChevronDown, 10.0, look.theme.lcd_label))
}

/// The master volume with the output's meter inside, as in the egui app.
fn master_volume(look: &Look) -> Slider {
    let levels = look.demo.channels[MASTER].meter.levels();
    Slider::new(
        "master-volume",
        look.demo.master_volume,
        Taper::linear(0.0, 1.0),
    )
    .pill(22.0)
    .width(look.m.master_meter_w)
    .meter(levels, Taper::linear(-60.0, 6.0))
    .label("Master volume")
    .format(texts::master_volume)
    .on_edit(look.edit(Param::MasterVolume))
}

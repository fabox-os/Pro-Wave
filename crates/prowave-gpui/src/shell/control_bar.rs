//! The control bar: view buttons, transport, the LCD in the middle, then solo, count-in,
//! metronome, master level and the list and browser buttons.

use gpui::{div, Div, IntoElement, ParentElement, Styled};
use prowave_studio::file_browser::Tab;
use prowave_studio::keys::actions;
use prowave_studio::Bottom;
use prowave_ui_kit::{dp, icon, Button, ButtonLook, DpStyled, DragValue, Icon, Slider, Taper};

use super::choices::bar_tip;
use super::controls::{self, Param};
use super::layout::{LEFT_GROUPS_W, RIGHT_GROUPS_W};
use super::parts::{bar_button, capsule, spacer};
use super::{texts, Look, StripKey};

pub(super) fn control_bar(look: &Look) -> Div {
    let t = look.theme;
    let p = look.project();
    let solo =
        bar_button("solo", Icon::Solo, "Solo").on_click(look.on_shell(|shell, window, cx| {
            shell.unavailable("Solo mode", window, cx);
        }));
    let count = Button::new("count-in")
        .look(ButtonLook::Bar)
        .text("1234")
        .label("Count-in")
        .tooltip(bar_tip("countin"));
    let count = look.toggle(count, p.count_in, |s, on| s.project.count_in = on);
    let metronome =
        bar_button("metronome", Icon::Metronome, "Metronome").tooltip(bar_tip("metronome"));
    let metronome = look.toggle(metronome, p.metronome, |s, on| s.project.metronome = on);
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
                .child(capsule(look).child(solo))
                .child(capsule(look).child(count).child(metronome))
                .children(look.layout.master_meter.then(|| master_volume(look)))
                .child(spacer())
                .child(lists(look)),
        )
}

fn views(look: &Look) -> Div {
    let inspector =
        bar_button("view-inspector", Icon::Inspector, "Inspector").tooltip(bar_tip("view1"));
    let library = bar_button("view-library", Icon::Library, "Library").tooltip(bar_tip("view0"));
    let help = bar_button("view-help", Icon::QuickHelp, "Quick Help").tooltip(bar_tip("view2"));
    let toolbar = bar_button("view-toolbar", Icon::Toolbar, "Toolbar").tooltip(bar_tip("view3"));
    capsule(look)
        .child(look.entry(library, "Show Library"))
        .child(look.entry(inspector, "Show Inspector"))
        .child(look.entry(help, "Show Quick Help"))
        .child(look.entry(toolbar, "Show Toolbar"))
}

fn panes(look: &Look) -> Div {
    let s = look.view();
    let smart = bar_button("pane-smart", Icon::SmartControls, "Smart Controls")
        .tooltip(bar_tip("panes0"))
        .on_click(look.act(|s| {
            prowave_studio::editor_pane::toggle(
                &mut s.ui,
                prowave_studio::editor_pane::Pane::SmartControls,
            );
        }));
    let mixer = bar_button("pane-mixer", Icon::Mixer, "Mixer").tooltip(bar_tip("panes1"));
    let mixer = look
        .entry(mixer, "Show Mixer")
        .on(s.show_mixer && s.bottom == Bottom::Mixer);
    let editors = bar_button("pane-editors", Icon::Editors, "Editors").tooltip(bar_tip("panes2"));
    let editors = look
        .entry(editors, "Show Piano Roll")
        .on(s.bottom == Bottom::PianoRoll);
    capsule(look).child(smart).child(mixer).child(editors)
}

fn transport(look: &Look) -> Div {
    let t = look.theme;
    let p = look.project();
    let button = |id, name, label| bar_button(id, name, label).width(34.0);
    let stop = button("stop", Icon::Stop, "Stop")
        .on_click(look.act(|s| actions::stop(&mut s.project, &mut s.ui)));
    let play = look.toggle(
        button("play", Icon::Play, "Play")
            .lit(t.play_on)
            .lit_ink(t.text)
            .tooltip(bar_tip("play")),
        p.playing,
        |s, on| s.project.playing = on,
    );
    let record = look.toggle(
        button("record", Icon::Record, "Record")
            .ink(t.record)
            .lit(t.record)
            .lit_ink(t.text)
            .tooltip(bar_tip("rec")),
        p.recording,
        |s, on| s.project.recording = on,
    );
    let cycle = look.toggle(
        button("cycle", Icon::Cycle, "Cycle").tooltip(bar_tip("cycle")),
        p.cycle,
        |s, on| s.project.cycle = on,
    );
    capsule(look)
        .child(stop)
        .child(play)
        .child(record)
        .child(cycle)
}

fn lists(look: &Look) -> Div {
    let s = look.view();
    let lists = bar_button("lists", Icon::ListEditors, "List Editors").tooltip(bar_tip("right0"));
    let notes = bar_button("note-pad", Icon::NotePad, "Note Pad").tooltip(bar_tip("right1"));
    let browser = |id, name, label, tip, tab: Tab| {
        let button = bar_button(id, name, label).tooltip(bar_tip(tip));
        look.toggle(button, s.browser.open == Some(tab), move |s, _| {
            s.ui.browser.toggle(tab);
        })
    };
    capsule(look)
        .child(look.entry(lists, "Show List Editors"))
        .child(look.entry(notes, "Show Project Notes"))
        .child(browser(
            "loops",
            Icon::Loops,
            "Loop Browser",
            "right2",
            Tab::Loops,
        ))
        .child(browser(
            "browsers",
            Icon::Browsers,
            "Browsers",
            "right3",
            Tab::Files,
        ))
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
    let p = look.project();
    let line = || div().w(dp(1.0)).h(dp(26.0)).bg(look.theme.lcd_dim);
    let (bar, beat, division, tick) = p.bbdt(p.position_beats);
    let position = div()
        .flex()
        .gap(dp(4.0))
        .child(readout(look, format!("{bar:03}"), "BAR", 34.0))
        .child(readout(look, beat.to_string(), "BEAT", 22.0))
        .child(readout(look, division.to_string(), "DIV", 18.0))
        .child(readout(look, format!("{tick:03}"), "TICK", 34.0));
    // The egui LCD's tempo moves half a BPM per point.
    let tempo = DragValue::new("lcd-tempo", p.tempo_at(p.position_beats), 5.0, 990.0, 0.5)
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
    let unit = p
        .signature_of_bar(p.beats_to_bar(p.position_beats) as u32)
        .1;
    // Ten points of drag a beat, as in the egui LCD.
    let beats = DragValue::new("lcd-beats", f32::from(controls::beats(p)), 1.0, 32.0, 0.1)
        .step(1.0)
        .width(30.0)
        .label("Beats per bar")
        .format(move |beats| format!("{beats:.0}/{unit}"));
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
        .children((w >= 320.0).then(|| readout(look, p.key, "KEY", 46.0)))
        .child(icon(Icon::ChevronDown, 10.0, look.theme.lcd_label))
}

/// The master volume with the output's meter inside, as in the egui app.
fn master_volume(look: &Look) -> Slider {
    let levels = look.meters.strip(StripKey::StereoOut).levels();
    Slider::new(
        "master-volume",
        look.project().master_vol,
        Taper::linear(0.0, 1.0),
    )
    .pill(22.0)
    .width(look.m.master_meter_w)
    .meter(levels, Taper::linear(-60.0, 6.0))
    .label("Master volume")
    .format(texts::master_volume)
    .on_edit(look.edit(Param::MasterVolume))
}

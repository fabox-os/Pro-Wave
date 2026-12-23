//! Every control in every state on one page. Hover, pressed, focus and drag are asked for with
//! [`Preview`]; the tests and the real window have the live ones.

use gpui::{div, Context, Div, IntoElement, ParentElement, Render, Styled, Window};
use prowave_ui_kit::{
    dp, Button, ButtonLook, DragValue, Fader, Icon, Knob, Meter, MeterBallistics, PeakReadout,
    Preview, Slider, Slot, SlotState, SlotTone, Taper, Theme, FONT_FAMILY,
};

use prowave_document::fader::{db_to_frac, frac_to_db, SCALE};

pub(super) struct Controls;

const STATES: [(&str, Preview); 4] = [
    ("rest", Preview::Live),
    ("hover", Preview::Hover),
    ("pressed", Preview::Pressed),
    ("focus", Preview::Focused),
];

fn db() -> Taper {
    Taper::mapped(db_to_frac, frac_to_db)
}

fn caption(theme: &Theme, text: &'static str) -> Div {
    div()
        .text_size(dp(9.0))
        .line_height(dp(11.0))
        .text_color(theme.label)
        .child(text)
}

/// A control over its caption.
fn item(theme: &Theme, text: &'static str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .items_center()
        .gap(dp(4.0))
        .child(control)
        .child(caption(theme, text))
}

/// A titled row of items.
fn row(theme: &Theme, title: &'static str) -> Div {
    div().flex().items_end().gap(dp(14.0)).child(
        div()
            .w(dp(70.0))
            .flex_shrink_0()
            .text_color(theme.text_dim)
            .child(title),
    )
}

fn bar_buttons(t: &Theme) -> Div {
    let icon = |id, preview| {
        Button::new(id)
            .look(ButtonLook::Bar)
            .icon(Icon::Metronome, 16.0)
            .preview(preview)
    };
    let group = div()
        .flex()
        .items_end()
        .gap(dp(14.0))
        .px(dp(8.0))
        .py(dp(3.0))
        .bg(t.control_group);
    let items = STATES.iter().fold(group, |row, &(name, preview)| {
        row.child(item(t, name, icon(name, preview)))
    });
    let items = items
        .child(item(t, "on", icon("bar-on", Preview::Live).on(true)))
        .child(item(
            t,
            "play",
            Button::new("bar-play")
                .look(ButtonLook::Bar)
                .icon(Icon::Play, 16.0)
                .lit(t.play_on)
                .lit_ink(t.text)
                .on(true),
        ))
        .child(item(
            t,
            "disabled",
            icon("bar-off", Preview::Live).disabled(true),
        ));
    row(t, "Bar").child(items)
}

fn face_buttons(t: &Theme) -> Div {
    let face = |id, preview| Button::new(id).icon(Icon::Flex, 13.0).preview(preview);
    STATES
        .iter()
        .fold(row(t, "Toolbar"), |row, &(name, preview)| {
            row.child(item(t, name, face(name, preview)))
        })
        .child(item(t, "on", face("face-on", Preview::Live).on(true)))
        .child(item(
            t,
            "disabled",
            face("face-off", Preview::Live).disabled(true),
        ))
        .child(item(
            t,
            "chip",
            Button::new("chip")
                .look(ButtonLook::Plain)
                .text("Audio")
                .on(true),
        ))
        .child(item(
            t,
            "choice",
            Button::new("choice").look(ButtonLook::Plain).text("All"),
        ))
}

fn letters(t: &Theme) -> Div {
    let letter = |id: &'static str, text: &'static str| {
        Button::new(id)
            .look(ButtonLook::Letter)
            .text(text)
            .width(27.0)
    };
    row(t, "M S R I")
        .child(item(t, "off", letter("m", "M").on(false)))
        .child(item(t, "mute", letter("m-on", "M").lit(t.mute_on).on(true)))
        .child(item(
            t,
            "solo",
            letter("s-on", "S")
                .lit(t.solo_on)
                .lit_ink(t.solo_ink)
                .on(true),
        ))
        .child(item(
            t,
            "record",
            letter("r-on", "R").lit(t.arm_on).on(true),
        ))
        .child(item(
            t,
            "input",
            letter("i-on", "I").lit(t.monitor_on).on(true),
        ))
        .child(item(
            t,
            "hover",
            letter("m-hover", "M").preview(Preview::Hover),
        ))
        .child(item(
            t,
            "pressed",
            letter("m-down", "M").preview(Preview::Pressed),
        ))
        .child(item(
            t,
            "focus",
            letter("m-focus", "M").preview(Preview::Focused),
        ))
        .child(item(t, "disabled", letter("m-off", "M").disabled(true)))
}

fn knobs(t: &Theme) -> Div {
    let pan = |id, value| Knob::pan(id, value).format(|v| format!("Pan: {:.0}", v * 64.0));
    let send = |id, value| Knob::send(id, value);
    row(t, "Knob")
        .pt(dp(16.0))
        .child(item(t, "left", pan("pan-l", -1.0)))
        .child(item(t, "centre", pan("pan-c", 0.0)))
        .child(item(t, "right", pan("pan-r", 0.6)))
        .child(item(t, "hover", pan("pan-h", 0.0).preview(Preview::Hover)))
        .child(item(
            t,
            "focus",
            pan("pan-f", 0.0).preview(Preview::Focused),
        ))
        .child(item(
            t,
            "drag",
            pan("pan-d", -0.25).preview(Preview::Dragging),
        ))
        .child(item(t, "disabled", pan("pan-x", 0.3).disabled(true)))
        .child(item(t, "send 0", send("send-0", 0.0)))
        .child(item(t, "half", send("send-5", 0.5)))
        .child(item(t, "full", send("send-1", 1.0)))
}

fn drag_values(t: &Theme) -> Div {
    let value = |id, preview| {
        DragValue::new(id, -12.0, -60.0, 6.0, 0.25)
            .format(|v| format!("{v:.1}"))
            .preview(preview)
    };
    row(t, "Value")
        .child(item(t, "rest", value("value", Preview::Live)))
        .child(item(t, "hover", value("value-h", Preview::Hover)))
        .child(item(t, "drag", value("value-d", Preview::Dragging)))
        .child(item(t, "focus", value("value-f", Preview::Focused)))
        .child(item(
            t,
            "disabled",
            value("value-x", Preview::Live).disabled(true),
        ))
        .child(item(t, "bare", value("value-b", Preview::Live).bare()))
}

fn sliders(t: &Theme) -> Div {
    let thin = |id, at| {
        Slider::new(id, at, Taper::linear(0.0, 1.0))
            .width(60.0)
            .format(|v| format!("{:.0} %", v * 100.0))
    };
    let pill = |id, levels| {
        Slider::new(id, 0.8, Taper::linear(0.0, 1.0))
            .pill(22.0)
            .width(124.0)
            .meter(levels, Taper::linear(-60.0, 6.0))
    };
    row(t, "Slider")
        .pt(dp(14.0))
        .child(item(t, "rest", thin("thin", 0.3)))
        .child(item(
            t,
            "hover",
            thin("thin-h", 0.3).preview(Preview::Hover),
        ))
        .child(item(
            t,
            "focus",
            thin("thin-f", 0.3).preview(Preview::Focused),
        ))
        .child(item(
            t,
            "drag",
            thin("thin-d", 0.7).preview(Preview::Dragging),
        ))
        .child(item(t, "disabled", thin("thin-x", 0.3).disabled(true)))
        .child(item(t, "silent", pill("pill-0", [-120.0, -120.0])))
        .child(item(t, "playing", pill("pill-1", [-10.0, -14.0])))
        .child(item(t, "over", pill("pill-2", [3.0, 1.0])))
}

fn slot(t: &Theme, name: &'static str, slot: Slot) -> Div {
    item(t, name, div().w(dp(69.0)).child(slot))
}

fn slots(t: &Theme) -> [Div; 2] {
    let insert = |id| Slot::new(id, "Audio FX").text("Channel EQ").zones();
    let top = row(t, "Slot")
        .child(slot(t, "empty", Slot::new("empty", "Audio FX")))
        .child(slot(
            t,
            "empty hover",
            Slot::new("empty-h", "Audio FX").preview(Preview::Hover),
        ))
        .child(slot(t, "effect", insert("fx")))
        .child(slot(t, "hover", insert("fx-h").preview(Preview::Hover)))
        .child(slot(t, "focus", insert("fx-f").preview(Preview::Focused)))
        .child(slot(
            t,
            "bypassed",
            insert("fx-b").state(SlotState::Bypassed),
        ))
        .child(slot(t, "missing", insert("fx-m").state(SlotState::Missing)));
    let bottom = row(t, "")
        .child(slot(t, "send", Slot::new("send", "Sends").text("Bus 1")))
        .child(slot(
            t,
            "instrument",
            Slot::new("inst", "Instrument")
                .text("Sampler")
                .tone(SlotTone::Instrument),
        ))
        .child(slot(
            t,
            "input",
            Slot::new("input", "Input")
                .text("Input 1")
                .tone(SlotTone::Input)
                .mark(Icon::Mono),
        ))
        .child(slot(
            t,
            "long name",
            Slot::new("long", "Audio FX").text("Vintage Electric Piano"),
        ))
        .child(slot(
            t,
            "disabled",
            Slot::new("off", "Output")
                .text("St Out")
                .tone(SlotTone::Output)
                .disabled(true),
        ));
    [top, bottom]
}

fn ballistics(level: [f32; 2], held: [f32; 2]) -> MeterBallistics {
    let mut meter = MeterBallistics::default();
    meter.update(held, 0.0);
    meter.update(level, 0.0);
    meter
}

/// Faders and meters stand side by side.
fn faders(t: &Theme) -> Div {
    let column = |control: Div| control.w(dp(36.0)).h(dp(180.0));
    let fader = |id, value: f32, preview| {
        column(div()).child(
            Fader::new(id, value, db())
                .default_value(0.0)
                .marks(&SCALE)
                .format(|v| format!("Volume: {v:.1} dB"))
                .preview(preview),
        )
    };
    let meter = |level, held, inactive| {
        column(div()).flex().justify_center().child(
            Meter::new(&ballistics(level, held), db())
                .inset(15.0)
                .inactive(inactive)
                .marks(&SCALE),
        )
    };
    let silent = [-120.0, -120.0];
    row(t, "Fader")
        .pt(dp(16.0))
        .child(item(t, "0 dB", fader("fader", 0.0, Preview::Live)))
        .child(item(t, "hover", fader("fader-h", -10.0, Preview::Hover)))
        .child(item(t, "focus", fader("fader-f", 6.0, Preview::Focused)))
        .child(item(t, "drag", fader("fader-d", -3.0, Preview::Dragging)))
        .child(item(t, "bottom", fader("fader-b", -60.0, Preview::Live)))
        .child(item(t, "silent", meter(silent, silent, false)))
        .child(item(t, "-20", meter([-20.0, -24.0], [-14.0, -16.0], false)))
        .child(item(t, "-3", meter([-3.0, -5.0], [-1.0, -2.0], false)))
        .child(item(t, "over", meter([3.0, 2.0], [5.0, 4.0], false)))
        .child(item(t, "muted", meter([-12.0, -12.0], [-9.0, -9.0], true)))
        .child(item(
            t,
            "peaks",
            div()
                .flex()
                .flex_col()
                .gap(dp(4.0))
                .w(dp(32.0))
                .child(div().flex().child(PeakReadout::new("peak-0", -120.0)))
                .child(div().flex().child(PeakReadout::new("peak-1", -6.3)))
                .child(div().flex().child(PeakReadout::new("peak-2", 1.5))),
        ))
}

impl Render for Controls {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = *cx.global::<Theme>();
        let [slots, more_slots] = slots(&t);
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(dp(12.0))
            .p(dp(14.0))
            .bg(t.mixer_bg)
            .font_family(FONT_FAMILY)
            .text_size(dp(11.5))
            .text_color(t.text)
            .child(bar_buttons(&t))
            .child(face_buttons(&t))
            .child(letters(&t))
            .child(knobs(&t))
            .child(drag_values(&t))
            .child(sliders(&t))
            .child(slots)
            .child(more_slots)
            .child(faders(&t))
    }
}

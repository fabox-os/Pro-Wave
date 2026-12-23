//! A channel strip, the same in the Mixer and the inspector.

use gpui::{div, Div, ParentElement, Rgba, SharedString, Styled};
use prowave_document::fader::{db_to_frac, frac_to_db};
use prowave_ui_kit::{
    dp, Button, ButtonLook, DpStyled, Fader, Icon, Knob, Meter, PeakReadout, Slot, SlotEvent,
    SlotState, SlotTone, Taper,
};

use super::demo::{fader_marks, Demo, Insert, Param, AUDIO, EFFECTS, MASTER, STEREO_OUT};
use super::{texts, Look};

/// Which rows there is room for, shared by the strips and the Mixer's labels.
#[derive(Clone, Copy)]
pub(super) struct Rows {
    pub inserts: usize,
    pub sends: bool,
}

impl Rows {
    /// The rows that leave the fader a usable height in a strip `height` points tall.
    pub(super) fn fitting(height: f32) -> Self {
        Self {
            inserts: if height >= 420.0 { 5 } else { 2 },
            sends: height >= 320.0,
        }
    }
}

/// The height of each row, so that the labels line up with the strips.
pub(super) const INPUT_H: f32 = 18.0;
pub(super) const SENDS_H: f32 = 18.0;
pub(super) const OUTPUT_H: f32 = 18.0;
pub(super) const GROUP_H: f32 = 18.0;
pub(super) const PAN_H: f32 = 36.0;
pub(super) const DB_H: f32 = 18.0;
pub(super) const ARM_H: f32 = 16.0;
pub(super) const MUTE_H: f32 = 20.0;

/// The law of the fader and of the meter beside it.
pub(super) fn db_taper() -> Taper {
    Taper::mapped(db_to_frac, frac_to_db)
}

fn row(height: f32) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .h(dp(height))
        .px(dp(4.0))
}

/// A slot with nothing to ask of it.
fn blank(look: &Look, color: Rgba) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .w_full()
        .h(dp(look.m.slot_h))
        .rounded(dp(look.m.radius - 1.0))
        .bg(color)
        .text_size(dp(10.5))
}

/// The ids of one strip's controls: the same strip is in the Mixer and in the inspector.
#[derive(Clone, Copy)]
struct Ids {
    place: &'static str,
    channel: usize,
}

impl Ids {
    fn id(self, what: &str) -> SharedString {
        let strip = ["audio", "out", "master"][self.channel];
        format!("{}-{strip}-{what}", self.place).into()
    }
}

/// The menus come with lot G3: until then a click on an insert slot goes to the next effect, and
/// a right click empties it.
fn insert_event(demo: &mut Demo, channel: usize, k: usize, event: SlotEvent) {
    let inserts = &mut demo.channels[channel].inserts;
    match (event, inserts.get_mut(k)) {
        (SlotEvent::ToggleBypass, Some(fx)) => fx.bypass = !fx.bypass,
        (SlotEvent::Menu(_), Some(fx)) => {
            let at = EFFECTS
                .iter()
                .position(|&name| name == fx.name)
                .unwrap_or(0);
            fx.name = EFFECTS[(at + 1) % EFFECTS.len()];
        }
        (SlotEvent::Menu(_), None) => inserts.push(Insert {
            name: EFFECTS[k % EFFECTS.len()],
            bypass: false,
        }),
        (SlotEvent::ContextMenu(_), Some(_)) => {
            inserts.remove(k);
        }
        _ => {}
    }
}

fn inserts(look: &Look, ids: Ids, rows: Rows) -> Div {
    let channel = ids.channel;
    let strip = &look.demo.channels[channel];
    let silent = look.demo.silent(channel);
    (0..rows.inserts).fold(
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .px(dp(4.0))
            .gap(dp(look.m.slot_pitch - look.m.slot_h)),
        |column, k| {
            if k > strip.inserts.len() {
                return column.child(blank(look, look.theme.slot_empty));
            }
            let report = look.update(move |demo, event| insert_event(demo, channel, k, event));
            let mut slot = Slot::new(ids.id(&format!("fx{k}")), "Audio FX")
                .on_event(move |&event, window, cx| report(event, window, cx));
            if let Some(fx) = strip.inserts.get(k) {
                let state = if fx.bypass || silent {
                    SlotState::Bypassed
                } else {
                    SlotState::Active
                };
                slot = slot.text(fx.name).zones().state(state);
            }
            column.child(slot)
        },
    )
}

/// The send to bus 1, or the empty slot that makes it.
fn sends(look: &Look, ids: Ids) -> Div {
    let channel = ids.channel;
    let row = row(SENDS_H).gap(dp(2.0));
    if channel == MASTER {
        return row;
    }
    let level = look.demo.channels[channel].send;
    let report = look.update(move |demo, event| match event {
        SlotEvent::Menu(_) => {
            demo.channels[channel].send.get_or_insert(0.5);
        }
        SlotEvent::ContextMenu(_) => demo.channels[channel].send = None,
        _ => {}
    });
    let mut slot = Slot::new(ids.id("send"), "Sends")
        .on_event(move |&event, window, cx| report(event, window, cx));
    if level.is_some() {
        slot = slot.text("Bus 1");
    }
    row.child(div().flex_1().min_w_0().child(slot))
        .children(level.map(|level| {
            Knob::send(ids.id("send-level"), level)
                .format(texts::send)
                .on_edit(look.edit(Param::Send(channel)))
        }))
}

fn input(look: &Look, ids: Ids) -> Div {
    let channel = ids.channel;
    let report = look.update(move |demo, event| {
        if let SlotEvent::Menu(_) = event {
            let input = &mut demo.channels[channel].input;
            *input = *input % 4 + 1;
        }
    });
    row(INPUT_H).children((channel == AUDIO).then(|| {
        Slot::new(ids.id("input"), "Input")
            .text(format!("Input {}", look.demo.channels[channel].input))
            .tone(SlotTone::Input)
            .mark(Icon::Mono)
            .on_event(move |&event, window, cx| report(event, window, cx))
    }))
}

/// The fader and the meter beside it, lined up on the fader's travel.
fn fader(look: &Look, ids: Ids) -> Div {
    let channel = ids.channel;
    let strip = &look.demo.channels[channel];
    let meter = Meter::new(&strip.meter, db_taper())
        .inset(look.m.fader_cap_h / 2.0)
        .inactive(look.demo.silent(channel))
        .marks(fader_marks());
    let fader = Fader::new(ids.id("fader"), strip.volume_db, db_taper())
        .default_value(0.0)
        .marks(fader_marks())
        .label("Volume")
        .format(texts::volume)
        .on_edit(look.edit(Param::Volume(channel)));
    div()
        .flex()
        .justify_center()
        .gap(dp(4.0))
        .size_full()
        .child(div().w(dp(34.0)).h_full().child(fader))
        .child(meter)
}

/// A letter toggle of the strip: the state it shows, and the one it sets.
fn letter(
    look: &Look,
    ids: Ids,
    text: &'static str,
    width: f32,
    on: bool,
    set: fn(&mut Demo, usize, bool),
) -> Button {
    let t = look.theme;
    let channel = ids.channel;
    let button = Button::new(ids.id(text))
        .look(ButtonLook::Letter)
        .text(text)
        .width(width);
    let button = match text {
        "M" => button.lit(t.mute_on).label("Mute"),
        "S" => button.lit(t.solo_on).lit_ink(t.solo_ink).label("Solo"),
        "R" => button.lit(t.arm_on).label("Record Enable"),
        "I" => button.lit(t.monitor_on).label("Input Monitoring"),
        _ => button.label("Dim"),
    };
    look.toggle(button, on, move |demo, on| set(demo, channel, on))
}

/// M and S, or M and D on the Master.
fn mutes(look: &Look, ids: Ids) -> Div {
    let strip = &look.demo.channels[ids.channel];
    let second = if ids.channel == MASTER {
        let button = Button::new(ids.id("D"))
            .look(ButtonLook::Letter)
            .text("D")
            .width(27.0)
            .label("Dim");
        look.switch(button, "dim")
    } else {
        letter(look, ids, "S", 27.0, strip.solo, |demo, c, on| {
            demo.channels[c].solo = on;
        })
    };
    row(MUTE_H)
        .gap(dp(5.0))
        .child(letter(look, ids, "M", 27.0, strip.mute, |demo, c, on| {
            demo.channels[c].mute = on;
        }))
        .child(second)
}

/// R and I of an audio strip.
fn arm(look: &Look, ids: Ids) -> Div {
    let strip = &look.demo.channels[ids.channel];
    row(ARM_H)
        .justify_end()
        .children((ids.channel == AUDIO).then(|| {
            div()
                .flex()
                .gap(dp(1.0))
                .child(letter(look, ids, "R", 16.0, strip.arm, |demo, c, on| {
                    demo.channels[c].arm = on;
                }))
                .child(letter(
                    look,
                    ids,
                    "I",
                    16.0,
                    strip.monitor,
                    |demo, c, on| {
                        demo.channels[c].monitor = on;
                    },
                ))
        }))
}

/// The dB box and the peak held by the meter.
fn readouts(look: &Look, ids: Ids) -> Div {
    let channel = ids.channel;
    let strip = &look.demo.channels[channel];
    let level = blank(look, look.theme.field).child(texts::db_number(strip.volume_db));
    let peak = PeakReadout::new(ids.id("peak"), strip.meter.peak())
        .on_reset(look.act(move |demo| demo.channels[channel].meter.reset_peak()));
    row(DB_H)
        .gap(dp(3.0))
        .child(div().flex().flex_1().child(level))
        .child(div().flex().flex_1().child(peak))
}

pub(super) fn strip(look: &Look, place: &'static str, channel: usize, rows: Rows) -> Div {
    let t = look.theme;
    let ids = Ids { place, channel };
    let strip = &look.demo.channels[channel];
    let (name, color) = match channel {
        AUDIO => ("Audio 1", t.strip_audio),
        STEREO_OUT => ("Stereo Out", t.strip_output),
        _ => ("Master", t.strip_master),
    };
    let not_master = channel != MASTER;
    let output = row(OUTPUT_H).children(not_master.then(|| {
        Slot::new(ids.id("output"), "Output")
            .text("St Out")
            .tone(SlotTone::Output)
    }));
    let pan = row(PAN_H).children(not_master.then(|| {
        Knob::pan(ids.id("pan"), strip.pan)
            .format(texts::pan)
            .on_edit(look.edit(Param::Pan(channel)))
    }));
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(look.m.strip_w))
        .h_full()
        .overflow_hidden()
        .border_r_dp(1.0)
        .border_color(t.strip_line)
        .child(input(look, ids))
        .child(inserts(look, ids, rows))
        .children(rows.sends.then(|| sends(look, ids)))
        .child(output)
        .child(row(GROUP_H).child(blank(look, t.field).text_color(t.group_text)))
        .child(pan)
        .child(readouts(look, ids))
        .child(div().flex_1().min_h_0().child(fader(look, ids)))
        .child(arm(look, ids))
        .child(mutes(look, ids))
        .child(
            row(look.m.name_block_h)
                .mt(dp(3.0))
                .bg(color)
                .text_size(dp(10.5))
                .child(name),
        )
}

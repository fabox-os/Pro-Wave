//! A channel strip, the same in the Mixer and the inspector.

use gpui::{div, Div, InteractiveElement, MouseButton, ParentElement, Rgba, SharedString, Styled};
use prowave_document::fader::{db_to_frac, frac_to_db};
use prowave_document::model::{Track, TrackKind, MAX_SENDS};
use prowave_studio::mixer::components::Part;
use prowave_studio::mixer::{edit, slot_menus};
use prowave_studio::{instrument_slot, send_menu};
use prowave_ui_kit::{
    dp, Button, ButtonLook, DpStyled, Fader, Icon, Knob, Meter, PeakReadout, Slot, SlotState,
    SlotTone, Taper,
};

use super::controls::Param;
use super::{choices, rename, texts, Look, SlotKind, StripKey, MASTER_STRIP};

/// Which rows there is room for, shared by the strips and the Mixer's labels.
#[derive(Clone, Copy)]
pub(super) struct Rows {
    pub inserts: usize,
    pub sends: usize,
}

/// How much wider a wide channel strip is.
const WIDE: f32 = 1.4;
/// The height from which a strip has its five Audio FX slots.
const FULL_H: f32 = 420.0;

impl Rows {
    /// The rows that leave the fader a usable height in a strip `height` points tall, with up
    /// to `inserts` and `sends` of them when there is room.
    pub(super) fn fitting(height: f32, pitch: f32, inserts: usize, sends: usize) -> Self {
        let mut rows = Self {
            inserts: if height >= FULL_H { 5 } else { 2 },
            sends: usize::from(height >= 320.0),
        };
        let mut room = (height - FULL_H).max(0.0);
        while rows.sends > 0 && rows.sends < sends && room >= SENDS_H {
            rows.sends += 1;
            room -= SENDS_H;
        }
        while rows.inserts < inserts && room >= pitch {
            rows.inserts += 1;
            room -= pitch;
        }
        rows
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

/// The marks of the fader and its meter.
fn fader_marks() -> &'static [f32] {
    &[6.0, 3.0, 0.0, -3.0, -6.0, -10.0, -15.0, -20.0, -30.0, -40.0]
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
    key: StripKey,
}

impl Ids {
    fn id(self, what: &str) -> SharedString {
        let strip = match self.key {
            StripKey::StereoOut => "out".into(),
            StripKey::Master => "master".into(),
            StripKey::Track(track) => format!("t{track}"),
        };
        format!("{}-{strip}-{what}", self.place).into()
    }
}

/// The track of the strip, if it is a track's.
fn track<'a>(look: &Look<'a>, key: StripKey) -> Option<(usize, &'a Track)> {
    match key {
        StripKey::Track(i) => look.project().tracks.get(i).map(|t| (i, t)),
        _ => None,
    }
}

fn inactive(look: &Look, key: StripKey) -> bool {
    track(look, key).is_some_and(|(i, _)| edit::silent(look.project(), i))
}

fn inserts(look: &Look, ids: Ids, rows: Rows) -> Div {
    let key = ids.key;
    let column = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .px(dp(4.0))
        .gap(dp(look.m.slot_pitch - look.m.slot_h));
    let channel = match key {
        StripKey::Track(i) => i,
        StripKey::StereoOut => MASTER_STRIP,
        StripKey::Master => return column.h(dp(rows.inserts as f32 * look.m.slot_pitch)),
    };
    let chain = edit::strip_inserts(look.project(), channel);
    let silent = inactive(look, key);
    // With more effects than rows, the last row counts the ones out of sight.
    let shown = if chain.len() > rows.inserts {
        rows.inserts - 1
    } else {
        rows.inserts
    };
    let column = (0..shown).fold(column, |column, k| {
        if k > chain.len() || (k == chain.len() && k >= prowave_engine::MAX_INSERTS) {
            return column.child(blank(look, look.theme.slot_empty));
        }
        let mut slot = Slot::new(ids.id(&format!("fx{k}")), "Audio FX")
            .on_event(look.slot(key, SlotKind::Effect(k)));
        if let Some(fx) = chain.get(k) {
            let state = if fx.bypass || silent {
                SlotState::Bypassed
            } else {
                SlotState::Active
            };
            slot = slot.text(fx.name()).zones().state(state);
        }
        column.child(slot)
    });
    column.children((chain.len() > shown).then(|| {
        blank(look, look.theme.slot_empty)
            .text_color(look.theme.text_dim)
            .child(format!("+{}", chain.len() - shown))
    }))
}

/// The sends of the strip, and the empty slot that makes one.
fn sends(look: &Look, ids: Ids, rows: Rows) -> Div {
    let column = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .h(dp(rows.sends as f32 * SENDS_H));
    // An Aux takes its signal from a bus: it has no sends of its own.
    let Some((i, t)) =
        track(look, ids.key).filter(|(_, t)| !matches!(t.kind, TrackKind::Aux | TrackKind::Vca))
    else {
        return column;
    };
    let shown = if t.sends.len() > rows.sends {
        rows.sends - 1
    } else {
        rows.sends
    };
    let column = (0..shown).fold(column, |column, k| {
        if k > t.sends.len() || (k == t.sends.len() && k >= MAX_SENDS) {
            return column.child(row(SENDS_H));
        }
        let name = if k == 0 {
            ids.id("send")
        } else {
            ids.id(&format!("send{k}"))
        };
        let send = t.sends.get(k);
        let mut slot = Slot::new(name, "Sends").on_event(look.slot(ids.key, SlotKind::Send(k)));
        if let Some(bus) = send.and_then(|s| s.bus) {
            slot = slot.text(format!("Bus {bus}"));
        }
        let knob = send.map(|send| {
            let id = ids.id(&format!("send{k}-level"));
            Knob::send(id, send.level)
                .format(texts::send)
                .on_edit(look.edit(Param::Send(i, k)))
        });
        column.child(
            row(SENDS_H)
                .gap(dp(2.0))
                .child(div().flex_1().min_w_0().child(slot))
                .children(knob),
        )
    });
    column.children((t.sends.len() > shown).then(|| {
        row(SENDS_H)
            .text_color(look.theme.text_dim)
            .child(format!("+{}", t.sends.len() - shown))
    }))
}

/// The slot above the effects: what the strip takes its signal from.
fn input(look: &Look, ids: Ids) -> Div {
    let area = row(INPUT_H);
    let Some((i, t)) = track(look, ids.key) else {
        return area;
    };
    let slot = |placeholder: &'static str| {
        Slot::new(ids.id("input"), placeholder)
            .tone(SlotTone::Input)
            .on_event(look.slot(ids.key, SlotKind::Input))
    };
    let filled = match t.kind {
        TrackKind::Audio => {
            let slot = slot("Input");
            let label = prowave_studio::audio_rec::input_label(t.input);
            // No Input is an empty slot.
            if label.is_empty() {
                slot
            } else {
                let stereo = matches!(t.input, prowave_engine::InputSource::Stereo(_));
                let slot = slot.text(label);
                if stereo {
                    slot
                } else {
                    slot.mark(Icon::Mono)
                }
            }
        }
        TrackKind::Instrument | TrackKind::Drummer => match instrument_slot::label(t) {
            Some(name) => slot("Instrument").text(name),
            None => slot("Instrument"),
        },
        TrackKind::Aux => match look.project().aux_bus_of(i) {
            0 => slot("Input"),
            bus => slot("Input").text(format!("Bus {bus}")),
        },
        TrackKind::ExternalMidi => {
            let port = t.midi_port.clone();
            let port = port.unwrap_or_else(|| choices::say("No Port").to_string());
            slot("MIDI Port").text(format!("{port} · {}", t.midi_channel))
        }
        _ => return area,
    };
    area.child(filled)
}

fn output(look: &Look, ids: Ids) -> Div {
    let area = row(OUTPUT_H);
    match ids.key {
        StripKey::Track(_) => {}
        StripKey::StereoOut | StripKey::Master => return area,
    }
    let Some((_, t)) = track(look, ids.key) else {
        return area;
    };
    let text = match t.output {
        0 => "St Out".to_string(),
        bus => format!("Bus {bus}"),
    };
    area.child(
        Slot::new(ids.id("output"), "Output")
            .text(text)
            .tone(SlotTone::Output)
            // An Aux strip always goes to Stereo Out.
            .disabled(t.kind == TrackKind::Aux)
            .on_event(look.slot(ids.key, SlotKind::Output)),
    )
}

/// The mix group, or the VCA.
fn group(look: &Look, ids: Ids) -> Div {
    let area = row(GROUP_H);
    let Some((i, _)) = track(look, ids.key) else {
        return area.child(blank(look, look.theme.field));
    };
    let name = slot_menus::group_name(look.project(), i);
    let mut slot =
        Slot::new(ids.id("group"), "Group").on_event(look.slot(ids.key, SlotKind::Group));
    if !name.is_empty() {
        slot = slot.text(name);
    }
    area.child(slot)
}

fn pan(look: &Look, ids: Ids) -> Div {
    let area = row(PAN_H);
    let p = look.project();
    match track(look, ids.key) {
        // Sends on Faders: a send with a pan of its own is what the knob moves.
        Some((i, t)) if t.kind != TrackKind::Vca => {
            let on_faders = look.view().mixer.sends_on_faders;
            let mut copy = t.clone();
            let send_pan = send_menu::own_pan(&mut copy, on_faders).map(|pan| *pan);
            let knob = match send_pan {
                Some(value) => Knob::pan(ids.id("send-pan"), value)
                    .format(texts::pan)
                    .on_edit(look.edit(Param::SendPan(i))),
                None => Knob::pan(ids.id("pan"), edit::shown_pan(p, i))
                    .disabled(!edit::pan_free(p, i))
                    .format(texts::pan)
                    .on_edit(look.edit(Param::Pan(i))),
            };
            area.child(knob)
        }
        Some(_) => area,
        None if ids.key == StripKey::StereoOut => {
            area.child(Knob::pan(ids.id("pan"), 0.0).disabled(true))
        }
        None => area,
    }
}

/// The fader and the meter beside it, lined up on the fader's travel.
fn fader(look: &Look, ids: Ids) -> Div {
    let key = ids.key;
    let (p, mixer) = (look.project(), &look.view().mixer);
    let meter = Meter::new(look.meters.strip(key), db_taper())
        .inset(look.m.fader_cap_h / 2.0)
        .inactive(inactive(look, key))
        .marks(fader_marks());
    let sends = edit::fader_bus(p, mixer, key).is_some();
    let fader = Fader::new(ids.id("fader"), edit::fader_db(p, mixer, key), db_taper())
        .default_value(0.0)
        .disabled(!edit::fader_free(p, mixer, key))
        .marks(fader_marks())
        .label("Volume")
        .format(if sends { texts::send_db } else { texts::volume })
        .on_edit(look.edit(Param::Volume(key)));
    div()
        .flex()
        .justify_center()
        .gap(dp(4.0))
        .size_full()
        .child(div().w(dp(34.0)).h_full().child(fader))
        .child(meter)
}

/// A letter toggle of the strip.
fn letter(look: &Look, ids: Ids, text: &'static str, width: f32) -> Button {
    let t = look.theme;
    let button = Button::new(ids.id(text))
        .look(ButtonLook::Letter)
        .text(text)
        .width(width);
    let mut button = match text {
        "M" => button.lit(t.mute_on).label("Mute"),
        "S" => button.lit(t.solo_on).lit_ink(t.solo_ink).label("Solo"),
        "R" => button.lit(t.arm_on).label("Record Enable"),
        _ => button.lit(t.monitor_on).label("Input Monitoring"),
    };
    if let Some(tip) = choices::button_tip(text) {
        button = button.tooltip(tip);
    }
    let Some((i, track)) = track(look, ids.key) else {
        // The outputs have no Mute or Solo of their own yet.
        return button.disabled(true);
    };
    let on = match text {
        "M" => track.mute,
        "S" => track.solo,
        "R" => track.rec,
        _ => track.monitor,
    };
    look.toggle(button, on, move |session, on| {
        let Some(t) = session.project.tracks.get_mut(i) else {
            return;
        };
        *match text {
            "M" => &mut t.mute,
            "S" => &mut t.solo,
            "R" => &mut t.rec,
            _ => &mut t.monitor,
        } = on;
    })
}

/// M and S, or M and D on the Master.
fn mutes(look: &Look, ids: Ids) -> Div {
    let second = if ids.key == StripKey::Master {
        Button::new(ids.id("D"))
            .look(ButtonLook::Letter)
            .text("D")
            .width(27.0)
            .label("Dim")
            .disabled(true)
    } else {
        letter(look, ids, "S", 27.0)
    };
    row(MUTE_H)
        .gap(dp(5.0))
        .child(letter(look, ids, "M", 27.0))
        .child(second)
}

/// R and I of a strip that records.
fn arm(look: &Look, ids: Ids) -> Div {
    let kind = track(look, ids.key).map(|(_, t)| t.kind);
    row(ARM_H)
        .justify_end()
        .children(kind.filter(|kind| kind.has_regions()).map(|kind| {
            div()
                .flex()
                .gap(dp(1.0))
                .child(letter(look, ids, "R", 16.0))
                .children((kind == TrackKind::Audio).then(|| letter(look, ids, "I", 16.0)))
        }))
}

/// The dB box and the peak held by the meter.
fn readouts(look: &Look, ids: Ids) -> Div {
    let key = ids.key;
    let volume = edit::fader_db(look.project(), &look.view().mixer, key);
    let level = blank(look, look.theme.field).child(texts::db_number(volume));
    let peak = PeakReadout::new(ids.id("peak"), look.meters.strip(key).peak()).on_reset(
        look.on_shell(move |shell, _, cx| {
            shell.meters.reset_peak(key);
            cx.notify();
        }),
    );
    row(DB_H)
        .gap(dp(3.0))
        .child(div().flex().flex_1().child(level))
        .child(div().flex().flex_1().child(peak))
}

/// The colour of the name block.
fn color(look: &Look, key: StripKey) -> Rgba {
    match track(look, key) {
        Some((_, t)) => {
            let [r, g, b] = [t.color.0, t.color.1, t.color.2].map(u32::from);
            gpui::rgb((r << 16) | (g << 8) | b)
        }
        None if key == StripKey::StereoOut => look.theme.strip_output,
        None => look.theme.strip_master,
    }
}

pub(super) fn strip(look: &Look, place: &'static str, key: StripKey, rows: Rows) -> Div {
    let t = look.theme;
    let ids = Ids { place, key };
    let ui = look.view();
    let selected = matches!(key, StripKey::Track(i)
        if i == look.project().selected_track || ui.tracks.track_extra.contains(&i));
    let vca = track(look, key).is_some_and(|(_, t)| t.kind == TrackKind::Vca);
    let hidden = ui.mixer.hidden;
    let shows = |part: Part| place != "mixer" || !hidden.has(part);
    // View > Wide Channel Strips.
    let width = if place == "mixer" && ui.mixer.wide {
        look.m.strip_w * WIDE
    } else {
        look.m.strip_w
    };
    let frame = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(width))
        .h_full()
        .overflow_hidden()
        .border_r_dp(1.0)
        .border_color(t.strip_line);
    let frame = if selected {
        frame.bg(t.control_bar)
    } else {
        frame
    };
    // A press that reaches the strip itself selects its track: the controls keep theirs.
    let frame = match key {
        StripKey::Track(i) => frame.on_mouse_down(MouseButton::Left, look_select(look, i)),
        _ => frame,
    };
    let frame = if vca {
        // A VCA strip is a fader with Mute and Solo: none of the channel strip's slots.
        let above = INPUT_H
            + rows.inserts as f32 * look.m.slot_pitch
            + rows.sends as f32 * SENDS_H
            + OUTPUT_H
            + GROUP_H
            + PAN_H;
        frame.child(row(above).child("VCA"))
    } else {
        frame
            .children(shows(Part::Input).then(|| input(look, ids)))
            .children(shows(Part::AudioFx).then(|| inserts(look, ids, rows)))
            .children((shows(Part::Sends) && rows.sends > 0).then(|| sends(look, ids, rows)))
            .children(shows(Part::Output).then(|| output(look, ids)))
            .children(shows(Part::Group).then(|| group(look, ids)))
            .children(shows(Part::Pan).then(|| pan(look, ids)))
    };
    frame
        .child(readouts(look, ids))
        .child(div().flex_1().min_h_0().child(fader(look, ids)))
        .child(arm(look, ids))
        .child(mutes(look, ids))
        .child(
            row(look.m.name_block_h)
                .mt(dp(3.0))
                .bg(color(look, key))
                .text_size(dp(10.5))
                .child(rename::name(look, place, key).justify_center()),
        )
}

/// Selects the track of a strip, alone, as a click on it does.
fn look_select(
    look: &Look,
    track: usize,
) -> impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) {
    let act = look.act(move |session| {
        session.project.selected_track = track;
        session.ui.tracks.track_extra.clear();
    });
    move |_, window, cx| act(window, cx)
}

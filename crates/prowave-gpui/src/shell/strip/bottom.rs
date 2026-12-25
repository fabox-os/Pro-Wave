//! The foot of a strip: pan, the level and peak figures, the fader and its meter, and the
//! buttons above the name.

use gpui::{
    div, Div, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled,
};
use prowave_document::i18n::trf;
use prowave_document::model::TrackKind;
use prowave_studio::atmos::panner::strip_puck;
use prowave_studio::mixer::edit;
use prowave_studio::send_menu;
use prowave_ui_kit::{dp, Button, ButtonLook, Fader, Knob, Meter, PeakReadout};

use super::{blank, db_taper, inactive, row, track, Ids, ARM_H, DB_H, MUTE_H, PAN_H};
use crate::shell::controls::Param;
use crate::shell::{choices, texts, Look, StripKey};

/// The marks of the fader and its meter.
const FADER_MARKS: &[f32] = &[6.0, 3.0, 0.0, -3.0, -6.0, -10.0, -15.0, -20.0, -30.0, -40.0];

/// The puck of a track placed in the Dolby Atmos room; a click opens the 3D Object Panner.
fn puck(look: &Look, ids: Ids, track: usize, at: [f32; 3]) -> impl IntoElement {
    let theme = look.theme;
    // The higher the object, the larger its dot.
    let size = 5.0 + 4.0 * at[2].clamp(0.0, 1.0);
    let dot = div()
        .absolute()
        .size(dp(size))
        .rounded_full()
        .bg(theme.atmos_puck)
        .left(dp(14.0 + at[0].clamp(-1.0, 1.0) * 10.0 - size / 2.0))
        .top(dp(14.0 - at[1].clamp(-1.0, 1.0) * 10.0 - size / 2.0));
    let open = look.on_shell(move |shell, window, cx| shell.open_panner(track, window, cx));
    div()
        .id(ids.id("puck"))
        .debug_selector({
            let name = ids.id("puck");
            move || name.to_string()
        })
        .relative()
        .size(dp(28.0))
        .rounded(dp(14.0))
        .bg(theme.field)
        .child(dot)
        .tooltip(prowave_ui_kit::tooltip(choices::say("3D Object Panner")))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            open(window, cx);
        })
}

pub(super) fn pan(look: &Look, ids: Ids) -> Div {
    let area = row(PAN_H);
    let p = look.project();
    let Some((i, t)) = track(look, ids.key) else {
        // The outputs have no pan of their own yet.
        return area.child(Knob::pan(ids.id("pan"), 0.0).disabled(true));
    };
    // Sends on Faders: a send with a pan of its own is what the knob moves.
    let mut copy = t.clone();
    let on_faders = look.view().mixer.sends_on_faders;
    if let Some(value) = send_menu::own_pan(&mut copy, on_faders).map(|pan| *pan) {
        return area.child(
            Knob::pan(ids.id("send-pan"), value)
                .format(texts::pan)
                .on_edit(look.edit(Param::SendPan(i))),
        );
    }
    if let Some(at) = strip_puck(p, i) {
        return area.child(puck(look, ids, i, at));
    }
    let shown = edit::shown_pan(p, i);
    let knob = Knob::pan(ids.id("pan"), shown)
        .disabled(!edit::pan_free(p, i))
        .format(texts::pan)
        .on_edit(look.edit(Param::Pan(i)));
    let menu = look.shell.clone();
    let area = area.on_mouse_down(MouseButton::Right, move |event, window, cx| {
        cx.stop_propagation();
        let at = event.position;
        menu.update(cx, |shell, cx| shell.open_pan_mode(i, at, window, cx));
    });
    match t.stereo_width {
        None => area.child(knob),
        // Stereo Pan: the ring of the image's width round the knob, which wins where they
        // overlap.
        Some(width) => area.child(
            div()
                .relative()
                .size(dp(38.0))
                .child(
                    Knob::width_ring(ids.id("width"), width, shown)
                        .format(prowave_studio::pan_puck::width_text)
                        .tooltip(trf(
                            "Stereo width {}",
                            &[&prowave_studio::pan_puck::width_text(width)],
                        ))
                        .on_edit(look.edit(Param::Width(i))),
                )
                .child(
                    div()
                        .absolute()
                        .left(dp(7.0))
                        .top(dp(7.0))
                        // The ring under the knob neither takes its presses nor shows its
                        // tooltip there.
                        .occlude()
                        .child(knob.size(24.0)),
                ),
        ),
    }
}

/// The dB box and the peak held by the meter.
pub(super) fn readouts(look: &Look, ids: Ids) -> Div {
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

/// The fader and the meter beside it, lined up on the fader's travel.
pub(super) fn fader(look: &Look, ids: Ids) -> Div {
    let key = ids.key;
    let (p, mixer) = (look.project(), &look.view().mixer);
    let meter = Meter::new(look.meters.strip(key), db_taper())
        .inset(look.m.fader_cap_h / 2.0)
        .inactive(inactive(look, key))
        .marks(FADER_MARKS);
    let sends = edit::fader_bus(p, mixer, key).is_some();
    let fader = Fader::new(ids.id("fader"), edit::fader_db(p, mixer, key), db_taper())
        .default_value(0.0)
        .disabled(!edit::fader_free(p, mixer, key))
        .marks(FADER_MARKS)
        .label(choices::say("Volume"))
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
        "M" => button.lit(t.mute_on).label(choices::say("Mute")),
        "S" => button
            .lit(t.solo_on)
            .lit_ink(t.solo_ink)
            .label(choices::say("Solo")),
        "R" => button.lit(t.arm_on).label(choices::say("Record Enable")),
        _ => button
            .lit(t.monitor_on)
            .label(choices::say("Input Monitoring")),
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

/// M and S; on the Stereo Out, M and Bnc; on the Master, M and D. The outputs' are not ported
/// (nor in the egui app).
pub(super) fn mutes(look: &Look, ids: Ids) -> Div {
    let off = |what: &str, text: &'static str, label: &'static str| {
        Button::new(ids.id(what))
            .look(ButtonLook::Letter)
            .text(text)
            .width(27.0)
            .label(choices::say(label))
            .disabled(true)
    };
    let second = match ids.key {
        StripKey::Master => off("D", "D", "Dim"),
        StripKey::StereoOut => off("Bnc", "Bnc", "Bounce"),
        StripKey::Track(_) => letter(look, ids, "S", 27.0),
    };
    row(MUTE_H)
        .gap(dp(5.0))
        .child(letter(look, ids, "M", 27.0))
        .child(second)
}

/// R and I of a strip that records.
pub(super) fn arm(look: &Look, ids: Ids) -> Div {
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

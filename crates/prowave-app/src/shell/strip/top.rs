//! The head of a strip: the channel strip setting, gain reduction, the EQ thumbnail, the MIDI
//! FX slot and what the strip takes its signal from.

use gpui::{canvas, div, Div, ParentElement, Styled};
use prowave_document::i18n::trf;
use prowave_document::model::TrackKind;
use prowave_engine::{FxKind, InputSource};
use prowave_studio::{instrument_slot, midi_fx_slot};
use prowave_ui_kit::{dp, Icon, Painter, Slot, SlotState, SlotTone};

use super::{blank, inactive, row, track, Ids, EQ_H, GR_H, INPUT_H, MIDI_H, SETTING_H};
use crate::shell::{choices, Look, SlotKind, StripKey};

/// The gain reduction that fills the bar, in dB.
const FULL_REDUCTION: f32 = 24.0;
/// The frequencies of the EQ thumbnail's curve, and the dB it reaches to.
const EQ_POINTS: usize = 24;
const EQ_RANGE_DB: f32 = 18.0;

/// The Setting button: Copy, Paste and Reset of the whole strip.
pub(super) fn setting(look: &Look, ids: Ids) -> Div {
    let area = row(SETTING_H);
    let text = choices::say("Setting");
    if track(look, ids.key).is_none() {
        // The outputs keep their settings.
        let slot = blank(look, look.theme.slot_input).text_color(look.theme.text_dim);
        return area.child(slot.child(text));
    }
    area.child(
        Slot::new(ids.id("setting"), choices::say("Setting"))
            .text(text)
            .tone(SlotTone::Input)
            .on_event(look.slot(ids.key, SlotKind::Setting)),
    )
}

/// How much a compressor on the strip takes off, from the right.
pub(super) fn gain_reduction(look: &Look, ids: Ids) -> Div {
    let reduction = match ids.key {
        StripKey::Track(i) => look.meters.reduction(i),
        _ => 0.0,
    };
    let color = if inactive(look, ids.key) {
        look.theme.meter_off
    } else {
        look.theme.gain_reduction
    };
    let part = (reduction / FULL_REDUCTION).clamp(0.0, 1.0);
    row(GR_H).child(
        div()
            .flex()
            .justify_end()
            .w_full()
            .h(dp(6.0))
            .rounded(dp(1.0))
            .bg(look.theme.slot_empty)
            .children((reduction > 0.05).then(|| div().w(gpui::relative(part)).h_full().bg(color))),
    )
}

/// The curve of the strip's first equalizer that is on, or "EQ".
pub(super) fn eq(look: &Look, ids: Ids) -> Div {
    let found = track(look, ids.key).and_then(|(_, t)| {
        t.inserts
            .iter()
            .find(|x| matches!(x.kind, FxKind::ChannelEq | FxKind::MultiEq) && !x.bypass)
            .map(|x| (x.kind, x.params))
    });
    let theme = look.theme;
    let area = blank(look, theme.field)
        .h(dp(EQ_H - 4.0))
        .text_size(dp(10.0))
        .text_color(theme.text_dim);
    let area = match found {
        None => area.child(choices::say("EQ")),
        Some((kind, params)) => area.child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let mut p = Painter::new(window, bounds);
                    let (w, h) = p.size();
                    let freqs: Vec<f32> = (0..=EQ_POINTS)
                        .map(|i| 20.0 * 1000f32.powf(i as f32 / EQ_POINTS as f32))
                        .collect();
                    let curve = prowave_engine::response_db(kind, params, &freqs, 48_000.0);
                    let points: Vec<(f32, f32)> = curve
                        .iter()
                        .enumerate()
                        .map(|(i, db)| {
                            let x = 3.0 + i as f32 / EQ_POINTS as f32 * (w - 6.0);
                            let up = db.clamp(-EQ_RANGE_DB, EQ_RANGE_DB) / EQ_RANGE_DB;
                            (x, h / 2.0 - up * (h / 2.0 - 3.0))
                        })
                        .collect();
                    p.polyline(&points, 1.2, theme.eq_curve);
                },
            )
            .size_full(),
        ),
    };
    row(EQ_H).child(area)
}

/// The MIDI FX slot of an instrument or Drummer track.
pub(super) fn midi_fx(look: &Look, ids: Ids) -> Div {
    let area = row(MIDI_H);
    let Some((_, t)) = track(look, ids.key)
        .filter(|(_, t)| matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer))
    else {
        return area;
    };
    let mut slot = ids
        .slot("midi-fx", "MIDI FX")
        .on_event(look.slot(ids.key, SlotKind::MidiFx));
    if let Some(label) = midi_fx_slot::label(&t.midi_fx) {
        let off = inactive(look, ids.key) || t.midi_fx.iter().all(|fx| !fx.on);
        slot = slot.text(label).state(if off {
            SlotState::Bypassed
        } else {
            SlotState::Active
        });
    }
    area.child(slot)
}

/// The slot above the effects: what the strip takes its signal from.
pub(super) fn input(look: &Look, ids: Ids) -> Div {
    let area = row(INPUT_H);
    let Some((i, t)) = track(look, ids.key) else {
        return area;
    };
    let slot = |placeholder: &'static str| {
        ids.slot("input", placeholder)
            .tone(SlotTone::Input)
            .on_event(look.slot(ids.key, SlotKind::Input))
    };
    let filled =
        match t.kind {
            TrackKind::Audio => {
                let slot = slot("Input");
                let label = prowave_studio::audio_rec::input_label(t.input);
                // No Input is an empty slot.
                if label.is_empty() {
                    slot
                } else {
                    let mark = if matches!(t.input, InputSource::Stereo(_)) {
                        Icon::Stereo
                    } else {
                        Icon::Mono
                    };
                    slot.text(label).mark(mark)
                }
            }
            TrackKind::Instrument | TrackKind::Drummer => {
                let slot = slot("Instrument");
                match instrument_slot::label(t) {
                    Some(name) => slot.text(name).tone(SlotTone::Instrument).state(
                        if inactive(look, ids.key) {
                            SlotState::Bypassed
                        } else {
                            SlotState::Active
                        },
                    ),
                    None => slot,
                }
            }
            TrackKind::Aux => match look.project().aux_bus_of(i) {
                0 => slot("Input"),
                // Blue, as the egui app draws the bus an Aux strip listens to.
                bus => slot("Input")
                    .text(trf("Bus {}", &[&bus]))
                    .tone(SlotTone::Plugin),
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

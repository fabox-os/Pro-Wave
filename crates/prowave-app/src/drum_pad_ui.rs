//! The selected pad of the Drum Machine window: the envelope and filter of a synthesized drum
//! (a sample pad has its Quick Sampler for that) and the channel strip of the pad's track.

use egui::Ui;
use prowave_engine::drum_machine::PadSettings;
use prowave_engine::sampler::FilterMode;
use prowave_engine::{MAX_BUSES, MAX_INSERTS};

use crate::i18n::{tr, trf};
use crate::instruments::common::slider;
use crate::mixer::MixerView;
use crate::model::{Insert, Project, SendSlot};
use crate::UiState;

/// The attack and filter of a synthesized drum.
pub fn voice(ui: &mut Ui, st: &mut PadSettings) {
    egui::Grid::new("drum_pad_voice")
        .num_columns(2)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            slider(
                ui,
                tr("Attack"),
                &mut st.attack_ms,
                0.0..=2000.0,
                " ms",
                false,
            );
            ui.label(tr("Filter"));
            egui::ComboBox::from_id_salt("drum_pad_filter")
                .selected_text(st.filter.map_or(tr("Off"), |f| tr(f.name())))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut st.filter, None, tr("Off"));
                    for &mode in FilterMode::ALL {
                        ui.selectable_value(&mut st.filter, Some(mode), tr(mode.name()));
                    }
                });
            ui.end_row();
            if st.filter.is_some() {
                slider(
                    ui,
                    tr("Cutoff"),
                    &mut st.cutoff_hz,
                    20.0..=20_000.0,
                    " Hz",
                    true,
                );
                slider(ui, tr("Resonance"), &mut st.resonance, 0.0..=1.0, "", false);
            }
        });
}

/// The channel strip of the track of pad `pad` of the Drum Machine on track `ti`: the same
/// strip the Mixer shows, so what is set here is set there.
pub fn strip(ui: &mut Ui, p: &mut Project, s: &mut UiState, ti: usize, pad: usize) {
    let Some(track) = p.pad_track(ti, pad) else {
        ui.weak(tr("A pad with a sound has a channel strip"));
        return;
    };
    let mut buses = Vec::new();
    {
        let Some(t) = p.tracks.get_mut(track) else {
            return;
        };
        ui.horizontal(|ui| {
            ui.toggle_value(&mut t.mute, tr("Mute"));
            ui.toggle_value(&mut t.solo, tr("Solo"));
        });
        egui::Grid::new("drum_pad_strip")
            .num_columns(2)
            .spacing([10.0, 4.0])
            .show(ui, |ui| {
                ui.label(tr("Level"));
                ui.add(egui::Slider::new(&mut t.volume_db, -60.0..=6.0).suffix(" dB"));
                ui.end_row();
                ui.label(tr("Pan"));
                ui.add(
                    egui::Slider::new(&mut t.pan, -1.0..=1.0)
                        .custom_formatter(|v, _| format!("{:+.0}", v * 100.0)),
                );
                ui.end_row();
            });
        ui.strong(tr("Audio FX"));
        inserts(ui, s, track, &mut t.inserts);
        ui.strong(tr("Sends"));
        sends(ui, &mut t.sends, &mut buses);
    }
    // A bus a pad newly sends to gets an Aux strip to play it.
    for bus in buses {
        p.add_aux_for_bus(bus);
    }
}

/// The strip's sends and an empty one to add another. Buses newly sent to go into `picked`.
fn sends(ui: &mut Ui, sends: &mut Vec<SendSlot>, picked: &mut Vec<u16>) {
    egui::Grid::new("drum_pad_sends")
        .num_columns(2)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            let rows = (sends.len() + 1).min(prowave_engine::MAX_SENDS);
            for row in 0..rows {
                let now = sends.get(row).and_then(|s| s.bus).unwrap_or(0);
                let mut bus = now;
                ui.add(
                    egui::DragValue::new(&mut bus)
                        .speed(0.1)
                        .range(0..=MAX_BUSES as u16)
                        .custom_formatter(|v, _| {
                            if v < 0.5 {
                                tr("None").to_string()
                            } else {
                                trf("Bus {}", &[&format!("{v:.0}")])
                            }
                        }),
                );
                if bus != now {
                    if row == sends.len() {
                        sends.push(SendSlot {
                            bus: None,
                            level: 0.5,
                            pre: false,
                            tap: Default::default(),
                        });
                    }
                    sends[row].bus = (bus > 0).then_some(bus);
                    picked.extend(sends[row].bus);
                }
                match sends.get_mut(row).filter(|s| s.bus.is_some()) {
                    Some(send) => {
                        ui.add(
                            egui::Slider::new(&mut send.level, 0.0..=1.0)
                                .custom_formatter(|v, _| format!("{:.0} %", v * 100.0)),
                        );
                    }
                    None => {
                        ui.label("");
                    }
                }
                ui.end_row();
            }
        });
}

/// The strip's effects: each with its power switch, its name (which opens its window) and a
/// remove button, and a button that opens the plug-in menu to add one.
fn inserts(ui: &mut Ui, s: &mut UiState, track: usize, inserts: &mut Vec<Insert>) {
    let mut remove = None;
    for (slot, insert) in inserts.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let mut on = !insert.bypass;
            ui.checkbox(&mut on, "");
            insert.bypass = !on;
            if ui.button(insert.label()).clicked() {
                s.mixer.fx_window = Some((track, slot));
            }
            if ui.small_button("✕").clicked() {
                remove = Some(slot);
            }
        });
    }
    if let Some(slot) = remove {
        inserts.remove(slot);
        if s.mixer.fx_window.is_some_and(|(t, _)| t == track) {
            s.mixer.fx_window = None;
        }
    }
    if inserts.len() < MAX_INSERTS {
        let add = ui.button(tr("Add Effect"));
        if let Some(insert) = pick_effect(&add, &mut s.mixer) {
            inserts.push(insert);
            s.mixer.fx_window = Some((track, inserts.len() - 1));
        }
    }
}

/// The plug-in menu of an empty effect slot, opened by a click on `response`: the same as a
/// track's (every effect, LADSPA and hosted plug-ins). Returns the effect picked.
fn pick_effect(response: &egui::Response, mixer: &mut MixerView) -> Option<Insert> {
    let recent = mixer.recent_picks.clone();
    let choice =
        crate::native_popup::menu(response, || crate::plugin_picker::items(&recent, false))?;
    match choice {
        crate::plugin_picker::Choice::NoPlugin => None,
        crate::plugin_picker::Choice::Pick(pick) => {
            crate::plugin_picker::remember(&mut mixer.recent_picks, pick.clone());
            Some(crate::mixer::pick_insert(pick))
        }
    }
}

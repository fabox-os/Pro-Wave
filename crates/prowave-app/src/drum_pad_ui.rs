//! The selected pad of the Drum Machine window: its sound's Quick Sampler section (waveform,
//! trim, reverse, one shot or gate, envelope and filter) and its channel strip (mute, solo,
//! inserts and sends).

use egui::{vec2, Color32, Ui};
use prowave_engine::drum_machine::{PadKind, PadSettings, PAD_SENDS};
use prowave_engine::sampler::FilterMode;
use prowave_engine::{FxKind, MAX_BUSES};

use crate::drum_kit::{PadUse, MAX_PAD_INSERTS};
use crate::i18n::{tr, trf};
use crate::instruments::common::slider;
use crate::instruments::waveform;
use crate::model::Insert;
use crate::UiState;

const WAVE: egui::Vec2 = vec2(280.0, 80.0);
/// How close, in points, the pointer has to be to take hold of the start or end.
const REACH: f32 = 8.0;

/// The start or the end of the pad's sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trim {
    Start,
    End,
}

/// The waveform of a sample pad with its start and end.
pub fn sample(ui: &mut Ui, s: &mut UiState, pad: &mut PadUse) {
    let Some(path) = pad.sample.clone() else {
        return;
    };
    let wave = match s.instruments.waves.get(ui.ctx(), &path) {
        None => {
            ui.add_sized(WAVE, egui::Spinner::new());
            return;
        }
        Some(Err(e)) => {
            ui.colored_label(
                Color32::from_rgb(0xe0, 0x70, 0x60),
                trf("Cannot load: {}", &[&e]),
            );
            return;
        }
        Some(Ok(wave)) => wave,
    };
    let len = wave.frames().max(1);
    let st = &mut pad.settings;
    let frame = |f: f32| (f.clamp(0.0, 1.0) * len as f32) as u32;
    let (start, end) = (frame(st.start), frame(st.end).max(1));
    let (response, axis) = waveform::draw(ui, &wave, WAVE, start, end);
    if let Some(pos) = response.interact_pointer_pos() {
        if response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
            let (a, b) = ((pos.x - axis.x(start)).abs(), (pos.x - axis.x(end)).abs());
            s.instruments.pad_trim = if a <= b && a <= REACH {
                Some(Trim::Start)
            } else if b <= REACH {
                Some(Trim::End)
            } else {
                None
            };
        }
        if response.dragged() {
            let at = axis.frame(pos.x) as f32 / len as f32;
            match s.instruments.pad_trim {
                Some(Trim::Start) => st.start = at.min(st.end - 0.01).max(0.0),
                Some(Trim::End) => st.end = at.max(st.start + 0.01).min(1.0),
                None => {}
            }
        }
    }
    if !ui.input(|i| i.pointer.primary_down()) {
        s.instruments.pad_trim = None;
    }
    let trim = Color32::from_rgb(0x70, 0xd0, 0x80);
    waveform::handle(ui, &axis, start, trim);
    waveform::handle(ui, &axis, end, trim);
}

/// The pad's playback: how it is triggered, its envelope and its filter.
pub fn playback(ui: &mut Ui, st: &mut PadSettings) {
    egui::Grid::new("drum_pad_playback")
        .num_columns(2)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            if st.kind == PadKind::Sample {
                ui.label(tr("Playback"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut st.gate, false, tr("One Shot"));
                    ui.selectable_value(&mut st.gate, true, tr("Gate"));
                    ui.checkbox(&mut st.reverse, tr("Reverse"));
                });
                ui.end_row();
            }
            slider(
                ui,
                tr("Attack"),
                &mut st.attack_ms,
                0.0..=2000.0,
                " ms",
                false,
            );
            slider(
                ui,
                tr("Release"),
                &mut st.release_ms,
                0.0..=5000.0,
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

/// The pad's channel strip.
pub fn strip(ui: &mut Ui, pad: &mut PadUse) {
    let st = &mut pad.settings;
    ui.horizontal(|ui| {
        ui.toggle_value(&mut st.mute, tr("Mute"));
        ui.toggle_value(&mut st.solo, tr("Solo"));
    });
    ui.strong(tr("Audio FX"));
    inserts(ui, &mut pad.inserts);
    ui.strong(tr("Sends"));
    egui::Grid::new("drum_pad_sends")
        .num_columns(2)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            for send in st.sends.iter_mut().take(PAD_SENDS) {
                ui.add(
                    egui::DragValue::new(&mut send.bus)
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
                let on = send.bus != 0;
                ui.add_enabled(
                    on,
                    egui::Slider::new(&mut send.level, 0.0..=1.0)
                        .custom_formatter(|v, _| format!("{:.0} %", v * 100.0)),
                );
                ui.end_row();
            }
        });
}

/// The effects the pad's strip can hold.
fn kinds() -> impl Iterator<Item = FxKind> {
    FxKind::ALL.into_iter().filter(|&k| k != FxKind::Plugin)
}

fn inserts(ui: &mut Ui, inserts: &mut Vec<Insert>) {
    let mut remove = None;
    for (i, insert) in inserts.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let mut on = !insert.bypass;
            ui.checkbox(&mut on, "");
            insert.bypass = !on;
            egui::CollapsingHeader::new(insert.kind.name())
                .id_salt(("drum_pad_insert", i))
                .show(ui, |ui| {
                    egui::Grid::new(("drum_pad_insert_params", i))
                        .num_columns(2)
                        .show(ui, |ui| {
                            for (info, value) in
                                insert.kind.params().iter().zip(insert.params.iter_mut())
                            {
                                let suffix = format!(" {}", info.unit);
                                slider(
                                    ui,
                                    info.name,
                                    value,
                                    info.min..=info.max,
                                    &suffix,
                                    info.log,
                                );
                            }
                        });
                });
            if ui.small_button("✕").clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        inserts.remove(i);
    }
    if inserts.len() < MAX_PAD_INSERTS {
        ui.menu_button(tr("Add Effect"), |ui| {
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    for kind in kinds() {
                        if ui.button(kind.name()).clicked() {
                            inserts.push(Insert::new(kind));
                            ui.close();
                        }
                    }
                });
        });
    }
}

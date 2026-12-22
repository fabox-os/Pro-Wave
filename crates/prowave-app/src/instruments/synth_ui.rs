//! The Sampler's sound settings: the dials, the filter, the modulation envelope, the two LFOs
//! and the modulation matrix.

use egui::Ui;
use prowave_engine::sampler::{
    dial, EnvSettings, FilterMode, FilterSettings, LfoShape, ModDest, ModSource, SamplerSettings,
    PARAMS, VOICES,
};

use super::common::slider;
use crate::i18n::tr;

fn grid(id: &str) -> egui::Grid {
    egui::Grid::new(id).num_columns(2).spacing([10.0, 4.0])
}

/// Level, Attack and Release.
pub fn dials(ui: &mut Ui, params: &mut [f32; PARAMS]) {
    grid("sampler_dials").show(ui, |ui| {
        for (i, label, suffix) in [
            (dial::LEVEL, tr("Level"), " dB"),
            (dial::ATTACK, tr("Attack"), " ms"),
            (dial::RELEASE, tr("Release"), " ms"),
        ] {
            let d = prowave_engine::sampler::DIALS[i];
            slider(ui, label, &mut params[i], d.min..=d.max, suffix, false);
        }
    });
}

/// The filter every voice goes through.
pub fn filter(ui: &mut Ui, f: &mut FilterSettings) {
    ui.checkbox(&mut f.on, tr("Filter"));
    ui.add_enabled_ui(f.on, |ui| {
        grid("sampler_filter").show(ui, |ui| {
            ui.label(tr("Type"));
            ui.horizontal(|ui| {
                for &mode in FilterMode::ALL {
                    ui.selectable_value(&mut f.mode, mode, tr(mode.name()));
                }
                ui.checkbox(&mut f.four_pole, "24 dB/oct");
            });
            ui.end_row();
            slider(
                ui,
                tr("Cutoff"),
                &mut f.cutoff_hz,
                20.0..=20_000.0,
                " Hz",
                true,
            );
            slider(ui, tr("Resonance"), &mut f.resonance, 0.0..=1.0, "", false);
            slider(
                ui,
                tr("Key Tracking"),
                &mut f.key_track,
                0.0..=1.0,
                "",
                false,
            );
        });
    });
}

/// The modulation envelopes, the LFOs, the voices and the bend range.
pub fn generators(ui: &mut Ui, s: &mut SamplerSettings) {
    ui.columns(3, |columns| {
        envelope(&mut columns[0], "Envelope 2", "sampler_env2", &mut s.env2);
        envelope(&mut columns[1], "Envelope 3", "sampler_env3", &mut s.env3);
    });
    ui.columns(3, |columns| {
        for (i, (lfo, ui)) in s.lfos.iter_mut().zip(columns.iter_mut()).enumerate() {
            ui.strong(format!("LFO {}", i + 1));
            grid(["sampler_lfo1", "sampler_lfo2", "sampler_lfo3"][i]).show(ui, |ui| {
                ui.label(tr("Waveform"));
                egui::ComboBox::from_id_salt(("sampler_lfo_shape", i))
                    .selected_text(tr(lfo.shape.name()))
                    .show_ui(ui, |ui| {
                        for &shape in LfoShape::ALL {
                            ui.selectable_value(&mut lfo.shape, shape, tr(shape.name()));
                        }
                    });
                ui.end_row();
                slider(ui, tr("Rate"), &mut lfo.rate_hz, 0.01..=40.0, " Hz", true);
                slider(ui, tr("Delay"), &mut lfo.delay, 0.0..=10.0, " s", false);
                slider(ui, tr("Fade"), &mut lfo.fade, 0.0..=10.0, " s", false);
                ui.label(tr("Key Sync"));
                ui.checkbox(&mut lfo.key_sync, "");
                ui.end_row();
            });
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("Voices"));
        ui.add(egui::DragValue::new(&mut s.voices).range(1..=VOICES as u8));
        ui.label(tr("Pitch Bend Range"));
        ui.add(
            egui::DragValue::new(&mut s.bend_range)
                .range(0..=24)
                .suffix(" st"),
        );
    });
}

fn envelope(ui: &mut Ui, title: &str, id: &str, e: &mut EnvSettings) {
    ui.strong(tr(title));
    grid(id).show(ui, |ui| {
        slider(ui, tr("Attack"), &mut e.attack, 0.0..=10.0, " s", false);
        slider(ui, tr("Hold"), &mut e.hold, 0.0..=10.0, " s", false);
        slider(ui, tr("Decay"), &mut e.decay, 0.0..=10.0, " s", false);
        slider(ui, tr("Sustain"), &mut e.sustain, 0.0..=1.0, "", false);
        slider(ui, tr("Release"), &mut e.release, 0.0..=10.0, " s", false);
    });
}

fn source_box(ui: &mut Ui, id: (&str, usize), value: &mut ModSource) {
    egui::ComboBox::from_id_salt(id)
        .width(120.0)
        .selected_text(tr(value.name()))
        .show_ui(ui, |ui| {
            for &source in ModSource::ALL {
                ui.selectable_value(value, source, tr(source.name()));
            }
        });
}

/// The ten rows of the modulation matrix.
pub fn matrix(ui: &mut Ui, s: &mut SamplerSettings) {
    ui.strong(tr("Modulation Matrix"));
    egui::Grid::new("sampler_matrix")
        .num_columns(6)
        .spacing([8.0, 3.0])
        .striped(true)
        .show(ui, |ui| {
            ui.label("#");
            ui.label(tr("Source"));
            ui.label(tr("Via"));
            ui.label(tr("Destination"));
            ui.label(tr("Amount"));
            ui.label("");
            ui.end_row();
            for (i, slot) in s.matrix.iter_mut().enumerate() {
                ui.label((i + 1).to_string());
                source_box(ui, ("mod_source", i), &mut slot.source);
                source_box(ui, ("mod_via", i), &mut slot.via);
                egui::ComboBox::from_id_salt(("mod_dest", i))
                    .width(130.0)
                    .selected_text(tr(slot.dest.name()))
                    .show_ui(ui, |ui| {
                        for &dest in ModDest::ALL {
                            ui.selectable_value(&mut slot.dest, dest, tr(dest.name()));
                        }
                    });
                ui.add(egui::Slider::new(&mut slot.amount, -1.0..=1.0).show_value(false));
                let (scale, unit) = slot.dest.scale();
                if slot.dest == ModDest::None {
                    ui.label("");
                } else {
                    ui.label(format!("{:+.1} {unit}", slot.amount * scale));
                }
                ui.end_row();
            }
        });
}

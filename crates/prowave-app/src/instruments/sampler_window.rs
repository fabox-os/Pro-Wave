//! The interface of [`prowave_studio::instruments::sampler_window`].
pub(crate) use prowave_studio::instruments::sampler_window::*;

use super::{patch, synth_ui, zone_ui};
use crate::i18n::{tr, trf};
use crate::model::{Project, SamplerUse};
use crate::sampler_load::SamplerSource;
use crate::UiState;
use egui::{Color32, Ui};

pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(ti) = s.instruments.sampler else {
        return;
    };
    let Some(current) = p.tracks.get(ti).and_then(|t| t.sampler.clone()) else {
        s.instruments.sampler = None;
        return;
    };
    let mut next = current.clone();
    let mut open = true;
    let title = format!("{} · {}", tr("Sampler"), p.tracks[ti].name);
    egui::Window::new(title)
        .id(egui::Id::unique("sampler_window"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| body(ui, p, s, ti, &mut next));
    if next != current && p.tracks[ti].sampler.as_ref() == Some(&current) {
        // A file loaded in this frame has already replaced the track's Sampler otherwise.
        p.tracks[ti].sampler = Some(next);
    }
    if !open {
        super::common::stop_key(s);
        s.instruments.sampler = None;
    }
}

fn body(ui: &mut Ui, p: &mut Project, s: &mut UiState, ti: usize, next: &mut SamplerUse) {
    toolbar(ui, p, s, ti, next);
    if let Some(e) = &s.instruments.error {
        ui.colored_label(Color32::from_rgb(0xe0, 0x70, 0x60), e);
    }
    ui.horizontal(|ui| {
        let tab = &mut s.instruments.editor.tab;
        ui.selectable_value(tab, Tab::Mapping, tr("Mapping"));
        ui.selectable_value(tab, Tab::Sound, tr("Sound"));
        ui.selectable_value(tab, Tab::Modulation, tr("Modulation"));
    });
    ui.separator();
    match s.instruments.editor.tab {
        Tab::Mapping => match s.instruments.editor.zones(next) {
            Ok(zones) => {
                let mut edited = (*zones).clone();
                zone_ui::show(ui, &mut edited, s, ti);
                if edited != *zones {
                    keep(next, edited);
                }
            }
            Err(e) => {
                ui.colored_label(
                    Color32::from_rgb(0xe0, 0x70, 0x60),
                    trf("Cannot load: {}", &[&e]),
                );
            }
        },
        Tab::Sound => {
            synth_ui::dials(ui, &mut next.params);
            synth_ui::filter(ui, &mut next.settings.filter);
            ui.separator();
            synth_ui::generators(ui, &mut next.settings);
        }
        Tab::Modulation => synth_ui::matrix(ui, &mut next.settings),
    }
}

fn toolbar(ui: &mut Ui, p: &mut Project, s: &mut UiState, ti: usize, next: &mut SamplerUse) {
    ui.horizontal(|ui| {
        match &mut next.source {
            SamplerSource::Custom(name) => {
                ui.add(egui::TextEdit::singleline(name).desired_width(180.0));
            }
            source => {
                ui.strong(source.name());
            }
        }
        if ui.button(tr("Import SFZ/EXS…")).clicked() {
            let picked = rfd::FileDialog::new()
                .add_filter("SFZ, EXS", &["sfz", "SFZ", "exs", "EXS"])
                .pick_file();
            if let Some(path) = picked {
                load_instrument(p, s, ti, &path);
            }
        }
        if ui.button(tr("Load Patch…")).clicked() {
            let picked = rfd::FileDialog::new()
                .add_filter("Pro Wave Sampler", &[patch::EXTENSION])
                .pick_file();
            if let Some(path) = picked {
                load_patch(p, s, ti, &path);
            }
        }
        if ui.button(tr("Save Patch…")).clicked() {
            let picked = rfd::FileDialog::new()
                .add_filter("Pro Wave Sampler", &[patch::EXTENSION])
                .set_file_name(format!("{}.{}", next.source.name(), patch::EXTENSION))
                .save_file();
            if let Some(path) = picked {
                s.instruments.error = patch::save(&path, next).err();
            }
        }
        if can_revert(next) && ui.button(tr("Revert Zones")).clicked() {
            next.edit = None;
        }
    });
}

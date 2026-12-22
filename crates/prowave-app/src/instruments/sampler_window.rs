//! The Sampler window (Logic: Sampler): the zone and group editor, the sound settings and the
//! modulation matrix, with the buttons that load instruments and keep patches.

use std::path::Path;
use std::sync::Arc;

use egui::{Color32, Ui};

use super::mapping::Mapping;
use super::{map_view, patch, synth_ui, zone_ui};
use crate::i18n::{tr, trf};
use crate::model::{Project, SamplerUse};
use crate::sampler_load::{mapping_of, SamplerSource};
use crate::UiState;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Mapping,
    Sound,
    Modulation,
}

/// What the window remembers that is not part of the instrument.
#[derive(Default)]
pub struct Editor {
    pub tab: Tab,
    pub group: usize,
    pub zone: Option<usize>,
    pub drag: Option<map_view::Drag>,
    /// The zones of the instrument as its file describes them, while it has not been edited.
    base: Option<(SamplerSource, Result<Arc<Mapping>, String>)>,
}

impl Editor {
    /// The zones shown for `sampler`: the edited ones, else the file's (read once).
    pub(super) fn zones(&mut self, sampler: &SamplerUse) -> Result<Arc<Mapping>, String> {
        if let Some(edit) = &sampler.edit {
            return Ok(edit.clone());
        }
        match &self.base {
            Some((source, zones)) if *source == sampler.source => zones.clone(),
            _ => {
                let zones = mapping_of(&sampler.source).map(Arc::new);
                self.base = Some((sampler.source.clone(), zones.clone()));
                zones
            }
        }
    }
}

/// Keeps `mapping` as the edited zones of `sampler`. An edited Quick Sampler becomes an
/// ordinary Sampler: its modes no longer describe it.
pub(super) fn keep(sampler: &mut SamplerUse, mapping: Mapping) {
    if matches!(sampler.source, SamplerSource::Quick(_)) {
        sampler.source = SamplerSource::Custom(sampler.source.name());
    }
    sampler.edit = Some(Arc::new(mapping));
}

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

/// Loads an SFZ or EXS instrument on track `ti`.
fn load_instrument(p: &mut Project, s: &mut UiState, ti: usize, path: &Path, ext: &str) {
    let source = if ext == "exs" {
        SamplerSource::Exs(path.to_path_buf())
    } else {
        SamplerSource::Sfz(path.to_path_buf())
    };
    super::set_sampler(p, ti, super::import::new_sampler(source));
    s.instruments.editor.zone = None;
    s.instruments.editor.group = 0;
    s.instruments.error = None;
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
                let ext = path
                    .extension()
                    .map(|e| e.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();
                load_instrument(p, s, ti, &path, &ext);
            }
        }
        if ui.button(tr("Load Patch…")).clicked() {
            let picked = rfd::FileDialog::new()
                .add_filter("Pro Wave Sampler", &[patch::EXTENSION])
                .pick_file();
            if let Some(path) = picked {
                match patch::load(&path) {
                    Ok(loaded) => {
                        super::set_sampler(p, ti, loaded);
                        s.instruments.editor.zone = None;
                        s.instruments.error = None;
                    }
                    Err(e) => s.instruments.error = Some(e),
                }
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
        let from_file = matches!(
            next.source,
            SamplerSource::Sfz(_) | SamplerSource::Exs(_) | SamplerSource::Audio { .. }
        );
        if from_file && next.edit.is_some() && ui.button(tr("Revert Zones")).clicked() {
            next.edit = None;
        }
    });
}

/// A file dropped while the window is open: an instrument replaces the Sampler's, a sound
/// becomes a zone.
pub fn drop_file(p: &mut Project, s: &mut UiState, ti: usize, path: &Path, ext: &str) -> bool {
    if ext == "sfz" || ext == "exs" {
        load_instrument(p, s, ti, path, ext);
        return true;
    }
    if !super::common::is_audio(path) {
        return false;
    }
    let Some(sampler) = p.tracks.get_mut(ti).and_then(|t| t.sampler.as_mut()) else {
        return false;
    };
    let Ok(zones) = s.instruments.editor.zones(sampler) else {
        return false;
    };
    let mut edited = (*zones).clone();
    let added = edited.add_files(&[path.to_path_buf()], s.instruments.editor.group);
    s.instruments.editor.zone = Some(added.start).filter(|z| *z < edited.zones.len());
    keep(sampler, edited);
    true
}

//! The Project Audio window.
use super::ops::{self, FileRow};
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::Project;
use crate::UiState;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// An action that needs a file or folder chosen first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    Add,
    Backup,
    CopyConvert,
    ImportInfo,
    ExportInfo,
    /// Shows the first selected file in the file manager.
    Reveal,
    /// Opens the first selected file in the system's editor for it.
    OpenExternal,
}

/// What the window shows and has selected.
#[derive(Default)]
pub(crate) struct View {
    pub open: bool,
    pub selected: Vec<PathBuf>,
    /// The files whose regions are listed under them.
    pub expanded: BTreeSet<PathBuf>,
    pub request: Option<Request>,
}

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| s.browser.project_audio.open,
    apply: |_, _, s| s.browser.project_audio.open = !s.browser.project_audio.open,
    window: Some(WindowId::ProjectAudio),
    ..Feature::NONE
};
const LABELS: &[&str] = &["Project Audio"];

/// Asks for the file or folder `request` needs and does it.
#[cfg(not(target_arch = "wasm32"))]
fn answer(p: &mut Project, s: &mut UiState, request: Request) {
    let dialog = rfd::FileDialog::new();
    match request {
        Request::Reveal => {
            if let Some(path) = s.browser.project_audio.selected.first().cloned() {
                if let Err(e) = crate::file_commands::reveal(&path) {
                    s.status = Some(trf("cannot open {}: {}", &[&path.display(), &e]));
                }
            }
        }
        Request::OpenExternal => {
            if let Some(path) = s.browser.project_audio.selected.first().cloned() {
                if let Err(e) = crate::file_commands::open_external(&path) {
                    s.status = Some(trf("cannot open {}: {}", &[&path.display(), &e]));
                }
            }
        }
        Request::Add => {
            let sounds = [
                "wav", "wave", "aif", "aiff", "flac", "mp3", "caf", "ogg", "m4a",
            ];
            if let Some(path) = dialog.add_filter(tr("Audio File…"), &sounds).pick_file() {
                if let Err(e) = ops::add_file(p, &mut s.browser.project_audio, &path) {
                    s.status = Some(trf("cannot import {}: {}", &[&path.display(), &e]));
                }
            }
        }
        Request::Backup | Request::CopyConvert => {
            if let Some(dir) = dialog.pick_folder() {
                if request == Request::Backup {
                    ops::backup_to(p, s, &dir);
                } else {
                    ops::convert_to(p, s, &dir);
                }
            }
        }
        Request::ImportInfo => {
            if let Some(path) = dialog.add_filter("JSON", &["json"]).pick_file() {
                ops::import_info(p, s, &path);
            }
        }
        Request::ExportInfo => {
            let dialog = dialog.add_filter("JSON", &["json"]);
            if let Some(path) = dialog.set_file_name("regions.json").save_file() {
                ops::export_info(p, s, &path);
            }
        }
    }
}

/// A browser has no dialog that answers at once.
#[cfg(target_arch = "wasm32")]
fn answer(_: &mut Project, s: &mut UiState, _: Request) {
    s.status = Some(tr("Not available in the browser").into());
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if let Some(request) = s.browser.project_audio.request.take() {
        answer(p, s, request);
    }
    if !s.browser.project_audio.open {
        return;
    }
    let mut open = true;
    egui::Window::new(tr("Project Audio"))
        .id(egui::Id::unique("project_audio"))
        .open(&mut open)
        .default_pos([320.0, 96.0])
        .default_size([520.0, 360.0])
        .show(ctx, |ui| body(ui, p, s));
    s.browser.project_audio.open &= open;
}

fn body(ui: &mut egui::Ui, p: &mut Project, s: &mut UiState) {
    ui.horizontal_wrapped(|ui| {
        for (label, request) in [
            (tr("Add Audio File"), Request::Add),
            (tr("Backup Files"), Request::Backup),
            (tr("Copy/Convert Files"), Request::CopyConvert),
            (tr("Import Region Information"), Request::ImportInfo),
            (tr("Export Region Information"), Request::ExportInfo),
        ] {
            if ui.button(label).clicked() {
                s.browser.project_audio.request = Some(request);
            }
        }
        if ui.button(tr("Add Region")).clicked() {
            ops::add_region(p, s);
        }
        if ui.button(tr("Delete Files")).clicked() {
            ops::delete(p, s);
        }
        if ui.button(tr("Optimize Files")).clicked() {
            ops::optimize(p, s);
        }
        if ui.button(tr("Select Unused")).clicked() {
            ops::select_unused(p, &mut s.browser.project_audio);
        }
        if ui.button(tr("Create Group")).clicked() {
            ops::create_group(p, s);
        }
    });
    ui.separator();
    let files = ops::files(p);
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            let mut group = 0;
            for file in &files {
                if file.group != group {
                    group = file.group;
                    let name = usize::from(group)
                        .checked_sub(1)
                        .and_then(|i| p.extras.audio_pool.groups.get(i));
                    ui.strong(name.map_or("", String::as_str));
                }
                row(ui, p, s, file);
            }
            if files.is_empty() {
                ui.weak(tr("No audio files yet"));
            }
        });
}

fn row(ui: &mut egui::Ui, p: &Project, s: &mut UiState, file: &FileRow) {
    let view = &mut s.browser.project_audio;
    let shown = view.expanded.contains(&file.path);
    ui.horizontal(|ui| {
        let arrow = if shown { "⏷" } else { "⏵" };
        if ui.small_button(arrow).clicked() {
            if shown {
                view.expanded.remove(&file.path);
            } else {
                view.expanded.insert(file.path.clone());
            }
        }
        if ui.small_button("🔊").clicked() {
            s.browser.preview.toggle_from_editor(&file.path);
        }
        let selected = view.selected.contains(&file.path);
        let resp = ui.selectable_label(selected, &file.name);
        if resp.clicked() {
            if ui.input(|i| i.modifiers.command || i.modifiers.shift) {
                if selected {
                    view.selected.retain(|x| *x != file.path);
                } else {
                    view.selected.push(file.path.clone());
                }
            } else {
                view.selected = vec![file.path.clone()];
            }
        }
        if file.unused() {
            ui.weak(tr("unused"));
        }
    });
    if view.expanded.contains(&file.path) {
        for &(t, r) in &file.regions {
            let region = &p.tracks[t].regions[r];
            ui.horizontal(|ui| {
                ui.add_space(48.0);
                let at = trf("{} · bar {}", &[&region.name, &region.start_bar.floor()]);
                if ui.link(at).clicked() {
                    s.tracks.select_only(t, r);
                }
            });
        }
    }
}

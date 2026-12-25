use super::ops;
use crate::file_dialog::{FileDialogSpec, Picker};
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use crate::model::Project;
use crate::ViewState;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The audio files Add Audio File offers.
pub const ADD_EXTENSIONS: [&str; 9] = [
    "wav", "wave", "aif", "aiff", "flac", "mp3", "caf", "ogg", "m4a",
];

/// What the window shows and has selected.
#[derive(Default)]
pub struct View {
    pub open: bool,
    pub selected: Vec<PathBuf>,
    /// The files whose regions are listed under them.
    pub expanded: BTreeSet<PathBuf>,
    pub request: Option<Request>,
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| s.browser.project_audio.open,
    apply: |_, _, s| s.browser.project_audio.open = !s.browser.project_audio.open,
    window: Some(WindowId::ProjectAudio),
    ..Feature::NONE
};

/// An action that needs a file or folder chosen first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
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

const LABELS: &[&str] = &["Project Audio"];

impl Request {
    /// The dialog that asks for its file or folder; `None` for the two that take the selected
    /// file.
    pub fn dialog(self) -> Option<FileDialogSpec> {
        let of = FileDialogSpec::new;
        Some(match self {
            Request::Add => of(Picker::OpenFile).filter(tr("Audio File…"), &ADD_EXTENSIONS),
            Request::Backup | Request::CopyConvert => of(Picker::OpenFolder),
            Request::ImportInfo => of(Picker::OpenFile).filter("JSON", &["json"]),
            Request::ExportInfo => of(Picker::SaveFile)
                .filter("JSON", &["json"])
                .name("regions.json".into()),
            Request::Reveal | Request::OpenExternal => return None,
        })
    }
}

/// Reveal and Open in External Sample Editor, on the first selected file.
pub fn open_selected(s: &mut ViewState, request: Request) {
    let Some(path) = s.browser.project_audio.selected.first().cloned() else {
        return;
    };
    let done = match request {
        Request::Reveal => crate::file_commands::reveal(&path),
        Request::OpenExternal => crate::file_commands::open_external(&path),
        _ => return,
    };
    if let Err(e) = done {
        s.status = Some(trf("cannot open {}: {}", &[&path.display(), &e]));
    }
}

/// Does `request` with the file or folder chosen for it.
pub fn answer(p: &mut Project, s: &mut ViewState, request: Request, path: &Path) {
    match request {
        Request::Add => {
            if let Err(e) = ops::add_file(p, &mut s.browser.project_audio, path) {
                s.status = Some(trf("cannot import {}: {}", &[&path.display(), &e]));
            }
        }
        Request::Backup => ops::backup_to(p, s, path),
        Request::CopyConvert => ops::convert_to(p, s, path),
        Request::ImportInfo => ops::import_info(p, s, path),
        Request::ExportInfo => ops::export_info(p, s, path),
        Request::Reveal | Request::OpenExternal => open_selected(s, request),
    }
}

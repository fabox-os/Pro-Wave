use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use std::collections::BTreeSet;
use std::path::PathBuf;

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

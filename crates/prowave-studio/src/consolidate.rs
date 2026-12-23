//! File > Project Management > Consolidate… (Logic's "Copy files to project"): copies the
//! instruments, samples and impulse responses the project points to into the project, so the
//! project file holds everything. The project's recordings and imported audio are always saved
//! inside it. The copying runs on a thread; the project then points at the copies and is saved.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

const LABELS: &[&str] = &["Consolidate…"];

#[derive(Default)]
pub struct State {
    /// The dialog: which kinds of `KINDS` to copy.
    pub choice: Option<[bool; 4]>,
    pub job: Option<Receiver<Outcome>>,
}

impl State {
    pub fn is_open(&self) -> bool {
        self.choice.is_some() || self.job.is_some()
    }
}

/// What copying did: the new path of each asset copied, and what could not be.
pub struct Outcome {
    pub moved: HashMap<PathBuf, PathBuf>,
    pub files: usize,
    pub failed: Vec<String>,
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    // The copies only last in a saved project.
    enabled: |_, _, s| s.has_path && !s.file_menu.consolidate.is_open(),
    apply: |_, _, s| s.file_menu.consolidate.choice = Some([true; 4]),
    window: Some(WindowId::Consolidate),
    ..Feature::NONE
};

//! File > Project Management > Consolidate… (Logic's "Copy files to project"): copies the
//! instruments, samples and impulse responses the project points to into the project, so the
//! project file holds everything. The project's recordings and imported audio are always saved
//! inside it. The copying runs on a thread; the project then points at the copies and is saved.
use crate::file_commands::FileCmd;
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use crate::model::Project;
use crate::ViewState;
pub use prowave_document::consolidate::{copy_all, for_each_asset, outside_assets, Outcome, KINDS};
use prowave_document::project_assets::{AssetKind, ASSET_DIR};
use std::sync::mpsc::{self, Receiver, TryRecvError};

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

/// What a kind of file is called in the window.
pub fn kind_name(kind: AssetKind) -> &'static str {
    match kind {
        AssetKind::SoundFont => tr("SoundFonts"),
        AssetKind::Sampler => tr("Sampler instruments and their samples"),
        AssetKind::DrumSample => tr("Drum Machine and Deepwater samples"),
        AssetKind::ImpulseResponse => tr("Space Designer impulse responses"),
    }
}

/// Points the project at the copies, then saves it.
pub fn finish(p: &mut Project, s: &mut ViewState, outcome: Outcome) {
    for_each_asset(p, &mut |_, path| outcome.moved.get(path).cloned());
    p.song_rev = p.song_rev.wrapping_add(1);
    s.status = Some(if outcome.failed.is_empty() {
        trf("consolidated {} files into the project", &[&outcome.files])
    } else {
        trf("could not copy: {}", &[&outcome.failed.join(", ")])
    });
    s.file_cmd = Some(FileCmd::Save);
}

/// Copies the wanted kinds of file on a thread.
pub fn start(p: &mut Project, s: &mut ViewState, wanted: [bool; 4]) {
    let assets = outside_assets(p, wanted, &crate::project_io::media_root());
    let dir = crate::project_io::session_media_dir().join(ASSET_DIR);
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("prowave-consolidate".into())
        .spawn(move || {
            // The receiver is gone when the project was closed meanwhile.
            let _ = tx.send(copy_all(&assets, &dir));
        });
    match spawned {
        Ok(_) => s.file_menu.consolidate.job = Some(rx),
        Err(e) => s.status = Some(trf("could not copy: {}", &[&e])),
    }
}

/// Takes the copies once they are made. Returns whether the copying still goes on.
pub fn poll(p: &mut Project, s: &mut ViewState) -> bool {
    let Some(job) = &s.file_menu.consolidate.job else {
        return false;
    };
    match job.try_recv() {
        Ok(outcome) => {
            s.file_menu.consolidate.job = None;
            finish(p, s, outcome);
            false
        }
        Err(TryRecvError::Empty) => true,
        Err(TryRecvError::Disconnected) => {
            s.file_menu.consolidate.job = None;
            false
        }
    }
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    // The copies only last in a saved project.
    enabled: |_, _, s| s.has_path && !s.file_menu.consolidate.is_open(),
    apply: |_, _, s| s.file_menu.consolidate.choice = Some([true; 4]),
    window: Some(WindowId::Consolidate),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

//! Mix > Stem Splitter… (Logic Pro: Functions > Stem Splitter): splits the selected audio region
//! into Vocals, Drums, Bass and Other on new tracks of one folder stack, and mutes the region.
//! The separation is classic signal processing, not a trained model (`prowave_engine::stems`
//! says what that means); the window says so too. It runs on a worker thread.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
use crate::ViewState;
use prowave_engine::stems::Stem;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread::JoinHandle;

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled,
    apply,
    window: Some(WindowId::StemSplitter),
    ..Feature::NONE
};

const LABELS: &[&str] = &["Stem Splitter…"];

/// The Stem Splitter window.
pub struct StemSplitter {
    pub target: Option<Source>,
    /// Which stems to keep, in the order of [`Stem::ALL`].
    pub keep: [bool; 4],
    pub job: Option<Job>,
    pub error: Option<String>,
}

impl Default for StemSplitter {
    fn default() -> Self {
        Self {
            target: None,
            keep: [true; 4],
            job: None,
            error: None,
        }
    }
}

impl StemSplitter {
    pub fn is_open(&self) -> bool {
        self.target.is_some()
    }
}

/// The region being split, as it was when the window opened.
#[derive(Clone)]
pub struct Source {
    pub track: usize,
    pub region: usize,
    pub name: String,
    /// The audio file and the part of it the region plays.
    pub path: PathBuf,
    pub start_frame: u64,
    pub len_frames: Option<u64>,
    pub start_bar: f32,
    pub len_bars: f32,
    pub params: crate::model::RegionParams,
}

/// The stem files written, or `None` when the job was cancelled.
pub type Split = Result<Option<Vec<(Stem, PathBuf)>>, String>;

pub struct Job {
    pub handle: JoinHandle<Split>,
    pub cancel: Arc<AtomicBool>,
    /// Thousandths done.
    pub done: Arc<AtomicU32>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

/// The selected audio region.
fn selected(p: &Project, s: &ViewState) -> Option<Source> {
    let (t, r) = s.tracks.selected?;
    let region = p.tracks.get(t)?.regions.get(r)?;
    let audio = region.audio.as_ref()?;
    Some(Source {
        track: t,
        region: r,
        name: region.name.clone(),
        path: audio.file.path.clone(),
        start_frame: audio.start_frame,
        len_frames: audio.len_frames,
        start_bar: region.start_bar,
        len_bars: region.len_bars,
        params: region.params,
    })
}

pub fn enabled(_label: &str, p: &Project, s: &ViewState) -> bool {
    selected(p, s).is_some()
}

pub fn apply(_label: &str, p: &mut Project, s: &mut ViewState) {
    s.stems.job = None;
    s.stems.error = None;
    s.stems.target = selected(p, s);
}

//! Capstone (Mix > Capstone…): a song mastered so its loudness, frequency balance, peak level
//! and stereo width follow a reference track (Logic: the Mastering Assistant's idea of starting
//! from a sound you like). The work is `prowave_engine::capstone`, run on a background thread
//! with progress and Cancel.
//!
//! The window takes a target and a reference (audio files), the finish (limiter or not, the
//! ceiling, the file's depth), and shows what the match did: the loudness of the target, the
//! reference and the result, the true peak of the result, and the matching EQ it made (mid and
//! side). The result is written to a WAV file, or written and put on a new track.
//!
//! Not here yet: hearing the original and the result against each other at equal loudness,
//! and mastering the selected region or the whole project without a file first.
use prowave_engine::capstone::Ceiling;
use prowave_engine::capstone::Finish;
use prowave_engine::capstone::Matched;
use prowave_engine::capstone::Stereo;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::AtomicU8;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

/// The ceilings offered: the sample peak at the original's -0.016 dBFS, then true-peak ones.
pub const CEILINGS: [Option<f64>; 5] = [None, Some(-0.1), Some(-0.3), Some(-0.5), Some(-1.0)];

/// The finish and the file, as the window is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub limiter: bool,
    pub normalize: bool,
    /// Index into [`CEILINGS`].
    pub ceiling: usize,
    /// Index into [`DEPTHS`].
    pub depth: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            limiter: true,
            normalize: true,
            ceiling: 0,
            depth: 1,
        }
    }
}

impl Settings {
    pub fn finish(&self) -> Finish {
        Finish {
            limiter: self.limiter,
            normalize: self.normalize,
            ceiling: match CEILINGS[self.ceiling.min(CEILINGS.len() - 1)] {
                None => Ceiling::SamplePeak,
                Some(db) => Ceiling::TruePeak(db),
            },
        }
    }
}

/// Where a running job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Stage {
    Reading = 0,
    Matching = 1,
    Finishing = 2,
}

/// A match (or only its finish) running on its thread.
pub struct Job {
    pub progress: Arc<AtomicU32>,
    pub stage: Arc<AtomicU8>,
    pub cancel: Arc<AtomicBool>,
    pub rx: Receiver<Result<Outcome, String>>,
}

impl Job {
    pub fn fraction(&self) -> f32 {
        f32::from_bits(self.progress.load(Ordering::Relaxed))
    }

    pub fn stage(&self) -> Stage {
        match self.stage.load(Ordering::Relaxed) {
            0 => Stage::Reading,
            1 => Stage::Matching,
            _ => Stage::Finishing,
        }
    }
}

pub enum Outcome {
    /// A whole match.
    Matched(Box<Done>),
    /// A new finish of the match there is.
    Finished(Finished),
}

/// A finished result and what is measured on it.
pub struct Finished {
    pub result: Arc<Stereo>,
    pub lufs: Option<f64>,
    pub true_peak_db: f64,
}

/// A match that is done.
pub struct Done {
    pub matched: Arc<Matched>,
    pub target_lufs: Option<f64>,
    pub reference_lufs: Option<f64>,
    pub finished: Finished,
    /// The target file's name, for the result's.
    pub stem: String,
}

/// A file panel to open on the next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Target,
    Reference,
    Save { add: bool },
}

/// A file being written, and whether it then goes on a new track.
pub struct Saving {
    pub path: PathBuf,
    pub rx: Receiver<Result<(), String>>,
    pub add: bool,
}

/// The window's state.
#[derive(Default)]
pub struct Capstone {
    pub open: bool,
    pub target: Option<PathBuf>,
    pub reference: Option<PathBuf>,
    pub settings: Settings,
    pub pick: Option<Pick>,
    pub job: Option<Job>,
    pub done: Option<Done>,
    /// The last failure, shown until the next match.
    pub error: Option<String>,
    pub saving: Option<Saving>,
    /// What the last save did.
    pub note: Option<String>,
}

impl Capstone {
    pub fn busy(&self) -> bool {
        self.job.is_some() || self.saving.is_some()
    }
}

/// Opens or closes the window (the menu entry).
pub fn toggle(s: &mut crate::ViewState) {
    s.capstone.open = !s.capstone.open;
}

//! What is done with a movie beyond showing it: File > Movie > Import Audio from Movie,
//! Export Audio to Movie and Detect Cuts. Each runs ffmpeg on a thread of its own and hands its
//! result to the interface, which adds it to the song. Escape cancels.
use crate::i18n::tr;
use crate::movie_ffmpeg::Failure;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    ImportAudio,
    DetectCuts,
    Export,
}

impl Kind {
    pub fn progress(self) -> &'static str {
        match self {
            Kind::ImportAudio => tr("Importing the movie's sound… (Esc cancels)"),
            Kind::DetectCuts => tr("Detecting cuts… (Esc cancels)"),
            Kind::Export => tr("Exporting the audio to the movie… (Esc cancels)"),
        }
    }
}

pub enum Done {
    /// The extracted sound and the song time it starts at, in seconds.
    Audio(PathBuf, f64),
    /// Where the picture changes, in seconds of the movie.
    Cuts(Vec<f64>),
    Exported(PathBuf),
}

/// A job that is running. Dropping it stops it.
pub struct Job {
    pub kind: Kind,
    pub movie: String,
    pub result: Receiver<Result<Done, Failure>>,
    pub cancel: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

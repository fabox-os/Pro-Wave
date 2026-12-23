//! Window > Skimmer: cleans up the selected audio region (see `prowave_engine::skimmer`).
//!
//! Pick what to clean (DC offset, clicks, steady noise) and how hard, then **Clean Up**. The work
//! is done on a background thread: the region's file is read, cleaned and written as a new file
//! in the project's bounces folder (a file that is already there is never overwritten, because
//! Undo can still point at it), and the region is switched over to it when it is ready. The
//! original file is kept, and Undo brings it back. The region keeps its place, its length and
//! its parameters. A region made with Flex editing is refused: its sound comes from the edit.
use prowave_engine::skimmer::Report;
use prowave_engine::skimmer::Settings;
use prowave_engine::AudioFile;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

/// A cleaning that is running.
pub struct Job {
    /// The region it was started for, and the file that region had then.
    pub track: usize,
    pub region: usize,
    pub source: PathBuf,
    pub result: Receiver<Result<(AudioFile, Report), String>>,
}

#[derive(Default)]
pub struct Skimmer {
    pub open: bool,
    pub settings: Option<Settings>,
    pub job: Option<Job>,
}

/// Window > Skimmer.
pub fn toggle(k: &mut Skimmer) {
    k.open = !k.open;
}

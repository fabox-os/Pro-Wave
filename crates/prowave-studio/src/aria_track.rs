//! Aria tracks (Window > New Track > Voice): a sung line. A region of an Aria track holds notes,
//! as a software instrument's does, and words (one line of text, the words going to the notes
//! in time order); the voice, Cantor, sings them.
//!
//! The sound is made in the background and played as an audio region, like a Flex edit's: the
//! region keeps its notes, words and voice, and `region.audio` is the sound made for them.
//! Every change to the notes, the words, the voice or the tempo gives the region a new
//! fingerprint; once it has stopped changing for a moment the sound is made again, and until it
//! is ready the region plays what it played before. The sound is kept in a folder in the
//! configuration folder (it is not saved in the project: opening the project makes it again).
//!
//! The Aria window (Window > Aria) edits the words and the voice of the selected region.
use prowave_engine::AudioFile;
use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use web_time::Instant;

/// A sound being made.
pub struct Render {
    pub fingerprint: u64,
    pub result: Receiver<Result<AudioFile, String>>,
}

/// Aria's state in [`ViewState`].
#[derive(Default)]
pub struct AriaState {
    /// The Aria window (Window > Aria).
    pub open: bool,
    pub renders: Vec<Render>,
    /// Per region (track, region): the fingerprint last seen and since when.
    pub seen: HashMap<(usize, usize), (u64, Instant)>,
}

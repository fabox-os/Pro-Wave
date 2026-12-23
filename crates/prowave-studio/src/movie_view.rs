//! The movie on screen: the Video window (the picture at the playhead) and the Movie pane
//! (a filmstrip over the movie's length). Pictures come from [`crate::movie_decode`].
use crate::movie_decode::Decoder;
use crate::movie_decode::Frame;
use crate::movie_decode::Info;
use crate::movie_decode::Tools;
use crate::picture::Picture;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;

#[derive(Default)]
pub struct MovieState {
    /// The Video window is open.
    pub window: bool,
    pub raise: bool,
    /// File > Movie > Open Movie… was chosen.
    pub pick: bool,
    /// The programs, looked for when a movie is first shown.
    pub tools: Option<Option<Tools>>,
    pub loaded: Option<Loaded>,
    /// The Movie track among the global tracks is shown.
    pub track_shown: bool,
    /// Its pictures.
    pub strip: Option<crate::movie_track::Strip>,
    /// What a menu entry asked to be done with the movie.
    pub ask: Option<crate::movie_jobs::Kind>,
    pub job: Option<crate::movie_jobs::Job>,
}

impl MovieState {
    pub fn open_window(&mut self) {
        self.window = true;
        self.raise = true;
    }
}

/// What is known and shown of one movie file.
pub struct Loaded {
    pub path: PathBuf,
    /// Filled by the thread that asks ffprobe.
    pub info: Arc<OnceLock<Option<Info>>>,
    pub decoder: Option<Decoder>,
    pub picture: Option<Picture>,
    pub serial: u64,
    pub thumbs: Option<Thumbs>,
}

/// The filmstrip's pictures, made one after the other on a thread.
pub struct Thumbs {
    pub made: Arc<Mutex<Vec<Frame>>>,
    pub textures: Vec<(Picture, f64)>,
    pub stop: Arc<AtomicBool>,
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

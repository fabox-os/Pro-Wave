//! The movie on screen: the Video window (the picture at the playhead) and the Movie pane
//! (a filmstrip over the movie's length). Pictures come from [`crate::movie_decode`].
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::movie_decode;
use crate::movie_decode::Decoder;
use crate::movie_decode::Frame;
use crate::movie_decode::Info;
use crate::movie_decode::Tools;
use crate::picture::Picture;
use crate::waker::Waker;
use prowave_document::movie::MovieRef;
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

/// Why there is no picture.
pub enum Missing {
    NoMovie,
    NoFile,
    NoTools,
    Reading,
    Unreadable,
}

impl Missing {
    pub fn text(&self, movie: Option<&MovieRef>) -> String {
        match self {
            Missing::NoMovie => tr("The project has no movie.").into(),
            Missing::NoFile => trf(
                "The movie file is not there: {}",
                &[&movie.map_or("", |m| &m.path)],
            ),
            Missing::NoTools => tr(
                "Movies need the ffmpeg and ffprobe programs, which were not found. Install FFmpeg, then try again.",
            )
            .into(),
            Missing::Reading => tr("Reading the movie…").into(),
            Missing::Unreadable => tr("This movie file cannot be opened").into(),
        }
    }
}

/// Brings what is loaded up to date with the project's movie.
pub fn load(waker: &Waker, p: &Project, s: &mut MovieState) -> Result<Info, Missing> {
    let Some(movie) = &p.movie else {
        s.loaded = None;
        return Err(Missing::NoMovie);
    };
    let path = PathBuf::from(&movie.path);
    if s.loaded.as_ref().is_some_and(|l| l.path != path) {
        s.loaded = None;
    }
    let Some(tools) = s.tools.get_or_insert_with(Tools::find).clone() else {
        return Err(Missing::NoTools);
    };
    if !path.is_file() {
        s.loaded = None;
        return Err(Missing::NoFile);
    }
    let loaded = s.loaded.get_or_insert_with(|| {
        let info = Arc::new(OnceLock::new());
        let (theirs, waker) = (info.clone(), waker.clone());
        let (tools, path_) = (tools.clone(), path.clone());
        let _ = std::thread::Builder::new()
            .name("movie-probe".into())
            .spawn(move || {
                let _ = theirs.set(movie_decode::probe(&tools, &path_));
                waker.wake();
            });
        Loaded {
            path: path.clone(),
            info,
            decoder: None,
            picture: None,
            serial: 0,
            thumbs: None,
        }
    });
    match loaded.info.get() {
        None => Err(Missing::Reading),
        Some(None) => Err(Missing::Unreadable),
        Some(Some(info)) => Ok(*info),
    }
}

/// What another view needs to draw the movie, once it has been read.
pub fn ready(waker: &Waker, p: &Project, s: &mut MovieState) -> Option<(Info, Tools)> {
    let info = load(waker, p, s).ok()?;
    let tools = s.tools.as_ref()?.clone()?;
    Some((info, tools))
}

/// The movie file chosen in the Open Movie dialog: the status line says how it went, and what
/// was read of the movie before is forgotten.
pub fn picked(p: &mut Project, s: &mut crate::ViewState, path: &std::path::Path) {
    s.status = Some(prowave_document::movie::open(p, path));
    if p.movie.is_some() {
        s.movie.loaded = None;
        s.movie.tools = None;
    }
}

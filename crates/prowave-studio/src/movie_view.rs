//! The movie on screen: the Video window (the picture at the playhead) and the Movie pane
//! (a filmstrip over the movie's length). Pictures come from [`crate::movie_decode`].
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::movie_decode;
use crate::movie_decode::Decoder;
use crate::movie_decode::Frame;
use crate::movie_decode::Info;
use crate::movie_decode::Tools;
use crate::movie_decode::THUMB_BOX;
use crate::picture::Picture;
use crate::waker::Waker;
use prowave_document::movie::MovieRef;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;

/// The pictures of the Movie pane's filmstrip.
pub const THUMBS: usize = 12;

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

    /// Try Again: looks for ffmpeg and reads the movie anew.
    pub fn retry(&mut self) {
        self.tools = None;
        self.loaded = None;
    }

    /// Stops what decodes a movie that no view shows any more; `docked` says the Movie pane
    /// is there.
    pub fn let_go_unshown(&mut self, docked: bool) {
        if !self.window && !self.track_shown && !docked {
            self.loaded = None;
        }
    }

    /// Asks for the picture at movie time `at` and takes the newest one, `upload` turning it
    /// into one of the interface's.
    pub fn follow(
        &mut self,
        waker: &Waker,
        info: Info,
        at: f64,
        upload: impl FnOnce(&Frame) -> Picture,
    ) {
        let (Some(loaded), Some(Some(tools))) = (self.loaded.as_mut(), self.tools.as_ref()) else {
            return;
        };
        let decoder = loaded.decoder.get_or_insert_with(|| {
            let waker = waker.clone();
            Decoder::new(tools.clone(), loaded.path.clone(), info, move || {
                waker.wake()
            })
        });
        if (0.0..info.seconds).contains(&at) {
            decoder.want(at);
        }
        let (serial, frame) = decoder.frame();
        if let Some(frame) = frame.filter(|_| serial != loaded.serial) {
            loaded.serial = serial;
            loaded.picture = Some(upload(&frame));
        }
    }

    /// The filmstrip of the movie read, made from the first time it is asked for. The
    /// pictures made since the last look are turned into the interface's by `upload`.
    pub fn filmstrip(
        &mut self,
        waker: &Waker,
        info: Info,
        mut upload: impl FnMut(usize, &Frame) -> Picture,
    ) -> Option<&Thumbs> {
        let (Some(loaded), Some(Some(tools))) = (self.loaded.as_mut(), self.tools.as_ref()) else {
            return None;
        };
        let thumbs = loaded
            .thumbs
            .get_or_insert_with(|| Thumbs::start(waker, tools, &loaded.path, info));
        let made = thumbs.made.lock().unwrap_or_else(|e| e.into_inner());
        for frame in made.iter().skip(thumbs.textures.len()) {
            let picture = upload(thumbs.textures.len(), frame);
            thumbs.textures.push((picture, frame.seconds));
        }
        drop(made);
        Some(thumbs)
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

impl Thumbs {
    fn start(waker: &Waker, tools: &Tools, path: &std::path::Path, info: Info) -> Self {
        let made = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (theirs, stopped, waker) = (made.clone(), stop.clone(), waker.clone());
        let (tools, path) = (tools.clone(), path.to_path_buf());
        let _ = std::thread::Builder::new()
            .name("movie-thumbs".into())
            .spawn(move || {
                let size = info.fit(THUMB_BOX);
                for i in 0..THUMBS {
                    if stopped.load(Ordering::Relaxed) {
                        return;
                    }
                    let at = info.seconds * i as f64 / THUMBS as f64;
                    let Some(frame) = movie_decode::still(&tools, &path, at, size, info.play_fps())
                    else {
                        continue;
                    };
                    theirs.lock().unwrap_or_else(|e| e.into_inner()).push(frame);
                    waker.wake();
                }
            });
        Thumbs {
            made,
            textures: Vec::new(),
            stop,
        }
    }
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
    /// Whether "Try Again" can help.
    pub fn can_retry(&self) -> bool {
        matches!(self, Missing::NoTools | Missing::Unreadable)
    }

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

/// What [`load`] found, for a view that only draws: nothing is looked for or started.
pub fn status(p: &Project, s: &MovieState) -> Result<Info, Missing> {
    let movie = p.movie.as_ref().ok_or(Missing::NoMovie)?;
    if matches!(s.tools, Some(None)) {
        return Err(Missing::NoTools);
    }
    let path = std::path::Path::new(&movie.path);
    let Some(loaded) = s.loaded.as_ref().filter(|l| l.path == path) else {
        return Err(if path.is_file() {
            Missing::Reading
        } else {
            Missing::NoFile
        });
    };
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

/// The movie file chosen in the Open Movie dialog: the status line says how it went, what was
/// read of the movie before is forgotten and, as in Logic, the movie opens in its window.
pub fn picked(p: &mut Project, s: &mut crate::ViewState, path: &std::path::Path) {
    s.status = Some(prowave_document::movie::open(p, path));
    if p.movie.is_some() {
        s.movie.retry();
        s.movie.open_window();
    }
}

/// `hh:mm:ss:ff` of `seconds` at `fps`, with a minus sign before the movie starts.
pub fn timecode(seconds: f64, fps: f64) -> String {
    let sign = if seconds < 0.0 { "-" } else { "" };
    let per_second = (fps.round() as u64).max(1);
    let frames = (seconds.abs() * fps + 1e-6).floor() as u64;
    let secs = frames / per_second;
    format!(
        "{sign}{:02}:{:02}:{:02}:{:02}",
        secs / 3600,
        secs / 60 % 60,
        secs % 60,
        frames % per_second
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

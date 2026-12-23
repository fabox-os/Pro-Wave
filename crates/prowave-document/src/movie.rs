//! The movie of a project: which file it is and where it starts.
use crate::i18n::{tr, trf};
use crate::model::Project;
use prowave_project::MovieDoc;
use std::path::Path;

pub const MAX_PATH: usize = 4096;

/// A movie may start this long before or after the song.
pub const MAX_START: f64 = 24.0 * 3600.0;

/// The movie of a project.
#[derive(Clone, Debug, PartialEq)]
pub struct MovieRef {
    pub path: String,
    /// The time in the song, in seconds, at which the movie's first picture shows.
    pub start_secs: f64,
}

impl MovieRef {
    pub fn to_doc(&self) -> MovieDoc {
        MovieDoc {
            path: self.path.clone(),
            start_secs: self.start_secs,
        }
    }

    /// Reads a saved movie. A project file is untrusted: the path must name a file on this
    /// computer by its full path, not one on a network share.
    pub fn from_doc(doc: &MovieDoc) -> Option<Self> {
        let path = &doc.path;
        let share = path.starts_with("\\\\") || path.starts_with("//");
        if share || path.len() > MAX_PATH || !Path::new(path).is_absolute() {
            return None;
        }
        let start = if doc.start_secs.is_finite() {
            doc.start_secs.clamp(-MAX_START, MAX_START)
        } else {
            0.0
        };
        Some(Self {
            path: path.clone(),
            start_secs: start,
        })
    }
}

/// Where the movie is, in its own seconds, when the song is at the playhead.
pub fn movie_time(p: &Project, movie: &MovieRef) -> f64 {
    p.tempo_map().seconds_at(p.position_beats) - movie.start_secs
}

/// Moves the playhead to `seconds` of the movie.
pub fn seek(p: &mut Project, seconds: f64) {
    let Some(movie) = &p.movie else {
        return;
    };
    let song = (movie.start_secs + seconds).max(0.0);
    p.position_beats = p.tempo_map().beat_at(song).max(0.0);
}

/// The file name endings a movie is offered with.
pub const EXTENSIONS: [&str; 8] = ["mov", "mp4", "m4v", "avi", "mkv", "webm", "mpg", "mpeg"];

/// Makes `path` the movie of the project (there is one at most). Returns the message to show.
pub fn open(p: &mut Project, path: &Path) -> String {
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let doc = MovieDoc {
        path: full.to_string_lossy().into_owned(),
        start_secs: p.movie.as_ref().map_or(0.0, |m| m.start_secs),
    };
    match MovieRef::from_doc(&doc).filter(|_| full.is_file()) {
        Some(movie) => {
            p.movie = Some(movie);
            let name = full.file_name().unwrap_or_default().to_string_lossy();
            trf("Movie: {}", &[&name])
        }
        None => tr("This movie file cannot be opened").to_string(),
    }
}

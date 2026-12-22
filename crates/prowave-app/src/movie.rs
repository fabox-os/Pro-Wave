//! The project's movie, which follows the playhead: File > Movie (open, remove, take its
//! sound, mark its cuts, write the song into it), View > Show Movie (the filmstrip pane),
//! Window > Video and Track > Show Movie Track. The project keeps the movie's path and where in
//! the song it starts; the pictures are [`crate::movie_view`]'s and [`crate::movie_track`]'s.
use crate::editor_pane::{self, Pane};
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::model::Project;
use crate::movie_jobs::Kind;
use egui::{Key, KeyboardShortcut, Modifiers};
use prowave_project::MovieDoc;
use std::path::Path;

const LABELS: &[&str] = &[
    "Open Movie…",
    "Remove Movie",
    "Show Movie",
    "Video",
    "Show Movie Track",
    "Import Audio from Movie",
    "Export Audio to Movie…",
    "Detect Cuts",
];
const MAX_PATH: usize = 4096;
/// A movie may start this long before or after the song.
pub const MAX_START: f64 = 24.0 * 3600.0;

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: &["Show Movie", "Show Movie Track"],
    enabled: |label, p, s| match label {
        "Remove Movie" => p.movie.is_some(),
        "Import Audio from Movie" | "Export Audio to Movie…" | "Detect Cuts" => {
            p.movie.is_some() && s.movie.job.is_none()
        }
        _ => true,
    },
    checked: |label, _, s| match label {
        "Show Movie Track" => s.movie.track_shown,
        _ => editor_pane::docked(s, Pane::Movie),
    },
    apply: |label, p, s| match label {
        "Open Movie…" => s.movie.pick = true,
        "Remove Movie" => {
            p.movie = None;
            s.status = Some(tr("Movie removed from the project").into());
        }
        "Video" => s.movie.open_window(),
        "Show Movie Track" => s.movie.track_shown = !s.movie.track_shown,
        "Import Audio from Movie" => s.movie.ask = Some(Kind::ImportAudio),
        "Export Audio to Movie…" => s.movie.ask = Some(Kind::Export),
        "Detect Cuts" => s.movie.ask = Some(Kind::DetectCuts),
        _ => editor_pane::toggle(s, Pane::Movie),
    },
    // Logic's key command for Open Movie.
    shortcut: |label| {
        (label == "Open Movie…").then_some(KeyboardShortcut::new(
            Modifiers::COMMAND | Modifiers::ALT,
            Key::O,
        ))
    },
    show: crate::movie_view::show,
};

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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{Bottom, UiState};

    fn here(name: &str) -> String {
        std::env::temp_dir()
            .join(name)
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn the_entries_open_remove_and_show_the_movie() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.mov");
        std::fs::write(&file, b"x").unwrap();
        let mut p = Project::demo();
        let mut s = UiState::new();
        assert!(!crate::menus::enabled("Remove Movie", &p, &s));
        crate::menus::apply("Open Movie…", &mut p, &mut s);
        assert!(s.movie.pick, "the file dialog is asked for");
        assert_eq!(open(&mut p, &file), "Movie: a.mov");
        assert!(crate::menus::enabled("Remove Movie", &p, &s));
        crate::menus::apply("Remove Movie", &mut p, &mut s);
        assert!(p.movie.is_none());
        assert_eq!(open(&mut p, dir.path()), "This movie file cannot be opened");
        crate::menus::apply("Show Movie", &mut p, &mut s);
        assert!(s.bottom == Bottom::Pane(Pane::Movie));
        assert!(crate::menus::checked("Show Movie", &p, &s));
        crate::menus::apply("Video", &mut p, &mut s);
        assert!(s.movie.window);
    }

    #[test]
    fn the_movie_follows_the_playhead_and_moves_it() {
        let mut p = Project::demo();
        p.tempo = 120.0;
        p.movie = Some(MovieRef {
            path: here("m.mov"),
            start_secs: 1.0,
        });
        p.position_beats = 8.0;
        let movie = p.movie.clone().unwrap();
        assert!((movie_time(&p, &movie) - 3.0).abs() < 1e-6);
        seek(&mut p, 5.0);
        assert!((p.position_beats - 12.0).abs() < 1e-6);
    }

    #[test]
    fn a_saved_movie_is_checked() {
        let doc = |path: &str, start| MovieDoc {
            path: path.into(),
            start_secs: start,
        };
        let good = here("film.mp4");
        let movie = MovieRef::from_doc(&doc(&good, 2.5)).unwrap();
        assert_eq!(movie.to_doc(), doc(&good, 2.5));
        assert_eq!(
            MovieRef::from_doc(&doc(&good, f64::NAN))
                .unwrap()
                .start_secs,
            0.0
        );
        for bad in ["", "film.mp4", "//server/film.mp4", "\\\\server\\film.mp4"] {
            assert_eq!(MovieRef::from_doc(&doc(bad, 0.0)), None, "{bad:?}");
        }
        assert_eq!(
            MovieRef::from_doc(&doc(&here(&"a".repeat(9000)), 0.0)),
            None
        );
    }
}

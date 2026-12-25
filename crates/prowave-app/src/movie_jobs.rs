//! The interface of [`prowave_studio::movie_jobs`]: the file dialog of an export.
pub(crate) use prowave_studio::movie_jobs::*;

use crate::model::Project;
use crate::UiState;

/// Starts what a menu entry asked for; an export asks for its file first.
pub fn run_asked(p: &Project, s: &mut UiState) {
    let Some(kind) = s.movie.ask.take() else {
        return;
    };
    if kind != Kind::Export {
        start(p, s, kind, None);
    } else if let Some(path) = export_dialog(p).and_then(crate::file_commands::pick_spec) {
        export_to(p, s, path);
    }
}

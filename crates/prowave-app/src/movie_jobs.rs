//! The interface of [`prowave_studio::movie_jobs`]: the file dialog of an export.
pub(crate) use prowave_studio::movie_jobs::*;

use crate::i18n::tr;
use crate::model::Project;
use crate::UiState;
use std::path::Path;

/// Starts what a menu entry asked for; an export asks for its file first.
pub fn run_asked(p: &Project, s: &mut UiState) {
    let Some(kind) = s.movie.ask.take() else {
        return;
    };
    let mut out = None;
    if kind == Kind::Export {
        let Some(movie) = &p.movie else {
            return;
        };
        let (name, ending) = suggested(p, Path::new(&movie.path));
        out = rfd::FileDialog::new()
            .add_filter(tr("Movie"), &[ending.as_str()])
            .set_file_name(name)
            .save_file()
            .map(|path| match path.extension() {
                Some(_) => path,
                None => path.with_extension(&ending),
            });
        if out.is_none() {
            return;
        }
    }
    start(p, s, kind, out);
}

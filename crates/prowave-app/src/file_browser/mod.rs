//! The interface of [`prowave_studio::file_browser`].
pub(crate) use prowave_studio::file_browser::*;

mod files_pane;
mod loops_pane;
mod row;
use crate::waker::Waker;
use std::path::Path;

/// Width of the pane.
pub const WIDTH: f32 = 280.0;

fn home() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
}

/// The files of All Files that are not imported as tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Other {
    Movie,
    Patch,
    Project,
}

fn other_kind(path: &Path) -> Option<Other> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if ext == prowave_project::PATCH_EXTENSION {
        Some(Other::Patch)
    } else if ext == prowave_project::EXTENSION {
        Some(Other::Project)
    } else {
        // An .mp4 is listed as audio and imported as such; the other containers are movies.
        (ext != "mp4" && crate::movie::EXTENSIONS.contains(&ext.as_str())).then_some(Other::Movie)
    }
}

/// Opens a movie, patch or project file; `false` for any other, which is imported as usual.
pub fn open_other(
    p: &mut crate::model::Project,
    s: &mut crate::UiState,
    path: &Path,
    waker: &Waker,
) -> bool {
    match other_kind(path) {
        Some(Other::Movie) => s.status = Some(crate::movie::open(p, path)),
        Some(Other::Patch) => crate::library::load_patch_file(p, s, path, waker),
        Some(Other::Project) => {
            s.recent_pick = Some(path.to_path_buf());
            s.file_cmd = Some(crate::file_commands::FileCmd::OpenRecent);
        }
        None => return false,
    }
    true
}

pub fn show(ui: &mut egui::Ui, s: &mut crate::UiState) {
    match s.browser.open {
        Some(Tab::Loops) => loops_pane::show(ui, s),
        Some(Tab::Files) => files_pane::show(ui, s),
        None => {}
    }
}

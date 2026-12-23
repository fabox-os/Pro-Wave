//! The Loop Browser and the All Files browser (the two buttons at the right of the control bar).
//!
//! The Loop Browser (`loops_pane`) lists every loop in a folder of your choice, which it
//! remembers, and in the folders inside it; without one it shows Pro Wave's loops. All Files
//! (`files_pane`) walks the disk like the Finder. In both, a click plays a sound, a drag puts
//! a file on the Tracks area and a double-click adds it.
mod files_pane;
mod loops_pane;
mod row;
mod scan;

use crate::loops::preview::PreviewState;
use crate::waker::Waker;
use std::path::Path;

/// Width of the pane.
pub const WIDTH: f32 = 280.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Loops,
    Files,
}

#[derive(Default)]
pub struct BrowserView {
    /// The pane on show, if any.
    pub open: Option<Tab>,
    loops: loops_pane::LoopsPane,
    files: files_pane::FilesPane,
    /// Loops being matched to the project.
    pub jobs: Vec<crate::loops::Job>,
    /// The loops already in the song that are being matched again.
    pub follow: crate::loops::FollowState,
    /// The sound being prelistened.
    pub preview: PreviewState,
    pub(crate) project_audio: crate::project_audio::View,
}

impl BrowserView {
    /// A control bar button: opens its pane, or closes it when it is the one on show.
    pub fn toggle(&mut self, tab: Tab) {
        self.open = (self.open != Some(tab)).then_some(tab);
        self.loops.reset();
        self.files.reset();
        self.preview.stop();
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buttons_open_and_close_their_pane() {
        let mut v = BrowserView::default();
        v.toggle(Tab::Loops);
        assert_eq!(v.open, Some(Tab::Loops));
        v.toggle(Tab::Files);
        assert_eq!(v.open, Some(Tab::Files), "the other pane takes over");
        v.toggle(Tab::Files);
        assert_eq!(v.open, None);
    }

    #[test]
    fn closing_a_pane_stops_its_preview() {
        let mut v = BrowserView::default();
        v.toggle(Tab::Loops);
        v.preview.toggle(Path::new("a.caf"));
        v.toggle(Tab::Loops);
        assert!(!v.preview.is_on(Path::new("a.caf")));
    }
}

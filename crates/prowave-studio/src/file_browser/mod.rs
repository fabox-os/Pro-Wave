//! The Loop Browser and the All Files browser (the two buttons at the right of the control bar).
//!
//! The Loop Browser (`loops_pane`) lists every loop in a folder of your choice, which it
//! remembers, and in the folders inside it; without one it shows Pro Wave's loops. All Files
//! (`files_pane`) walks the disk like the Finder. In both, a click plays a sound, a drag puts
//! a file on the Tracks area and a double-click adds it.

pub mod files_pane;

pub mod loops_pane;

pub mod scan;
use crate::loops::preview::PreviewState;
#[cfg(test)]
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Loops,
    Files,
}

#[derive(Default)]
pub struct BrowserView {
    /// The pane on show, if any.
    pub open: Option<Tab>,
    pub loops: loops_pane::LoopsPane,
    pub files: files_pane::FilesPane,
    /// Loops being matched to the project.
    pub jobs: Vec<crate::loops::Job>,
    /// The loops already in the song that are being matched again.
    pub follow: crate::loops::FollowState,
    /// The sound being prelistened.
    pub preview: PreviewState,
    pub project_audio: crate::project_audio::View,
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

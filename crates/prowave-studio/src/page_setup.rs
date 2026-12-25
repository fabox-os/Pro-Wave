//! File > Page Setup…: the paper, orientation and margins File > Print lays the project out on.
//! They are saved with the project.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use prowave_document::page_setup::*;

const LABELS: &[&str] = &["Page Setup…"];

#[derive(Default)]
pub struct State {
    pub dialog: Option<PageSetup>,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.dialog.is_some()
    }
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, p, s| s.file_menu.page.dialog = Some(p.page),
    window: Some(WindowId::PageSetup),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

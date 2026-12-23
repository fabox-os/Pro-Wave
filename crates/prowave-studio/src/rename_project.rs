//! File > Project Management > Rename Project… (as in Logic): renames the project and, when it
//! has one, its file, in the folder it is in. Nothing is overwritten, and unsaved changes stay
//! unsaved.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
use crate::ViewState;

const LABELS: &[&str] = &["Rename Project…"];

#[derive(Default)]
pub struct State {
    pub window: Option<Naming>,
    /// The name to give the project, taken by `FileCmd::Rename`.
    pub pending: Option<String>,
}

pub struct Naming {
    pub name: String,
    pub error: Option<String>,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }
}

fn open(p: &mut Project, s: &mut ViewState) {
    s.file_menu.rename.window = Some(Naming {
        name: p.name.clone(),
        error: None,
    });
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, p, s| open(p, s),
    window: Some(WindowId::RenameProject),
    ..Feature::NONE
};

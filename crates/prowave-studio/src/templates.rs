//! File > Save as Template…: keeps the project, under a name, in the settings folder. The
//! Project Chooser (File > New from Template…) offers these beside the built-in templates, and
//! starting from one gives a new, untitled project.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
use crate::ViewState;
use std::path::Path;
use std::path::PathBuf;

const LABELS: &[&str] = &["Save as Template…"];

/// More templates than this are not listed.
const MAX_LISTED: usize = 200;

#[derive(Default)]
pub struct State {
    /// Where templates go instead of the settings folder (tests).
    pub dir: Option<PathBuf>,
    pub window: Option<Naming>,
}

pub struct Naming {
    pub name: String,
    pub error: Option<&'static str>,
    /// A template of that name exists: asking whether to replace it.
    pub asking: bool,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }
}

/// `<settings folder>/templates`.
pub fn default_dir() -> Option<PathBuf> {
    crate::recent_files::config_dir().map(|d| d.join("templates"))
}

/// The project files in `dir`, by name.
pub fn list_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e == prowave_project::EXTENSION)
                && p.is_file()
        })
        .take(MAX_LISTED)
        .collect();
    found.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    found
}

/// The saved templates.
pub fn list() -> Vec<PathBuf> {
    default_dir().map_or_else(Vec::new, |d| list_in(&d))
}

pub fn open(p: &mut Project, s: &mut ViewState) {
    s.file_menu.template.window = Some(Naming {
        name: p.name.clone(),
        error: None,
        asking: false,
    });
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, p, s| open(p, s),
    window: Some(WindowId::Templates),
    ..Feature::NONE
};

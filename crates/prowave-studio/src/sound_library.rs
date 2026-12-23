//! File > Open in Sound Library Manager: the sound content Pro Wave keeps on this computer (the
//! Hydrogen drum kits it installed and the saved project templates), with their sizes, to install,
//! show in the file manager or remove. Only what is in those folders can be removed.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use crate::ViewState;
use std::path::Path;
use std::path::PathBuf;

const LABELS: &[&str] = &["Open in Sound Library Manager"];

#[derive(Default)]
pub struct State {
    /// The folders listed instead of the settings folder's (tests): kits and templates.
    pub dirs: Option<[PathBuf; 2]>,
    pub window: Option<Library>,
}

pub struct Library {
    pub groups: [Group; 2],
    /// The item asked about before it is removed: (group, item).
    pub removing: Option<(usize, usize)>,
}

pub struct Group {
    pub dir: Option<PathBuf>,
    pub items: Vec<Item>,
}

pub struct Item {
    pub path: PathBuf,
    pub bytes: u64,
}

impl State {
    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }

    pub fn close(&mut self) {
        self.window = None;
    }
}

/// The size of a file, or of the files in a folder (links are not followed).
fn size_of(path: &Path) -> u64 {
    let Ok(meta) = path.symlink_metadata() else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let Ok(read) = std::fs::read_dir(path) else {
        return 0;
    };
    read.flatten().map(|e| size_of(&e.path())).sum()
}

/// What is installed in `dir`: the kit folders, or the template files.
fn scan(dir: Option<PathBuf>, folders: bool) -> Group {
    let mut items: Vec<Item> = dir
        .as_deref()
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.file_type()
                .is_ok_and(|t| if folders { t.is_dir() } else { t.is_file() })
        })
        .map(|e| Item {
            bytes: size_of(&e.path()),
            path: e.path(),
        })
        .collect();
    items.sort_by(|a, b| a.path.cmp(&b.path));
    Group { dir, items }
}

pub fn read(s: &ViewState) -> Library {
    let [kits, templates] = match &s.file_menu.library.dirs {
        Some([a, b]) => [Some(a.clone()), Some(b.clone())],
        None => [
            crate::hydrogen_archive::kits_dir(),
            crate::recent_files::config_dir().map(|d| d.join("templates")),
        ],
    };
    Library {
        groups: [scan(kits, true), scan(templates, false)],
        removing: None,
    }
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| s.file_menu.library.window = Some(read(s)),
    window: Some(WindowId::SoundLibrary),
    ..Feature::NONE
};

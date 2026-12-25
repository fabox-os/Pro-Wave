//! File > Open in Sound Library Manager: the sound content Pro Wave keeps on this computer (the
//! Hydrogen drum kits it installed and the saved project templates), with their sizes, to install,
//! show in the file manager or remove. Only what is in those folders can be removed.
use crate::i18n::{tr, trf};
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

/// The heading of group `group`.
pub fn title(group: usize) -> &'static str {
    match group {
        0 => tr("Drum Kits"),
        _ => tr("Project Templates"),
    }
}

/// What an item is called: its file name without the extension.
pub fn name_of(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// Removes `item`, if it is directly inside `dir`.
pub fn remove(dir: &Path, item: &Path) -> std::io::Result<()> {
    let same = |a: &Path, b: &Path| Ok::<_, std::io::Error>(a.canonicalize()? == b.canonicalize()?);
    let parent = item.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    if !same(parent, dir)? {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    if item.symlink_metadata()?.is_dir() {
        std::fs::remove_dir_all(item)
    } else {
        std::fs::remove_file(item)
    }
}

/// The question asked before the item chosen is removed.
pub fn removal_question(w: &Library) -> Option<String> {
    let (g, i) = w.removing?;
    let item = w.groups.get(g)?.items.get(i)?;
    Some(trf("Delete \"{}\"?", &[&name_of(&item.path)]))
}

/// Applies the answer to "remove this?".
pub fn answer_removal(s: &mut ViewState, remove_it: bool) {
    let Some(w) = s.file_menu.library.window.as_mut() else {
        return;
    };
    let Some((group, item)) = w.removing.take() else {
        return;
    };
    if !remove_it {
        return;
    }
    let target = w.groups.get(group).and_then(|g| {
        let item = g.items.get(item)?;
        Some((g.dir.clone()?, item.path.clone()))
    });
    let Some((dir, path)) = target else {
        return;
    };
    s.status = Some(match remove(&dir, &path) {
        Ok(()) => trf("removed {}", &[&name_of(&path)]),
        Err(e) => trf("could not delete: {}", &[&e]),
    });
    s.file_menu.library.window = Some(read(s));
}

/// The folder a drum kit is installed into.
pub fn kits_folder(s: &ViewState) -> Option<PathBuf> {
    s.file_menu
        .library
        .window
        .as_ref()
        .and_then(|w| w.groups[0].dir.clone())
}

/// What follows an installation: the error, if there was one, and the folders read again.
pub fn installed(s: &mut ViewState, done: Result<(), String>) {
    if let Err(e) = done {
        s.status = Some(e);
    }
    if s.file_menu.library.is_open() {
        s.file_menu.library.window = Some(read(s));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn nothing_outside_the_folder_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let kits = dir.path().join("kits");
        std::fs::create_dir_all(&kits).unwrap();
        let outside = dir.path().join("keep.txt");
        std::fs::write(&outside, b"x").unwrap();
        assert!(remove(&kits, &outside).is_err());
        assert!(remove(&kits, &kits.join("../keep.txt")).is_err());
        assert!(outside.exists());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod flow_tests;

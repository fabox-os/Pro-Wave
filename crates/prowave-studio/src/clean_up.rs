//! File > Project Management > Clean Up… (Logic's "Delete Unused Files"): lists the recordings,
//! bounces and other files of this run's media folder that no alternative of the project (nor
//! the clipboard) uses, and deletes the checked ones after asking. Nothing outside that folder
//! is ever touched: files imported from elsewhere stay where they are.
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
use crate::model::Region;
use crate::project_assets;
use crate::project_assets::AssetKind;
use crate::prompts::Reply;
use crate::undo::UndoCmd;
use crate::ViewState;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

const LABELS: &[&str] = &["Clean Up…"];

/// More files than this are not listed at once (run it again for the rest).
const MAX_LISTED: usize = 5000;

#[derive(Default)]
pub struct State {
    /// The folder cleaned instead of the run's media folder (tests).
    pub dir: Option<PathBuf>,
    pub window: Option<List>,
}

pub struct List {
    pub root: PathBuf,
    pub files: Vec<Unused>,
    /// Asking whether to delete the checked files.
    pub asking: bool,
}

pub struct Unused {
    pub path: PathBuf,
    pub bytes: u64,
    pub delete: bool,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }
}

/// What must be kept: files, and folders of instruments that bring their samples.
#[derive(Default)]
pub struct InUse {
    files: HashSet<PathBuf>,
    folders: Vec<PathBuf>,
}

impl InUse {
    fn add(&mut self, path: &Path) {
        if let Ok(path) = std::fs::canonicalize(path) {
            self.files.insert(path);
        }
    }

    fn add_regions<'a>(&mut self, regions: impl IntoIterator<Item = &'a Region>) {
        let audio = regions.into_iter().flat_map(|r| {
            let takes = r.folder.iter().flat_map(|f| &f.takes);
            r.audio.iter().chain(takes.filter_map(|t| t.audio.as_ref()))
        });
        for audio in audio {
            self.add(&audio.file.path);
            self.add(crate::flex_edit::recording_path(audio));
        }
    }

    pub fn keeps(&self, path: &Path) -> bool {
        self.files.contains(path) || self.folders.iter().any(|f| path.starts_with(f))
    }

    pub fn of(p: &Project, clipboard: &[Region]) -> Self {
        let mut used = Self::default();
        let (doc, media) = crate::project_io::to_doc(p);
        for m in &media {
            used.add(&m.source);
        }
        for (kind, path) in project_assets::paths(&doc) {
            used.add(&path);
            if kind == AssetKind::Sampler {
                if let Some(folder) = path.parent().and_then(|d| std::fs::canonicalize(d).ok()) {
                    used.folders.push(folder);
                }
            }
        }
        let others = p
            .alternatives
            .slots
            .iter()
            .filter_map(|s| s.stored.as_ref());
        for project in std::iter::once(p).chain(others.map(|o| &**o)) {
            used.add_regions(project.tracks.iter().flat_map(|t| &t.regions));
            let cells = project.tracks.iter().flat_map(|t| t.live.iter().flatten());
            used.add_regions(cells.map(|c| &c.region));
        }
        used.add_regions(clipboard);
        used
    }
}

/// The files below `root` (canonical) that nothing uses. Links are neither followed nor listed.
fn unused_in(root: &Path, used: &InUse) -> Vec<Unused> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(read) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in read.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() && !used.keeps(&path) && found.len() < MAX_LISTED {
                let bytes = entry.metadata().map_or(0, |m| m.len());
                found.push(Unused {
                    path,
                    bytes,
                    delete: true,
                });
            }
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

pub fn open(p: &mut Project, s: &mut ViewState) {
    let dir = s
        .file_menu
        .clean_up
        .dir
        .clone()
        .unwrap_or_else(crate::project_io::session_media_dir);
    let used = InUse::of(p, &s.region_clip);
    let list = std::fs::canonicalize(dir).ok().map(|root| {
        let files = unused_in(&root, &used);
        List {
            root,
            files,
            asking: false,
        }
    });
    match list.filter(|l| !l.files.is_empty()) {
        Some(list) => s.file_menu.clean_up.window = Some(list),
        None => s.status = Some(tr("Clean Up: there are no unused files.").into()),
    }
}

/// Deletes the checked files that are still unused and really are in `root`. Returns how many
/// went and the ones that could not be deleted.
pub fn delete(root: &Path, files: &[Unused], used: &InUse) -> (usize, Vec<String>) {
    let (mut gone, mut failed) = (0, Vec::new());
    for f in files.iter().filter(|f| f.delete) {
        let inside = f
            .path
            .parent()
            .and_then(|d| std::fs::canonicalize(d).ok())
            .is_some_and(|d| d.starts_with(root));
        let regular = f.path.symlink_metadata().is_ok_and(|m| m.is_file());
        if !inside || !regular || used.keeps(&f.path) {
            continue;
        }
        match std::fs::remove_file(&f.path) {
            Ok(()) => gone += 1,
            Err(e) => failed.push(format!("{}: {e}", f.path.display())),
        }
    }
    (gone, failed)
}

/// The answer to "Delete {} files?".
pub fn answer(p: &mut Project, s: &mut ViewState, reply: Reply) {
    let Some(mut list) = s.file_menu.clean_up.window.take() else {
        return;
    };
    if reply == Reply::Cancel {
        list.asking = false;
        s.file_menu.clean_up.window = Some(list);
        return;
    }
    let used = InUse::of(p, &s.region_clip);
    let (gone, failed) = delete(&list.root, &list.files, &used);
    // Undo could bring back regions whose files are gone.
    if gone > 0 {
        s.undo_cmd = Some(UndoCmd::Clear);
    }
    s.status = Some(if failed.is_empty() {
        trf("Clean Up: deleted {} files.", &[&gone])
    } else {
        trf("could not delete: {}", &[&failed.join(", ")])
    });
}

/// A file's size as the list says it.
pub fn size_text(bytes: u64) -> String {
    if bytes >= 1 << 20 {
        format!("{:.1} MB", bytes as f64 / f64::from(1 << 20))
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled: |_, p, s| !p.recording && !s.bouncing && !s.file_menu.rendering(),
    apply: |_, p, s| open(p, s),
    window: Some(WindowId::CleanUp),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

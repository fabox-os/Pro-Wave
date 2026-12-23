//! The interface of [`prowave_studio::clean_up`].
pub(crate) use prowave_studio::clean_up::*;

use crate::i18n::{tr, trf};
use crate::model::Project;
#[cfg(test)]
use crate::model::Region;
use crate::prompts::{self, Reply};
use crate::undo::UndoCmd;
use crate::UiState;
use std::path::Path;

/// Deletes the checked files that are still unused and really are in `root`. Returns how many
/// went and the ones that could not be deleted.
fn delete(root: &Path, files: &[Unused], used: &InUse) -> (usize, Vec<String>) {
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

fn answer(p: &mut Project, s: &mut UiState, reply: Reply) {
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

fn size_text(bytes: u64) -> String {
    if bytes >= 1 << 20 {
        format!("{:.1} MB", bytes as f64 / f64::from(1 << 20))
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(list) = s.file_menu.clean_up.window.as_mut() else {
        return;
    };
    let count = list.files.iter().filter(|f| f.delete).count();
    if list.asking {
        let question = trf("Delete {} files?", &[&count]);
        let detail = tr("This cannot be undone, and the undo history is cleared.");
        if let Some(reply) = prompts::confirm(ctx, "clean-up", &question, detail, tr("Delete")) {
            answer(p, s, reply);
        }
        return;
    }
    let (mut go, mut cancel) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("clean-up-list")).show(ctx, |ui| {
        ui.set_width(460.0);
        ui.heading(tr("Delete Unused Files"));
        ui.label(tr("These files are not used by the project:"));
        ui.add_space(6.0);
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for f in &mut list.files {
                    let name = f.path.strip_prefix(&list.root).unwrap_or(&f.path);
                    let text = format!("{}  ({})", name.display(), size_text(f.bytes));
                    ui.checkbox(&mut f.delete, text);
                }
            });
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            go = ui
                .add_enabled(count > 0, egui::Button::new(tr("Delete…")))
                .clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
    });
    if cancel || modal.should_close() {
        s.file_menu.clean_up.window = None;
    } else if go {
        list.asking = true;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::waker::Waker;

    fn wav(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        prowave_document::test_support::write_wav(path);
    }

    fn region(path: &Path) -> Region {
        let file = prowave_engine::AudioFile::open(path).unwrap();
        let audio = crate::import::audio_region(file, &Waker::default());
        Region::from_audio("take", 1.0, 1.0, audio)
    }

    fn listed(s: &UiState) -> Vec<String> {
        let list = s.file_menu.clean_up.window.as_ref().unwrap();
        list.files
            .iter()
            .map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn only_files_nothing_uses_are_listed_and_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let media = dir.path().join("media");
        for name in ["used.wav", "other.wav", "clip.wav", "old.wav", "older.wav"] {
            wav(&media.join("recordings").join(name));
        }
        let outside = dir.path().join("outside.wav");
        wav(&outside);
        let at = |name: &str| media.join("recordings").join(name);
        let mut p = Project::demo();
        p.tracks[0].regions.push(region(&at("other.wav")));
        assert!(crate::alternatives::create(&mut p, "B"));
        p.tracks[0].regions.clear();
        p.tracks[0].regions.push(region(&at("used.wav")));
        let mut s = UiState::new();
        s.region_clip = vec![region(&at("clip.wav"))];
        s.file_menu.clean_up.dir = Some(media.clone());

        crate::menus::apply("Clean Up…", &mut p, &mut s);
        assert_eq!(listed(&s), ["old.wav", "older.wav"]);
        // Unchecked files stay.
        s.file_menu.clean_up.window.as_mut().unwrap().files[1].delete = false;
        answer(&mut p, &mut s, Reply::Ok);
        assert!(!at("old.wav").exists() && at("older.wav").exists());
        assert!(at("used.wav").exists() && at("other.wav").exists() && at("clip.wav").exists());
        assert!(outside.exists());
        assert_eq!(s.undo_cmd, Some(UndoCmd::Clear));
    }

    #[cfg(unix)]
    #[test]
    fn links_out_of_the_folder_are_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let media = dir.path().join("media");
        std::fs::create_dir_all(&media).unwrap();
        let outside = dir.path().join("mine");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("keep.wav"), b"x").unwrap();
        std::os::unix::fs::symlink(&outside, media.join("folder")).unwrap();
        std::os::unix::fs::symlink(outside.join("keep.wav"), media.join("file.wav")).unwrap();
        let (mut p, mut s) = (Project::demo(), UiState::new());
        s.file_menu.clean_up.dir = Some(media);
        open(&mut p, &mut s);
        assert!(!s.file_menu.clean_up.is_open(), "nothing to clean");
        // Even a list made by hand does not reach outside.
        let root = std::fs::canonicalize(dir.path().join("media")).unwrap();
        let files = [Unused {
            path: root.join("folder/keep.wav"),
            bytes: 1,
            delete: true,
        }];
        assert_eq!(delete(&root, &files, &InUse::default()).0, 0);
        assert!(outside.join("keep.wav").exists());
    }

    #[test]
    fn the_window_asks_before_deleting() {
        let dir = tempfile::tempdir().unwrap();
        wav(&dir.path().join("loose.wav"));
        let (mut p, mut s) = (Project::demo(), UiState::new());
        s.file_menu.clean_up.dir = Some(dir.path().to_path_buf());
        open(&mut p, &mut s);
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
        s.file_menu.clean_up.window.as_mut().unwrap().asking = true;
        h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
        answer(&mut p, &mut s, Reply::Cancel);
        assert!(s.file_menu.clean_up.is_open());
        assert!(dir.path().join("loose.wav").exists());
    }
}

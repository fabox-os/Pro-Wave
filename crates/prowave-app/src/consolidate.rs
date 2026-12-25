//! The interface of [`prowave_studio::consolidate`].
pub(crate) use prowave_studio::consolidate::*;

use crate::i18n::tr;
use crate::model::Project;
use crate::UiState;

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    progress(ctx, p, s);
    let Some(mut wanted) = s.file_menu.consolidate.choice else {
        return;
    };
    let (mut go, mut cancel) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("consolidate")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading(tr("Consolidate"));
        ui.add_space(6.0);
        ui.label(tr("Copy these files into the project:"));
        ui.add_enabled(false, egui::Checkbox::new(&mut true, tr("Audio files")));
        for (kind, on) in KINDS.into_iter().zip(wanted.iter_mut()) {
            ui.checkbox(on, kind_name(kind));
        }
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            go = ui.button(tr("Consolidate")).clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
    });
    s.file_menu.consolidate.choice = Some(wanted);
    if cancel || modal.should_close() {
        s.file_menu.consolidate.choice = None;
    } else if go {
        s.file_menu.consolidate.choice = None;
        start(p, s, wanted);
    }
}

fn progress(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if poll(p, s) {
        egui::Modal::new(egui::Id::unique("consolidating")).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Copying files into the project…"));
            });
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::file_commands::FileCmd;
    use crate::model::{SamplerUse, SoundFontUse};
    use crate::sampler_load::SamplerSource;
    use crate::waker::Waker;
    use prowave_document::project_assets::ASSET_DIR;
    use std::path::{Path, PathBuf};

    fn instrument(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir.join("samples")).unwrap();
        prowave_document::test_support::write_wav(&dir.join("samples/a.wav"));
        let sfz = dir.join("Keys.sfz");
        std::fs::write(&sfz, "<region> sample=samples/a.wav\n").unwrap();
        sfz
    }

    #[test]
    fn the_entry_needs_a_saved_project() {
        let (mut p, mut s) = (Project::demo(), UiState::new());
        assert!(!crate::menus::enabled("Consolidate…", &p, &s));
        s.has_path = true;
        assert!(crate::menus::enabled("Consolidate…", &p, &s));
        crate::menus::apply("Consolidate…", &mut p, &mut s);
        assert!(s.file_menu.consolidate.is_open());
        let mut h = crate::ui_test::Harness::new(800.0, 600.0);
        h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
        assert!(s.file_menu.consolidate.is_open());
    }

    #[test]
    fn a_consolidated_project_opens_after_the_originals_are_gone() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("library");
        let sfz = instrument(&outside);
        let soundfont = outside.join("Strings.sf2");
        std::fs::write(&soundfont, b"not really a soundfont").unwrap();
        let mut p = Project::demo();
        p.tracks[0].sampler = Some(SamplerUse::new(SamplerSource::Sfz(sfz.clone())));
        assert!(prowave_document::alternatives::create(&mut p, "B"));
        p.tracks[1].soundfont = Some(SoundFontUse {
            path: soundfont.to_string_lossy().into_owned(),
            bank: 0,
            program: 0,
        });

        let root = crate::project_io::media_root();
        let mut s = UiState::new();
        let assets = outside_assets(&mut p, [true; 4], &root);
        assert_eq!(assets.len(), 2, "{assets:?}");
        let copies = dir.path().join("copies");
        // In the run's media folder, as `start` does it.
        let copies_in_media = crate::project_io::session_media_dir()
            .join(ASSET_DIR)
            .join(format!("test-{}", copies.as_os_str().len()));
        let outcome = copy_all(&assets, &copies_in_media);
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
        assert_eq!(outcome.files, 3);
        finish(&mut p, &mut s, outcome);
        assert_eq!(s.file_cmd, Some(FileCmd::Save));
        assert!(outside_assets(&mut p, [true; 4], &root).is_empty());

        let saved = crate::project_io::save_project(&p, &dir.path().join("Song")).unwrap();
        std::fs::remove_dir_all(&outside).unwrap();
        std::fs::remove_dir_all(&copies_in_media).unwrap();
        let waker = Waker::default();
        let (back, warnings) = crate::project_io::open_project(&saved, &waker).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let sampler = back.tracks[0].sampler.as_ref().unwrap();
        assert!(sampler.source.path().is_file());
        let zones = crate::sampler_load::build_zones(&sampler.source).unwrap();
        assert_eq!(zones.len(), 1, "the sample came along");
        let sf = &back.tracks[1].soundfont.as_ref().unwrap().path;
        assert_eq!(std::fs::read(sf).unwrap(), b"not really a soundfont");
    }

    #[test]
    fn unchecked_kinds_and_missing_files_are_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = Project::demo();
        p.tracks[0].soundfont = Some(SoundFontUse {
            path: dir.path().join("gone.sf2").to_string_lossy().into_owned(),
            bank: 0,
            program: 0,
        });
        let root = crate::project_io::media_root();
        assert!(outside_assets(&mut p, [false, true, true, true], &root).is_empty());
        let assets = outside_assets(&mut p, [true; 4], &root);
        let outcome = copy_all(&assets, &dir.path().join("to"));
        assert_eq!((outcome.files, outcome.failed.len()), (0, 1));
    }
}

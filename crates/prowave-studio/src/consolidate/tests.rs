use super::*;
use crate::file_commands::FileCmd;
use crate::model::{SamplerUse, SoundFontUse};
use crate::sampler_load::SamplerSource;
use crate::waker::Waker;
use crate::ViewState;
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
    let mut s = ViewState::new();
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

#[test]
fn the_entry_needs_a_saved_project() {
    let (mut p, mut s) = (Project::demo(), ViewState::new());
    assert!(!crate::menus::enabled("Consolidate…", &p, &s));
    s.has_path = true;
    assert!(crate::menus::enabled("Consolidate…", &p, &s));
    crate::menus::apply("Consolidate…", &mut p, &mut s);
    assert!(s.file_menu.consolidate.is_open());
    assert!(s.file_menu.consolidate.is_open());
}

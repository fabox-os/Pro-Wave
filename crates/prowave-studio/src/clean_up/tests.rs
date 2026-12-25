use super::*;
use crate::prompts::Reply;
use crate::waker::Waker;
use crate::ViewState;

fn wav(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    prowave_document::test_support::write_wav(path);
}

fn region(path: &Path) -> Region {
    let file = prowave_engine::AudioFile::open(path).unwrap();
    let audio = crate::import::audio_region(file, &Waker::default());
    Region::from_audio("take", 1.0, 1.0, audio)
}

fn listed(s: &ViewState) -> Vec<String> {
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
    assert!(prowave_document::alternatives::create(&mut p, "B"));
    p.tracks[0].regions.clear();
    p.tracks[0].regions.push(region(&at("used.wav")));
    let mut s = ViewState::new();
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
    let (mut p, mut s) = (Project::demo(), ViewState::new());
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
    let (mut p, mut s) = (Project::demo(), ViewState::new());
    s.file_menu.clean_up.dir = Some(dir.path().to_path_buf());
    open(&mut p, &mut s);
    s.file_menu.clean_up.window.as_mut().unwrap().asking = true;
    answer(&mut p, &mut s, Reply::Cancel);
    assert!(s.file_menu.clean_up.is_open());
    assert!(dir.path().join("loose.wav").exists());
}

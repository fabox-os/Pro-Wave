use crate::model::Project;
use crate::project_audio::ops::*;
use crate::waker::Waker;
use crate::ViewState;
use prowave_engine::AudioFile;
use std::path::PathBuf;

fn project() -> (Project, ViewState, PathBuf) {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("prowave-pool-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pcm: Vec<f32> = (0..16_000).map(|i| (i / 2) as f32 / 16_000.0).collect();
    for name in ["kick.wav", "extra.wav"] {
        prowave_engine::write_wav(&dir.join(name), &pcm, 8_000).unwrap();
    }
    let mut p = Project::empty();
    let mut s = ViewState::new();
    crate::import::import_audio(&mut p, &dir.join("kick.wav"), &Waker::default()).unwrap();
    add_file(&mut p, &mut s.browser.project_audio, &dir.join("extra.wav")).unwrap();
    (p, s, dir)
}

#[test]
fn unused_files_are_found_grouped_renamed_and_deleted() {
    let (mut p, mut s, _) = project();
    assert_eq!(files(&p).len(), 2);
    select_unused(&p, &mut s.browser.project_audio);
    assert_eq!(selected(&p, &s.browser.project_audio)[0].name, "extra.wav");
    create_group(&mut p, &mut s);
    rename(&mut p, &mut s, "Spare");
    let list = files(&p);
    assert_eq!((list[1].name.as_str(), list[1].group), ("Spare", 1));
    delete(&mut p, &mut s);
    assert_eq!(files(&p).len(), 1);
}

#[test]
fn optimizing_keeps_what_the_regions_play_and_the_original_stays() {
    let (mut p, mut s, dir) = project();
    let t = p.tracks.len() - 1;
    let a = p.tracks[t].regions[0].audio.as_mut().unwrap();
    (a.start_frame, a.len_frames) = (2_000, Some(1_000));
    select_step(&p, &mut s.browser.project_audio, true);
    optimize(&mut p, &mut s);
    let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
    assert_eq!((a.file.frames, a.part()), (1_000, (0, 1_000)));
    assert_eq!(AudioFile::open(dir.join("kick.wav")).unwrap().frames, 8_000);
}

#[test]
fn region_information_goes_out_and_comes_back_and_files_are_copied() {
    let (mut p, mut s, dir) = project();
    let info = dir.join("regions.json");
    // With nothing selected, every file.
    s.browser.project_audio.selected.clear();
    export_info(&p, &mut s, &info);
    let regions = |p: &Project| p.tracks.iter().map(|t| t.regions.len()).sum::<usize>();
    let before = regions(&p);
    import_info(&mut p, &mut s, &info);
    assert_eq!(regions(&p), before + 1);
    import_info(&mut p, &mut s, &dir.join("kick.wav"));
    assert_eq!(regions(&p), before + 1);
    backup_to(&p, &mut s, &dir.join("backup"));
    assert!(dir.join("backup/kick.wav").exists());
    convert_to(&mut p, &mut s, &dir.join("converted"));
    assert!(files(&p)
        .iter()
        .all(|f| f.path.starts_with(dir.join("converted"))));
}

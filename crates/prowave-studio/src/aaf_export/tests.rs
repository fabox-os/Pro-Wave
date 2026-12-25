use super::*;
use crate::model::AudioRegion;
use crate::ViewState;

#[test]
fn a_project_without_audio_cannot_be_exported() {
    let p = Project::demo();
    assert!(clips(&p, 48_000).is_empty());
    let s = ViewState::new();
    assert!(!(FEATURE.enabled)(LABELS[0], &p, &s));
}

fn audio_project() -> (Project, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mono = dir.path().join("mono.wav");
    prowave_engine::write_wav(&mono, &[0.25; 2 * 48_000], 48_000).unwrap();
    let mut p = Project::empty();
    p.tracks.clear();
    let track = p.add_track(TrackKind::Audio);
    let file = prowave_engine::AudioFile::open(&mono).unwrap();
    for start_bar in [1.0, 1.25] {
        let audio = AudioRegion::whole(file.clone(), Default::default());
        let mut r = Region::from_audio("take", start_bar, 0.5, audio);
        r.params.gain_db = -6.0;
        p.tracks[track].regions.push(r);
    }
    (p, dir)
}

#[test]
fn overlapping_regions_get_their_own_row_and_the_file_is_written() {
    let (p, dir) = audio_project();
    let found = clips(&p, 48_000);
    assert_eq!(found.iter().map(|c| c.lane).collect::<Vec<_>>(), [0, 1]);
    // Half a bar at 120 bpm is a second.
    assert_eq!((found[0].start, found[0].end), (0, 48_000));
    assert_eq!(found[1].start, 24_000);
    let mut p = p;
    let mut s = ViewState::new();
    crate::menus::apply("Project as AAF File…", &mut p, &mut s);
    assert!(s.file_menu.aaf.is_open());
    let path = dir.path().join("song.aaf");
    start(&p, &mut s, Options::default(), path.clone());
    let outcome = s.file_menu.aaf.job.take().unwrap().wait();
    assert!(outcome.unwrap().is_some());
    let bytes = std::fs::read(&path).unwrap();
    // Two clips of a second of 24-bit mono, and the description.
    assert!(bytes.len() > 2 * 48_000 * 3);
    assert_eq!(&bytes[..4], &[0xD0, 0xCF, 0x11, 0xE0]);
}

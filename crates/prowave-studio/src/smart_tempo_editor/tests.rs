use super::*;
use crate::model::Project;
use crate::waker::Waker;
use crate::ViewState;
use actions::{analyse_tracks, poll_tracks};

#[test]
fn the_tracks_chosen_are_heard_together() {
    let dir = tempfile::tempdir().unwrap();
    let waker = Waker::default();
    let mut p = Project::empty();
    let mut s = ViewState::new();
    for (name, times) in [("a.wav", 0.5), ("b.wav", 0.25)] {
        let wav = dir.path().join(name);
        let times: Vec<f64> = (1..20).map(|k| k as f64 * times).collect();
        crate::flex_edit::tests::write_clicks(&wav, &times, 10.0);
        crate::import::import_audio(&mut p, &wav, &waker).unwrap();
    }
    let first = p.tracks.len() - 2;
    s.tracks.tempo_editor.multitrack = true;
    s.tracks.tempo_editor.multi.excluded = vec![first + 1];
    analyse_tracks(&p, &mut s);
    let began = std::time::Instant::now();
    while s.tracks.tempo_editor.multi.job.is_some() {
        poll_tracks(&waker, &mut s);
        assert!(began.elapsed().as_secs() < 60);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let beats = &s.tracks.tempo_editor.multi.beats;
    let bpm = beats.tempo().unwrap_or(0.0);
    assert!((bpm - 120.0).abs() < 2.0, "only the first track: {bpm}");
    // Nothing chosen: said so.
    s.tracks.tempo_editor.multi.excluded = vec![first, first + 1];
    analyse_tracks(&p, &mut s);
    assert_eq!(
        s.status.as_deref(),
        Some("Smart Tempo: the project has no audio regions")
    );
}

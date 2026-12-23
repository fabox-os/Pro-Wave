//! A loop in the song keeps following it: through tempo and key changes, edits and saving.
use super::link::saved;
use super::place::{add, poll, Target};
use crate::model::{Project, TrackKind};
use crate::project_io;
use crate::waker::Waker;
use crate::UiState;

/// The project as it opens from what saving it now would write.
fn reopen(p: &Project) -> Project {
    let (doc, media) = project_io::to_doc(p);
    let resolve = |zip: &str| {
        media
            .iter()
            .find(|m| m.zip_path == zip)
            .map_or_else(|| zip.into(), |m| m.source.clone())
    };
    project_io::from_doc_by(&doc, &resolve, &Waker::default()).0
}

/// Runs frames until the loops have been placed and matched.
fn settle(p: &mut Project, s: &mut UiState) {
    let waker = Waker::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        poll(p, s, &waker, false);
        if s.browser.jobs.is_empty() && !s.browser.follow.busy() {
            // One more frame: a finished copy is swapped in on the next one.
            poll(p, s, &waker, false);
            if !s.browser.follow.busy() {
                return;
            }
        }
        assert!(std::time::Instant::now() < deadline, "not matched in time");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A song at 100 BPM in A minor with the loop `name` on an audio track at bar 1.
fn song(name: &str) -> (tempfile::TempDir, Project, UiState, usize) {
    let dir = tempfile::tempdir().unwrap();
    super::factory::write_all(dir.path()).unwrap();
    let mut p = Project::demo();
    p.tempo = 100.0;
    p.tempo_changes.clear();
    p.key = "Amin";
    let mut s = UiState::new();
    let track = p.add_track(TrackKind::Audio);
    let target = Target {
        track: Some(track),
        bar: 1.0,
    };
    add(&p, &mut s, &dir.path().join(format!("{name}.caf")), target);
    settle(&mut p, &mut s);
    (dir, p, s, track)
}

/// The seconds and the samples (left channel) of the first region of `track`.
fn heard(p: &Project, track: usize) -> (f64, Vec<f32>) {
    let a = p.tracks[track].regions[0].audio.as_ref().unwrap();
    let all = a.file.read_stereo().unwrap();
    let from = a.start_frame as usize;
    let frames = a
        .len_frames
        .map_or(all.len() / 2 - from, |len| len as usize);
    let left = (from..from + frames).map(|i| all[2 * i]).collect();
    (frames as f64 / f64::from(a.file.sample_rate), left)
}

/// The strongest frequency of the first note of Wave Bass 01, by zero crossings of its
/// low-passed start.
fn pitch(samples: &[f32], rate: f32) -> f32 {
    let (mut low, mut lower) = (0.0f32, 0.0f32);
    let filtered: Vec<f32> = samples[..(rate * 0.3) as usize]
        .iter()
        .map(|&x| {
            low += (x - low) * 0.02;
            lower += (low - lower) * 0.02;
            lower
        })
        .collect();
    let rises: Vec<usize> = (filtered.len() / 6..filtered.len())
        .filter(|&i| filtered[i - 1] < 0.0 && filtered[i] >= 0.0)
        .collect();
    let (first, last) = (rises[0], rises[rises.len() - 1]);
    rate * (rises.len() - 1) as f32 / (last - first) as f32
}

#[test]
fn a_loop_follows_a_new_tempo_without_a_change_of_pitch() {
    let (_dir, mut p, mut s, track) = song("Wave Bass 01");
    let rate = 44_100.0;
    let (seconds, before) = heard(&p, track);
    assert!(
        (seconds - 4.8).abs() < 0.01,
        "two bars at 100 BPM: {seconds}"
    );
    let note = pitch(&before, rate);
    assert!(
        (note - 55.0).abs() < 1.5,
        "the A the loop starts on: {note}"
    );
    for (bpm, want) in [(80.0, 6.0), (130.0, 8.0 * 60.0 / 130.0)] {
        p.tempo = bpm;
        let song_rev = p.song_rev;
        settle(&mut p, &mut s);
        let (seconds, samples) = heard(&p, track);
        assert!((seconds - want).abs() < 0.01, "{bpm} BPM: {seconds}");
        assert!((pitch(&samples, rate) - note).abs() < 1.5, "{bpm} BPM");
        assert!(p.song_rev > song_rev, "the engine is told");
        // A player without the link (the browser's) is given the copy that sounds here.
        let (_, media) = crate::project_io::to_doc(&super::as_played(&p));
        let copy = &p.tracks[track].regions[0].audio.as_ref().unwrap().file.path;
        assert!(media.iter().any(|m| &m.source == copy), "{bpm} BPM");
    }
    // Back at the tempo it was made in, it plays the loop itself.
    p.tempo = 100.0;
    settle(&mut p, &mut s);
    let a = p.tracks[track].regions[0].audio.as_ref().unwrap();
    assert_eq!(a.file.path, saved(a).0.path);
}

#[test]
fn a_loop_follows_the_project_key_and_the_region_transpose() {
    let (_dir, mut p, mut s, track) = song("Wave Bass 01");
    let rate = 44_100.0;
    let note = pitch(&heard(&p, track).1, rate);
    p.key = "Cmin";
    settle(&mut p, &mut s);
    let (seconds, up) = heard(&p, track);
    let semitones = 12.0 * (pitch(&up, rate) / note).log2();
    assert!((semitones - 3.0).abs() < 0.5, "{semitones}");
    assert!((seconds - 4.8).abs() < 0.01, "the length stays");
    p.tracks[track].regions[0].params.transpose = 2;
    settle(&mut p, &mut s);
    let semitones = 12.0 * (pitch(&heard(&p, track).1, rate) / note).log2();
    assert!((semitones - 5.0).abs() < 0.5, "{semitones}");
}

#[test]
fn a_trimmed_loop_keeps_the_same_part_of_the_music() {
    let (_dir, mut p, mut s, track) = song("Wave Bass 01");
    // Keep the second bar.
    let a = p.tracks[track].regions[0].audio.as_mut().unwrap();
    let rate = u64::from(a.file.sample_rate);
    (a.start_frame, a.len_frames) = (rate * 12 / 5, Some(rate * 12 / 5));
    let region = &mut p.tracks[track].regions[0];
    (region.start_bar, region.len_bars) = (2.0, 1.0);
    p.tempo = 80.0;
    settle(&mut p, &mut s);
    let a = p.tracks[track].regions[0].audio.as_ref().unwrap();
    let (seconds, _) = heard(&p, track);
    assert!((seconds - 3.0).abs() < 0.01, "one bar at 80 BPM: {seconds}");
    // Saved as the loop and its second bar, exactly.
    let (file, start, len) = saved(a);
    let own = u64::from(file.sample_rate);
    assert_eq!((start, len), (own * 12 / 5, Some(own * 12 / 5)));
}

#[test]
fn a_saved_project_keeps_the_loop_and_following_makes_no_edit() {
    let (_dir, mut p, mut s, track) = song("Wave Bass 01");
    let (doc, media) = project_io::to_doc(&p);
    let region = &doc.tracks[track].regions[0];
    let loop_doc = region.apple_loop.unwrap();
    assert_eq!(
        (loop_doc.beats.map(f64::round), loop_doc.key),
        (Some(8.0), Some(9))
    );
    assert!(loop_doc.minor && !loop_doc.percussive);
    assert!(region.audio.as_ref().unwrap().ends_with("Wave Bass 01.caf"));
    let embedded = &media
        .iter()
        .find(|m| Some(&m.zip_path) == region.audio.as_ref());
    assert!(embedded.is_some_and(|m| m.source.ends_with("Wave Bass 01.caf")));
    // A tempo change and its new copy change nothing in the region that is saved.
    p.tempo = 70.0;
    settle(&mut p, &mut s);
    assert_eq!(project_io::to_doc(&p).0.tracks[track].regions[0], *region);
    // Opened again, it is matched again.
    let mut opened = reopen(&p);
    let mut s2 = UiState::new();
    settle(&mut opened, &mut s2);
    let (seconds, _) = heard(&opened, track);
    assert!((seconds - 8.0 * 60.0 / 70.0).abs() < 0.01, "{seconds}");
}

#[test]
fn a_software_instrument_loop_follows_the_key_and_stays_editable() {
    let dir = tempfile::tempdir().unwrap();
    super::factory::write_all(dir.path()).unwrap();
    let mut p = Project::demo();
    p.key = "Amin";
    let mut s = UiState::new();
    let tracks = p.tracks.len();
    let target = Target {
        track: None,
        bar: 1.0,
    };
    add(&p, &mut s, &dir.path().join("Wave Bass 01.caf"), target);
    settle(&mut p, &mut s);
    assert_eq!(p.tracks[tracks].regions[0].params.loop_shift, 0);
    let saved_region = project_io::to_doc(&p).0.tracks[tracks].regions[0].clone();
    p.key = "Fmin";
    let song_rev = p.song_rev;
    settle(&mut p, &mut s);
    assert_eq!(p.tracks[tracks].regions[0].params.loop_shift, -4);
    assert!(p.song_rev > song_rev);
    assert_eq!(
        project_io::to_doc(&p).0.tracks[tracks].regions[0],
        saved_region
    );
    // Opened again, it is in the project key and can be edited as any MIDI region.
    let opened = reopen(&p);
    let region = &opened.tracks[tracks].regions[0];
    assert_eq!(region.params.loop_shift, -4);
    assert_eq!(region.notes, p.tracks[tracks].regions[0].notes);
}

#[test]
fn nothing_is_started_while_the_pointer_is_held() {
    let (_dir, mut p, mut s, _track) = song("Wave Beat 01");
    p.tempo = 90.0;
    let waker = Waker::default();
    super::follow::poll(&mut p, &mut s, &waker, true);
    assert!(!s.browser.follow.busy());
    super::follow::poll(&mut p, &mut s, &waker, false);
    assert!(s.browser.follow.busy());
}

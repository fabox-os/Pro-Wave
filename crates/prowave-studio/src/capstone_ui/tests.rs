
use super::*;

#[test]
fn the_ceilings_and_depths_are_what_the_engine_takes() {
    let mut s = Settings::default();
    assert_eq!(s.finish().ceiling, Ceiling::SamplePeak);
    s.ceiling = 3;
    assert_eq!(s.finish().ceiling, Ceiling::TruePeak(-0.5));
    // An index past the end is the last one, not a panic.
    s.ceiling = 99;
    assert_eq!(s.finish().ceiling, Ceiling::TruePeak(-1.0));
}

#[test]
fn readings_without_a_value_show_a_dash() {
    assert_eq!(db_text(None, "LUFS"), "–");
    assert_eq!(db_text(Some(f64::NEG_INFINITY), "LUFS"), "–");
    assert_eq!(db_text(Some(-9.04), "LUFS"), "-9.0 LUFS");
}

#[test]
fn a_job_reports_progress_and_cancels() {
    let job = spawn_job(
        "capstone-test",
        |set, _| {
            set(0.5);
            Err("cancelled".to_string())
        },
        Stage::Reading,
    )
    .unwrap();
    assert!(job.rx.recv().is_ok());
    assert_eq!(job.fraction(), 0.5);
    job.cancel.store(true, Ordering::Relaxed);
}

fn noise(seconds: usize, gain: f64, bright: bool) -> Stereo {
    let mut x = 12345u64;
    let mut lp = 0.0;
    let mut out = Vec::with_capacity(seconds * 44_100);
    for _ in 0..seconds * 44_100 {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let white = ((x >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0;
        lp += 0.2 * (white - lp);
        out.push(gain * if bright { white } else { lp * 2.0 });
    }
    Stereo {
        l: out.clone(),
        r: out,
    }
}

#[test]
fn a_match_runs_to_the_end_and_can_be_saved_onto_a_track() {
    let dir = tempfile::tempdir().unwrap();
    let (target, reference) = (dir.path().join("t.wav"), dir.path().join("r.wav"));
    cap::write_wav(&target, &noise(10, 0.05, false), 44_100, Depth::Float32).unwrap();
    cap::write_wav(&reference, &noise(10, 0.3, true), 44_100, Depth::Float32).unwrap();
    let waker = crate::waker::Waker::default();
    let mut p = Project::demo();
    let tracks = p.tracks.len();
    let mut c = Capstone::default();
    start_match(&mut c, target, reference);
    let begun = std::time::Instant::now();
    while c.done.is_none() && c.error.is_none() {
        assert!(begun.elapsed().as_secs() < 120, "the match did not end");
        poll(&mut c, &mut p, &waker);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(c.error, None);
    let done = c.done.as_ref().unwrap();
    // The quiet, dull target is brought up to the loud, bright reference.
    let (before, after, goal) = (
        done.target_lufs.unwrap(),
        done.finished.lufs.unwrap(),
        done.reference_lufs.unwrap(),
    );
    assert!(after > before + 6.0, "{before} -> {after}");
    // It lands much nearer the reference than it started (the limiter and the matching
    // EQ keep it from being exact on noise).
    assert!(
        (after - goal).abs() < (before - goal).abs() / 2.0,
        "{after} vs {goal}"
    );
    assert!(done.finished.true_peak_db < 0.5);
    // Saving it onto a track writes the file and adds the track.
    let out = dir.path().join("out.wav");
    start_save(&mut c, out.clone(), true);
    while c.saving.is_some() {
        poll(&mut c, &mut p, &waker);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(out.exists(), "{:?}", c.note);
    assert_eq!(p.tracks.len(), tracks + 1);
}

#[test]
fn a_target_that_is_too_short_is_refused_in_words() {
    let dir = tempfile::tempdir().unwrap();
    let (target, reference) = (dir.path().join("t.wav"), dir.path().join("r.wav"));
    let mut blip = noise(1, 0.1, true);
    blip.l.truncate(1000);
    blip.r.truncate(1000);
    cap::write_wav(&target, &blip, 44_100, Depth::Pcm16).unwrap();
    cap::write_wav(&reference, &noise(10, 0.3, true), 44_100, Depth::Pcm16).unwrap();
    let waker = crate::waker::Waker::default();
    let mut p = Project::demo();
    let mut c = Capstone::default();
    start_match(&mut c, target, reference);
    while c.job.is_some() {
        poll(&mut c, &mut p, &waker);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(c.error.as_deref(), Some("The target is too short"));
    assert!(c.done.is_none());
}

use super::*;
use crate::ViewState;
use std::time::{Duration, Instant};

#[test]
fn create_mastering_track_shows_the_master_with_a_neutral_chain_once() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    assert!(enabled("Create Mastering Track", &p, &s));
    apply("Create Mastering Track", &mut p, &mut s);
    assert!(p.show_master_track && has_chain(&p));
    assert_eq!(p.master_inserts.len(), 3);
    assert_eq!(p.master_inserts[2].params[0], 0.0, "no limiter gain yet");
    assert!(!enabled("Create Mastering Track", &p, &s));
}

#[test]
fn the_assistant_analyzes_the_song_and_apply_puts_it_on_the_stereo_out() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    p.master_inserts = vec![Insert::new(FxKind::Delay), Insert::new(FxKind::Limiter)];
    apply("Mastering", &mut p, &mut s);
    let m = &mut s.mastering;
    assert!(m.open);
    p.cycle = true;
    p.cycle_start = 0.0;
    p.cycle_end = 8.0;
    m.job = Some(start(&p, m).unwrap());
    let until = Instant::now() + Duration::from_secs(120);
    while m.job.is_some() && Instant::now() < until {
        collect(m);
        std::thread::sleep(Duration::from_millis(20));
    }
    let done = m.result.clone().unwrap().unwrap();
    let after = done.after.lufs.unwrap();
    assert!((after - DEFAULT_TARGET_LUFS).abs() < 1.5, "{after}");
    put_on_master(&mut p, &done.settings);
    let kinds: Vec<FxKind> = p.master_inserts.iter().map(|i| i.kind).collect();
    assert_eq!(
        kinds,
        [
            FxKind::Delay,
            FxKind::ChannelEq,
            FxKind::Compressor,
            FxKind::Limiter
        ]
    );
    assert_eq!(p.master_vol, done.settings.fader);
}

#[test]
fn an_empty_song_is_not_mastered() {
    let p = Project::empty();
    let m = Mastering::default();
    assert!(start(&p, &m).is_err());
}

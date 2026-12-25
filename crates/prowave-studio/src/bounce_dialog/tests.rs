const PROJECT: &str = "Project or Section…";
use super::*;
use crate::bounce::Bounce;
use crate::export_tracks::test_support::two_tracks;
use crate::ViewState;

fn run(mut p: Project, request: Request) -> PathBuf {
    let mut running = Bounce::start_as(
        None,
        &mut p,
        request.track,
        request.start_beat,
        request.end_beat,
        request.path,
        request.settings,
    )
    .unwrap();
    while running.advance(&p) {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    running.finish(None, &mut p, true).unwrap().unwrap().path
}

#[test]
fn a_bounce_is_written_at_the_rate_type_and_level_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let p = two_tracks();
    let window = Window {
        track: None,
        start_bar: 1.0,
        end_bar: 2.0,
        choices: Choices {
            output: Output {
                kind: FileKind::Aiff,
                resolution: Resolution::Int16,
                dither: Dither::Shaped,
                normalize: Normalize::On,
                split: false,
                bit_rate: 256,
                lossless: false,
            },
            rate: Some(44_100),
            realtime: false,
            tail: false,
        },
    };
    let path = run(p.clone(), request(&p, &window, dir.path().join("Song.aif")));
    let file = prowave_engine::AudioFile::open(&path).unwrap();
    // One bar at 120 bpm: 2 s.
    assert_eq!((file.sample_rate, file.frames), (44_100, 88_200));
    let peak = prowave_export::level::peak(&file.read_stereo().unwrap());
    assert!(peak > 0.999, "normalized: {peak}");
}

#[test]
fn the_audio_tail_keeps_the_release_after_the_range_and_nothing_new() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = two_tracks();
    // A second note that starts after the range: it must not be in the tail.
    let mut later = p.tracks[1].regions[0].clone();
    later.start_bar = 3.0;
    p.tracks[1].regions.push(later);
    p.tracks[0].regions[0].notes[0].len = 4.0;
    let mut window = Window {
        track: None,
        start_bar: 1.0,
        end_bar: 2.0,
        choices: Choices {
            rate: Some(44_100),
            realtime: false,
            tail: false,
            ..Choices::default()
        },
    };
    let frames = |path: &PathBuf| prowave_engine::AudioFile::open(path).unwrap().frames;
    let cut = run(p.clone(), request(&p, &window, dir.path().join("cut.wav")));
    window.choices.tail = true;
    let tail = run(p.clone(), request(&p, &window, dir.path().join("tail.wav")));
    assert_eq!(frames(&cut), 88_200);
    let extra = frames(&tail) - frames(&cut);
    assert!(extra > 100, "the release rings on: {extra}");
    assert!(
        extra < 44_100 * 2,
        "and the note at bar 3 is not there: {extra}"
    );
}

#[test]
fn the_window_opens_on_the_song_or_the_cycle_and_remembers_the_choices() {
    let mut p = two_tracks();
    let mut s = ViewState::new();
    crate::menus::apply(PROJECT, &mut p, &mut s);
    let w = s.file_menu.bounce.window.clone().unwrap();
    assert_eq!((w.track, w.start_bar, w.end_bar), (None, 1.0, 2.0));
    assert!(s.file_menu.bounce.is_open());

    p.cycle = true;
    p.cycle_start = 8.0;
    p.cycle_end = 16.0;
    s.file_menu.bounce.last = Some(Choices {
        tail: false,
        ..Choices::default()
    });
    crate::menus::apply(PROJECT, &mut p, &mut s);
    let w = s.file_menu.bounce.window.clone().unwrap();
    assert_eq!((w.start_bar, w.end_bar, w.choices.tail), (3.0, 5.0, false));

    p.selected_track = 1;
    crate::menus::apply(TRACK, &mut p, &mut s);
    let w = s.file_menu.bounce.window.clone().unwrap();
    assert_eq!((w.track, w.start_bar, w.end_bar), (Some(1), 1.0, 2.0));
}

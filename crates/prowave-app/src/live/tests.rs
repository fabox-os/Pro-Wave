use super::control::{Op, Queued, State};
use super::*;
use crate::model::Project;
use crate::model::{Note, RegionParams, TrackKind};
use crate::waker::Waker;
use crate::UiState;

/// A grid on the demo song at 120 BPM in 4/4: a four beat loop of notes on the first
/// instrument track, scenes 0 and 1.
fn grid() -> (Project, State, usize) {
    let mut p = Project::demo();
    p.tempo = 120.0;
    p.tempo_changes.clear();
    let t = p
        .tracks
        .iter()
        .position(|t| t.kind == TrackKind::Instrument)
        .unwrap();
    for scene in 0..2 {
        set_cell(&mut p, t, scene, Some(loop_of_notes(Mode::StartStop)));
    }
    p.position_beats = 0.0;
    p.playing = false;
    (p, State::default(), t)
}

fn loop_of_notes(mode: Mode) -> LiveCell {
    let note = |start: f32, pitch: u8| Note {
        start,
        len: 0.5,
        pitch,
        vel: 90,
        ..Default::default()
    };
    let mut region = Project::demo().tracks[0].regions[0].clone();
    region.name = "Loop".into();
    region.notes = vec![note(0.0, 60), note(1.0, 62), note(3.0, 65)];
    region.audio = None;
    region.params = RegionParams::default();
    LiveCell {
        region,
        mode,
        beats: 4.0,
    }
}

#[test]
fn quantize_start_finds_the_next_point_of_the_grid() {
    let (mut p, _, _) = grid();
    let next = |q: Quantize, beat| q.next(&p, beat);
    assert_eq!(next(Quantize::Bar, 0.0), 0.0);
    assert_eq!(next(Quantize::Bar, 0.1), 4.0);
    assert_eq!(next(Quantize::TwoBars, 4.1), 8.0);
    assert_eq!(next(Quantize::FourBars, 4.1), 16.0);
    assert_eq!(next(Quantize::Quarter, 2.2), 3.0);
    assert_eq!(next(Quantize::Sixteenth, 2.3), 2.5);
    assert_eq!(next(Quantize::Off, 2.3), 2.3);
    p.sig = (3, 4);
    assert_eq!(Quantize::Bar.next(&p, 3.5), 6.0);
}

#[test]
fn a_click_queues_the_cell_for_the_next_bar_and_starts_the_transport() {
    let (mut p, mut live, t) = grid();
    p.position_beats = 2.0;
    live.press(&mut p, t, 0);
    assert!(p.playing);
    assert_eq!(
        live.row(t).queued,
        Some(Queued::Start { scene: 0, at: 4.0 })
    );
    assert_eq!(
        live.ops,
        [Op::Launch {
            row: t,
            scene: 0,
            at: 4.0
        }]
    );
    // Before the bar nothing has changed, after it the cell plays.
    p.position_beats = 3.9;
    live.advance(&p);
    assert_eq!(live.row(t).playing, None);
    p.position_beats = 4.01;
    live.advance(&p);
    assert_eq!(live.row(t).playing, Some((0, 4.0)));
    // A second click stops it at the bar after.
    live.ops.clear();
    live.press(&mut p, t, 0);
    assert_eq!(live.ops, [Op::Stop { row: t, at: 8.0 }]);
}

#[test]
fn a_click_just_before_the_bar_takes_the_one_after() {
    let (mut p, mut live, t) = grid();
    p.playing = true;
    p.position_beats = 3.99;
    live.press(&mut p, t, 0);
    assert_eq!(
        live.ops,
        [Op::Launch {
            row: t,
            scene: 0,
            at: 8.0
        }]
    );
}

#[test]
fn the_play_modes_differ_in_what_clicks_and_releases_do() {
    let (mut p, mut live, t) = grid();
    let mut run = |mode: Mode, p: &mut Project| {
        set_cell(p, t, 0, Some(loop_of_notes(mode)));
        live = State::default();
        p.position_beats = 0.0;
        live.press(p, t, 0);
        live.advance(p);
        p.position_beats = 1.0;
        live.ops.clear();
        live.release(p);
        let after_release = live.ops.len();
        live.ops.clear();
        live.press(p, t, 0);
        (after_release, live.ops.clone(), live.row(t))
    };
    let at = 4.0;
    let launch = vec![Op::Launch {
        row: t,
        scene: 0,
        at,
    }];
    let (released, again, _) = run(Mode::StartStop, &mut p);
    assert_eq!((released, again), (0, vec![Op::Stop { row: t, at }]));
    let (released, again, _) = run(Mode::Retrigger, &mut p);
    assert_eq!((released, again), (0, launch.clone()));
    let (released, again, _) = run(Mode::Momentary, &mut p);
    assert_eq!((released, again), (1, launch.clone()), "stops when let go");
    let (_, _, row) = run(Mode::OneShot, &mut p);
    assert_eq!(row.queued, Some(Queued::Start { scene: 0, at }));
    // A loop played once is over after its four beats.
    p.position_beats = 4.0;
    live.advance(&p);
    p.position_beats = 8.1;
    live.advance(&p);
    assert_eq!(live.row(t).playing, None);
}

#[test]
fn a_scene_starts_its_cells_and_stops_the_other_rows() {
    let (mut p, mut live, t) = grid();
    let other = (0..p.tracks.len()).find(|&i| i != t).unwrap();
    set_cell(&mut p, other, 1, Some(loop_of_notes(Mode::StartStop)));
    live.start_scene(&mut p, 1);
    live.advance(&p);
    assert_eq!(live.row(t).playing, Some((1, 0.0)));
    assert_eq!(live.row(other).playing, Some((1, 0.0)));
    p.position_beats = 1.0;
    live.start_scene(&mut p, 0);
    p.position_beats = 4.0;
    live.advance(&p);
    assert_eq!(live.row(t).playing, Some((0, 4.0)));
    assert_eq!(live.row(other).playing, None, "no cell in scene 1 of it");
    live.back_to_tracks(&p);
    assert!(!live.owns_tracks() && !live.running());
    assert!(live.ops.contains(&Op::Release { row: t }));
}

#[test]
fn a_recorded_performance_replaces_what_the_track_had() {
    let (mut p, mut live, t) = grid();
    // The track's own region spans bars 1 to 12.
    p.tracks[t].regions.truncate(1);
    p.tracks[t].regions[0].start_bar = 1.0;
    p.tracks[t].regions[0].len_bars = 12.0;
    live.record(&p);
    // Turned on before anything plays: it waits.
    record::follow(&mut p, &mut live);
    assert!(live.recording());
    p.position_beats = 2.0;
    live.press(&mut p, t, 0);
    p.position_beats = 4.0;
    live.advance(&p);
    record::follow(&mut p, &mut live);
    // It plays two and a half passes and is stopped.
    p.position_beats = 14.0;
    live.stop(&p, t);
    p.position_beats = 16.0;
    live.advance(&p);
    record::follow(&mut p, &mut live);
    // Stopping the transport ends the take.
    p.playing = false;
    record::follow(&mut p, &mut live);
    assert!(!live.recording());
    let mut spans: Vec<(f32, f32, usize)> = p.tracks[t]
        .regions
        .iter()
        .map(|r| (r.start_bar, r.len_bars, r.notes.len()))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The old region before and after, and one region a pass from bar 2 to bar 5.
    assert_eq!(spans.len(), 5, "{spans:?}");
    assert_eq!((spans[0].0, spans[0].1), (1.0, 1.0));
    assert_eq!(&spans[1..4], [(2.0, 1.0, 3), (3.0, 1.0, 3), (4.0, 1.0, 3)]);
    assert_eq!((spans[4].0, spans[4].1), (5.0, 8.0));
}

#[test]
fn a_take_that_starts_inside_a_loop_keeps_its_place_in_it() {
    let (mut p, mut live, t) = grid();
    p.tracks[t].regions.clear();
    live.press(&mut p, t, 0);
    live.advance(&p);
    p.position_beats = 2.0;
    live.record(&p);
    p.position_beats = 6.0;
    assert!(live.end_record(&mut p));
    let notes: Vec<(f32, Vec<(f32, u8)>)> = p.tracks[t]
        .regions
        .iter()
        .map(|r| {
            let notes = r.notes.iter().map(|n| (n.start, n.pitch)).collect();
            (r.start_bar, notes)
        })
        .collect();
    // Beats 2 to 4 of the loop (its last note), then beats 0 to 2.
    assert_eq!(
        notes,
        [(1.5, vec![(1.0, 65)]), (2.0, vec![(0.0, 60), (1.0, 62)])]
    );
}

#[test]
fn cells_and_settings_are_saved_with_the_project() {
    let (mut p, _, t) = grid();
    set_cell(&mut p, t, 5, Some(loop_of_notes(Mode::OneShot)));
    p.live.quantize = Quantize::Quarter;
    p.live.scenes = 12;
    let (doc, _) = crate::project_io::to_doc(&p);
    let waker = Waker::default();
    let (back, warnings) = crate::project_io::from_doc(&doc, std::path::Path::new("."), &waker);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.live, p.live);
    let cell = cell(&back, t, 5).unwrap();
    assert_eq!(cell.mode, Mode::OneShot);
    assert_eq!(cell.beats, 4.0);
    assert_eq!(cell.region.notes.len(), 3);
    assert!(super::cell(&back, t, 2).is_none());
}

#[test]
fn a_cells_notes_are_what_the_track_would_play() {
    let (mut p, _, t) = grid();
    p.tracks[t].params.transpose = 12;
    let mut loop_cell = loop_of_notes(Mode::StartStop);
    loop_cell.region.params.velocity = 10;
    let notes = clips::notes(&p.tracks[t], &loop_cell, &[]);
    let heard: Vec<(f64, u8, u8)> = notes.iter().map(|n| (n.start, n.pitch, n.vel)).collect();
    assert_eq!(heard, [(0.0, 72, 100), (1.0, 74, 100), (3.0, 77, 100)]);
}

#[test]
fn an_audio_cell_is_read_cut_turned_and_recorded_from_its_place_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ramp.wav");
    // Two seconds (four beats) rising from 0 to 1.
    let frames = 96_000;
    let samples: Vec<f32> = (0..frames)
        .flat_map(|i| [i as f32 / frames as f32; 2])
        .collect();
    prowave_engine::write_wav(&path, &samples, 48_000).unwrap();
    let waker = Waker::default();
    let mut p = Project::demo();
    p.tempo = 120.0;
    p.tempo_changes.clear();
    p.position_beats = 0.0;
    p.playing = false;
    let t = p.add_track(TrackKind::Audio);
    let file = prowave_engine::AudioFile::open(&path).unwrap();
    let mut region = crate::import::region_at(&p, file, 1.0, "Ramp".into(), &waker);
    region.params.reverse = true;
    let loop_cell = LiveCell {
        region,
        mode: Mode::StartStop,
        beats: 4.0,
    };
    let key = clips::audio_key(&loop_cell).unwrap();
    let read = clips::read(&key).unwrap();
    assert_eq!(read.len(), frames);
    assert!(read[0][0] > 0.99 && read[frames - 1][0] < 0.01, "reversed");

    set_cell(&mut p, t, 0, Some(loop_cell));
    let mut live = State::default();
    live.press(&mut p, t, 0);
    live.advance(&p);
    live.record(&p);
    p.position_beats = 1.0;
    assert!(live.end_record(&mut p));
    let audio = p.tracks[t].regions[0].audio.as_ref().unwrap();
    // The first beat of the reversed loop is the last quarter of the file.
    assert_eq!(audio.part(), (72_000, 24_000));
}

#[test]
fn the_view_menu_entry_opens_the_window_and_it_draws() {
    let mut p = Project::demo();
    set_cell(&mut p, 0, 0, Some(loop_of_notes(Mode::StartStop)));
    let mut s = UiState::new();
    (FEATURE.apply)("Show Live Loops", &mut p, &mut s);
    assert!((FEATURE.checked)("Show Live Loops", &p, &s));
    let ctx = egui::Context::default();
    for _ in 0..3 {
        let mut out = ctx.run_ui(Default::default(), |ui| {
            crate::menu_features::draw(
                crate::menu_features::WindowId::LiveLoops,
                ui.ctx(),
                &mut p,
                &mut s,
            )
        });
        out.textures_delta.clear();
    }
    assert!(s.live.open);
}

/// The loudest sample of the next `seconds` of an engine with no sound card.
fn heard(engine: &mut prowave_engine::Engine, seconds: f32) -> f32 {
    let mut out = vec![0.0; (seconds * 48_000.0) as usize * 2];
    engine.render_offline(&mut out).unwrap();
    out.iter().fold(0.0, |m, s| m.max(s.abs()))
}

#[test]
fn what_is_clicked_is_heard_from_the_engine_until_the_cell_is_cleared() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tone.wav");
    let tone: Vec<f32> = (0..96_000)
        .flat_map(|i| [(i as f32 * 0.05).sin() * 0.5; 2])
        .collect();
    prowave_engine::write_wav(&path, &tone, 48_000).unwrap();
    let waker = Waker::default();
    let (mut p, _, notes) = grid();
    for t in &mut p.tracks {
        t.regions.clear();
    }
    p.metronome = false;
    p.count_in = false;
    let audio = p.add_track(TrackKind::Audio);
    let file = prowave_engine::AudioFile::open(&path).unwrap();
    let region = crate::import::region_at(&p, file, 1.0, "Tone".into(), &waker);
    let loop_cell = LiveCell {
        region,
        mode: Mode::StartStop,
        beats: 4.0,
    };
    set_cell(&mut p, audio, 0, Some(loop_cell));

    let engine = prowave_engine::Engine::offline(48_000).unwrap();
    let mut sync = crate::engine_sync::EngineSync::new(engine, &p);
    let mut s = UiState::new();
    for (row, scene) in [(notes, 0), (audio, 0)] {
        s.live.press(&mut p, row, scene);
        sync.sync(&mut p);
        // The audio is read on a thread: the click reaches the engine once it has it.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            drive(&mut p, &mut s, Some(&mut sync.engine));
            if s.live.ops.is_empty() || std::time::Instant::now() > deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(s.live.ops.is_empty());
        assert!(heard(&mut sync.engine, 0.5) > 0.01, "row {row}");
        // The cell is cleared: the row stops and goes back to its (empty) track.
        set_cell(&mut p, row, scene, None);
        drive(&mut p, &mut s, Some(&mut sync.engine));
        heard(&mut sync.engine, 3.0);
        assert!(heard(&mut sync.engine, 0.5) < 0.001, "row {row} silent");
        assert!(!s.live.owns_tracks());
    }
}

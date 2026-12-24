//! The Audio Track Editor, Flex Pitch, the Flex Editor window and the Smart Tempo editor as a
//! user drives them, and the egui tests of them under their names.

mod support;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{Entity, MouseButton, TestAppContext, VisualTestContext};
use prowave_document::import::import_audio;
use prowave_document::model::{AudioRegion, Project};
use prowave_document::waker::Waker;
use prowave_gpui::shell::{EditorCanvas, EditorPart as Part, EditorSurface as Surface, Shell};
use prowave_studio::crest::ROW_H;
use prowave_studio::crest::{pitch_now, shift_of, Grid};
use prowave_studio::editor_pane::Pane;
use prowave_studio::flex_edit::{self, tests::write_clicks};
use prowave_studio::Bottom;
use support::editors::{canvas_of, left, open_editors, right, session};
use support::piano::drag;
use support::{change, click, drawn, key, pass, read, undo_steps, UNDO};

const RATE: u32 = 44_100;

fn write(path: &Path, mono: impl Iterator<Item = f32>) {
    let stereo: Vec<f32> = mono.flat_map(|v| [v, v]).collect();
    prowave_engine::write_wav(path, &stereo, RATE).expect("written");
}

/// Short bursts at `times`, in a file of `secs`.
fn clicks(dir: &Path, name: &str, times: &[f64], secs: f64) -> PathBuf {
    let path = dir.join(name);
    write_clicks(&path, times, secs);
    path
}

/// Notes of 0.36 seconds with their harmonics at `(seconds, MIDI pitch)`.
fn sung(dir: &Path, notes: &[(f64, f64)]) -> PathBuf {
    let mut out = vec![0.0f32; RATE as usize * 3];
    for &(at, midi) in notes {
        let hz = 440.0 * 2f64.powf((midi - 69.0) / 12.0);
        let length = 0.36;
        for i in 0..(length * f64::from(RATE)) as usize {
            let t = i as f64 / f64::from(RATE);
            let phase = std::f64::consts::TAU * hz * t;
            let env = (t / 0.008).min(1.0) * ((length - t) / 0.03).clamp(0.0, 1.0);
            let v =
                (phase.sin() + 0.5 * (2.0 * phase).sin() + 0.25 * (3.0 * phase).sin()) * 0.3 * env;
            let k = (at * f64::from(RATE)) as usize + i;
            if let Some(x) = out.get_mut(k) {
                *x = v as f32;
            }
        }
    }
    let path = dir.join("sung.wav");
    write(&path, out.into_iter());
    path
}

/// A project at 120 BPM with the recordings on tracks of their own, playing from bar 2.
fn project(recordings: &[&Path]) -> Project {
    let mut p = Project::empty();
    p.tracks.clear();
    p.tempo = 120.0;
    for wav in recordings {
        import_audio(&mut p, wav, &Waker::default()).expect("imported");
        let t = p.tracks.len() - 1;
        p.tracks[t].regions[0].start_bar = 1.0;
    }
    p.selected_track = 0;
    p
}

/// The shell on the first recording of `p`, `bottom` in the lower pane.
fn open_on(
    cx: &mut TestAppContext,
    p: Project,
    bottom: Bottom,
) -> (Entity<Shell>, &mut VisualTestContext) {
    // Recordings are read and rendered on threads of their own, which wake the shell.
    cx.executor().allow_parking();
    let mut s = session(p);
    s.ui.tracks.select_only(0, 0);
    s.ui.bottom = bottom;
    open_editors(cx, s)
}

fn audio_editor(cx: &mut TestAppContext, p: Project) -> (Entity<Shell>, &mut VisualTestContext) {
    open_on(cx, p, Bottom::Pane(Pane::AudioEditor))
}

fn region(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> AudioRegion {
    read(shell, cx, |s| {
        s.project.tracks[0].regions[0]
            .audio
            .clone()
            .expect("an audio region")
    })
}

/// Lets the jobs that read and render recordings finish: they run on threads of their own.
fn settle(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    done: impl Fn(&Entity<Shell>, &mut VisualTestContext) -> bool,
) {
    let began = Instant::now();
    loop {
        pass(cx, 100);
        change(shell, cx, |_| {});
        if done(shell, cx) {
            break;
        }
        assert!(began.elapsed().as_secs() < 90, "never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn idle(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    settle(shell, cx, |shell, cx| {
        read(shell, cx, |s| !s.ui.flex.busy())
    });
}

fn pick(shell: &Entity<Shell>, cx: &mut VisualTestContext, id: &str) {
    shell.update_in(cx, |shell, window, cx| shell.pick(id, window, cx));
    cx.run_until_parked();
}

fn wave(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> EditorCanvas {
    canvas_of(shell, cx, Part::Wave, Surface::Dock)
}

/// The window position of `secs` of a file of `total`, the whole of it fitting the waveform.
fn at_secs(c: &EditorCanvas, secs: f64, total: f64, y: f32) -> gpui::Point<gpui::Pixels> {
    c.window((secs / total) as f32 * c.width, y)
}

#[gpui::test]
fn the_menu_entries_dock_and_open_the_editor(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let wav = clicks(dir.path(), "a.wav", &[0.53, 1.02, 1.47], 4.0);
    let (shell, cx) = open_on(cx, project(&[&wav]), Bottom::Mixer);
    pick(&shell, cx, "Show Audio Editor");
    assert!(read(&shell, cx, |s| {
        s.ui.bottom == Bottom::Pane(Pane::AudioEditor)
    }));
    assert!(drawn(cx, "audio-editor") && drawn(cx, "audio-bar"));
    pick(&shell, cx, "Audio Editor");
    assert!(read(&shell, cx, |s| s.ui.editors.audio));
    assert!(drawn(cx, "panel:audio-editor-window") && drawn(cx, "audio-window-editor"));
    for view in ["view-track", "view-time", "view-pitch"] {
        click(cx, &format!("audio-window-{view}"));
        idle(&shell, cx);
    }
    // Looking changes no sound.
    let a = region(&shell, cx);
    assert_eq!(a.file.path, wav);
    assert!(a.flex.as_ref().unwrap().is_neutral());
}

#[gpui::test]
fn an_editor_without_an_audio_region_says_why(cx: &mut TestAppContext) {
    let mut s = session(Project::empty());
    s.ui.bottom = Bottom::Pane(Pane::AudioEditor);
    let (_, cx) = open_editors(cx, s);
    assert!(drawn(cx, "editor-message"));
    assert!(!drawn(cx, "audio-bar"));
}

#[gpui::test]
fn dragging_a_trim_edge_in_the_waveform_trims(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let wav = clicks(dir.path(), "a.wav", &[0.53, 1.02, 1.47, 2.04], 4.0);
    let (shell, cx) = audio_editor(cx, project(&[&wav]));
    let c = wave(&shell, cx);
    let steps = undo_steps(&shell, cx);
    // The left edge is at the left of the canvas; drag it a quarter of the file to the right.
    let path = [c.window(3.0, 120.0), at_secs(&c, 1.0, 4.0, 120.0)];
    drag(cx, &path, MouseButton::Left);
    let a = region(&shell, cx);
    let at = a.start_frame as f64 / f64::from(a.file.sample_rate);
    assert!((0.7..1.3).contains(&at), "trimmed at {at}");
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    // Reset Trim takes it back to the whole recording.
    click(cx, "audio-reset-trim");
    assert!(!region(&shell, cx).plays_part());
}

#[gpui::test]
fn the_track_view_reverses_and_gains_the_region(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let wav = clicks(dir.path(), "a.wav", &[0.53, 1.02], 4.0);
    let (shell, cx) = audio_editor(cx, project(&[&wav]));
    click(cx, "audio-reverse");
    let reversed = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        read(shell, cx, |s| s.project.tracks[0].regions[0].params.reverse)
    };
    assert!(reversed(&shell, cx));
    support::drag_up(cx, "audio-gain", 40.0);
    let gain = read(&shell, cx, |s| {
        s.project.tracks[0].regions[0].params.gain_db
    });
    assert!(gain > 0.5, "{gain}");
    key(cx, UNDO);
    key(cx, UNDO);
    assert!(!reversed(&shell, cx));
}

fn markers(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    region(shell, cx).flex.map_or(0, |f| f.markers.len())
}

#[gpui::test]
fn transients_and_flex_markers_are_edited_by_hand(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let wav = clicks(dir.path(), "a.wav", &[0.53, 1.02, 1.47, 2.04], 4.0);
    let (shell, cx) = audio_editor(cx, project(&[&wav]));
    click(cx, "audio-edit-transients");
    // The recording is read on a thread: wait until its transients are known.
    settle(&shell, cx, |shell, cx| {
        let found = std::cell::Cell::new(0);
        change(shell, cx, |s| {
            let list = prowave_studio::audio_editor_wave::transients(
                &mut s.ui,
                &Waker::default(),
                &s.project,
                (0, 0),
            );
            found.set(list.len());
        });
        found.get() == 4
    });
    let c = wave(&shell, cx);
    left(cx, at_secs(&c, 3.0, 4.0, 90.0));
    let transients = region(&shell, cx).flex.unwrap().transients.unwrap();
    assert_eq!(transients.len(), 5);
    // A right click takes it away again.
    right(cx, at_secs(&c, 3.0, 4.0, 90.0));
    let transients = region(&shell, cx).flex.unwrap().transients.unwrap();
    assert_eq!(transients.len(), 4);
    click(cx, "audio-edit-transients");
    // In Flex Time a click low on the waveform adds a marker with anchors around it, and a
    // drag moves it.
    click(cx, "audio-view-time");
    idle(&shell, cx);
    let c = wave(&shell, cx);
    let low = c.height - 40.0;
    left(cx, at_secs(&c, 1.47, 4.0, low));
    idle(&shell, cx);
    assert_eq!(markers(&shell, cx), 3);
    let steps = undo_steps(&shell, cx);
    let path = [at_secs(&c, 1.47, 4.0, low), at_secs(&c, 1.7, 4.0, low)];
    drag(cx, &path, MouseButton::Left);
    idle(&shell, cx);
    let moved = region(&shell, cx).flex.unwrap().markers[1];
    assert!(moved.dst - moved.src > 0.15, "{moved:?}");
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    click(cx, "audio-reset-markers");
    idle(&shell, cx);
    assert_eq!(markers(&shell, cx), 0);
}

/// The notes heard in the first region, once they are known.
fn heard(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<prowave_engine::DetectedNote> {
    read(shell, cx, |s| {
        let a = flex_edit::audio_of(&s.project, 0, 0).expect("audio");
        match s.ui.crest.notes_of((0, 0), flex_edit::recording_path(a)) {
            Some(Ok(notes)) => notes.clone(),
            _ => Vec::new(),
        }
    })
}

/// Where the middle of the start of note `i` is on the pitch grid of `part`.
fn note_at(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    part: Part,
    i: usize,
) -> gpui::Point<gpui::Pixels> {
    let surface = if part == Part::Flex {
        Surface::Window
    } else {
        Surface::Dock
    };
    let c = canvas_of(shell, cx, part, surface);
    let notes = heard(shell, cx);
    let shifts = region(shell, cx).flex.map(|f| f.pitch).unwrap_or_default();
    let grid = Grid::new(&notes, &shifts, c.width - 12.0);
    let row = pitch_now(&shifts, &notes[i]).round() as i32;
    c.window(
        grid.x(notes[i].start) + 8.0,
        grid.row_bottom(row) - ROW_H / 2.0,
    )
}

fn shift(shell: &Entity<Shell>, cx: &mut VisualTestContext, i: usize) -> f32 {
    let note = heard(shell, cx)[i];
    let shifts = region(shell, cx).flex.map(|f| f.pitch).unwrap_or_default();
    shift_of(&shifts, &note)
}

const LINE: [(f64, f64); 3] = [(0.3, 60.0), (0.9, 64.0), (1.6, 62.0)];

fn flex_pitch(
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<Shell>, &mut VisualTestContext) {
    let dir = tempfile::tempdir().unwrap();
    let wav = sung(dir.path(), &LINE);
    let (shell, cx) = audio_editor(cx, project(&[&wav]));
    click(cx, "audio-view-pitch");
    idle(&shell, cx);
    change(&shell, cx, |_| {});
    assert_eq!(heard(&shell, cx).len(), 3);
    (dir, shell, cx)
}

#[gpui::test]
fn moving_a_note_makes_the_flex_edit_and_sets_its_pitch_move(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = flex_pitch(cx);
    let steps = undo_steps(&shell, cx);
    let from = note_at(&shell, cx, Part::Pitch, 0);
    let c = canvas_of(&shell, cx, Part::Pitch, Surface::Dock);
    let to = from - gpui::point(gpui::px(0.0), gpui::px(2.0 * ROW_H * c.point));
    drag(cx, &[from, to], MouseButton::Left);
    idle(&shell, cx);
    assert_eq!(shift(&shell, cx, 0), 2.0);
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    assert_eq!(
        read(&shell, cx, |s| s.ui.audio_editor.selected_note),
        Some(0)
    );
    // The note's settings are there to change, and Reset Note takes the move back.
    click(cx, "audio-reset-note");
    idle(&shell, cx);
    assert_eq!(shift(&shell, cx, 0), 0.0);
}

#[gpui::test]
fn stationary_pointer_does_not_keep_moving_the_note_after_grid_growth(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = flex_pitch(cx);
    let from = note_at(&shell, cx, Part::Pitch, 1);
    let c = canvas_of(&shell, cx, Part::Pitch, Surface::Dock);
    let to = from - gpui::point(gpui::px(0.0), gpui::px(5.0 * ROW_H * c.point));
    cx.simulate_mouse_move(from, None, gpui::Modifiers::none());
    cx.simulate_mouse_down(from, MouseButton::Left, gpui::Modifiers::none());
    // The settings of the pressed note push the grid down, and the grid grows with it.
    for _ in 0..3 {
        cx.simulate_mouse_move(to, MouseButton::Left, gpui::Modifiers::none());
    }
    cx.simulate_mouse_up(to, MouseButton::Left, gpui::Modifiers::none());
    idle(&shell, cx);
    assert_eq!(shift(&shell, cx, 1), 5.0);
}

#[gpui::test]
fn correct_pitch_and_reset_all_notes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    // Sharp and flat around C, E and D.
    let wav = sung(dir.path(), &[(0.3, 60.4), (0.9, 63.6), (1.6, 62.3)]);
    let (shell, cx) = audio_editor(cx, project(&[&wav]));
    click(cx, "audio-view-pitch");
    idle(&shell, cx);
    change(&shell, cx, |_| {});
    click(cx, "audio-correct");
    idle(&shell, cx);
    let edits = region(&shell, cx).flex.unwrap().pitch;
    assert!(!edits.is_empty());
    click(cx, "audio-reset-all");
    idle(&shell, cx);
    assert!(region(&shell, cx).flex.unwrap().pitch.is_empty());
}

#[gpui::test]
fn the_flex_editor_window_moves_a_note_and_a_right_click_resets_it(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let wav = sung(dir.path(), &LINE);
    let (shell, cx) = open_on(cx, project(&[&wav]), Bottom::Mixer);
    pick(&shell, cx, "Show Flex Editor");
    assert!(drawn(cx, "panel:flex-editor"));
    idle(&shell, cx);
    change(&shell, cx, |_| {});
    let from = note_at(&shell, cx, Part::Flex, 0);
    let c = canvas_of(&shell, cx, Part::Flex, Surface::Window);
    let to = from - gpui::point(gpui::px(0.0), gpui::px(2.0 * ROW_H * c.point));
    drag(cx, &[from, to], MouseButton::Left);
    idle(&shell, cx);
    assert_eq!(shift(&shell, cx, 0), 2.0);
    let at = note_at(&shell, cx, Part::Flex, 0);
    right(cx, at);
    idle(&shell, cx);
    assert_eq!(shift(&shell, cx, 0), 0.0);
}

#[gpui::test]
fn switching_regions_in_an_open_editor_requests_analysis_and_keeps_failure_terminal(
    cx: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().unwrap();
    let wav = sung(dir.path(), &LINE);
    let mut p = project(&[&wav]);
    let mut missing = p.tracks[0].regions[0].clone();
    let gone = dir.path().join("missing.wav");
    missing.audio.as_mut().unwrap().file.path = gone.clone();
    missing.start_bar = 4.0;
    p.tracks[0].regions.push(missing);
    let (shell, cx) = open_on(cx, p, Bottom::Mixer);
    pick(&shell, cx, "Show Flex Editor");
    change(&shell, cx, |s| s.ui.tracks.select_only(0, 1));
    idle(&shell, cx);
    let failed = read(&shell, cx, |s| {
        matches!(s.ui.crest.notes_of((0, 1), &gone), Some(Err(_)))
    });
    assert!(failed);
    change(&shell, cx, |_| {});
    assert!(
        read(&shell, cx, |s| !s.ui.flex.busy()),
        "the failed request was not restarted"
    );
}

#[gpui::test]
fn the_editor_works_on_the_selected_audio_region_only(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let wav = sung(dir.path(), &LINE);
    let (shell, cx) = open_on(cx, project(&[&wav]), Bottom::Mixer);
    let can = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        read(shell, cx, |s| {
            prowave_studio::menus::enabled("Show Flex Editor", &s.project, &s.ui)
        })
    };
    change(&shell, cx, |s| s.ui.tracks.selected = None);
    assert!(!can(&shell, cx), "nothing selected");
    change(&shell, cx, |s| s.ui.tracks.select_only(0, 0));
    assert!(can(&shell, cx));
}

#[gpui::test]
fn the_entries_follow_the_audio_region(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let wav = clicks(dir.path(), "a.wav", &[0.5, 1.0], 4.0);
    let mut p = project(&[&wav]);
    p.add_track(prowave_document::model::TrackKind::Instrument);
    let (shell, cx) = open_on(cx, p, Bottom::Mixer);
    pick(&shell, cx, "Show Smart Tempo");
    assert!(drawn(cx, "tempo-editor") && drawn(cx, "tempo-picture"));
    change(&shell, cx, |s| s.project.tracks[0].regions.clear());
    assert!(drawn(cx, "editor-message"));
}

/// Beats every half second, so 120 BPM.
fn beating(dir: &Path) -> PathBuf {
    let times: Vec<f64> = (0..20).map(|k| f64::from(k) * 0.5).collect();
    clicks(dir, "beat.wav", &times, 10.0)
}

fn beats(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<f64> {
    read(shell, cx, |s| {
        s.ui.tracks.tempo_editor.edited_beats().to_vec()
    })
}

fn tempo_editor(
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<Shell>, &mut VisualTestContext) {
    let dir = tempfile::tempdir().unwrap();
    let wav = beating(dir.path());
    let (shell, cx) = open_on(cx, project(&[&wav]), Bottom::Mixer);
    pick(&shell, cx, "Show Smart Tempo");
    settle(&shell, cx, |shell, cx| {
        read(shell, cx, |s| !s.ui.tracks.tempo_editor.waiting)
    });
    change(&shell, cx, |_| {});
    (dir, shell, cx)
}

#[gpui::test]
fn the_editor_opens_on_a_region_and_draws(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = tempo_editor(cx);
    assert!(beats(&shell, cx).len() > 10);
    assert!(drawn(cx, "tempo-picture"));
    let halved = beats(&shell, cx).len();
    click(cx, "tempo-half");
    assert!(beats(&shell, cx).len() < halved);
    click(cx, "tempo-twice");
    assert!(beats(&shell, cx).len() + 2 > halved);
    pick(&shell, cx, "Smart Tempo");
    assert!(drawn(cx, "panel:smart-tempo-window") && drawn(cx, "tempo-window-picture"));
    // The region goes away: the editor closes.
    change(&shell, cx, |s| s.project.tracks[0].regions.clear());
    assert!(read(&shell, cx, |s| s
        .ui
        .tracks
        .tempo_editor
        .target
        .is_none()));
}

#[gpui::test]
fn clicking_the_editor_adds_a_beat(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = tempo_editor(cx);
    let c = canvas_of(&shell, cx, Part::Tempo, Surface::Dock);
    let before = beats(&shell, cx).len();
    // Between two beats of the fifth second.
    let at = c.window((4.25 / 10.0) * c.width, 50.0);
    left(cx, at);
    assert_eq!(beats(&shell, cx).len(), before + 1);
    assert!(beats(&shell, cx).iter().any(|b| (b - 4.25).abs() < 0.05));
    right(cx, at);
    assert_eq!(beats(&shell, cx).len(), before);
}

#[gpui::test]
fn adapt_sets_the_project_tempo(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = tempo_editor(cx);
    change(&shell, cx, |s| s.project.tempo = 90.0);
    click(cx, "tempo-adapt");
    let bpm = read(&shell, cx, |s| s.project.tempo);
    assert!((bpm - 120.0).abs() < 2.0, "{bpm}");
    key(cx, UNDO);
    assert_eq!(read(&shell, cx, |s| s.project.tempo), 90.0);
}

#[gpui::test]
fn the_tracks_chosen_are_heard_together(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let a = beating(dir.path());
    let times: Vec<f64> = (1..40).map(|k| f64::from(k) * 0.25).collect();
    let b = clicks(dir.path(), "b.wav", &times, 10.0);
    let (shell, cx) = open_on(cx, project(&[&a, &b]), Bottom::Mixer);
    pick(&shell, cx, "Show Smart Tempo");
    click(cx, "tempo-multitrack");
    click(cx, "tempo-track-1");
    click(cx, "tempo-analyse");
    settle(&shell, cx, |shell, cx| {
        read(shell, cx, |s| s.ui.tracks.tempo_editor.multi.job.is_none())
    });
    let bpm = read(&shell, cx, |s| {
        s.ui.tracks.tempo_editor.multi.beats.tempo().unwrap_or(0.0)
    });
    assert!((bpm - 120.0).abs() < 2.0, "only the first track: {bpm}");
    // Nothing chosen: said so.
    click(cx, "tempo-track-0");
    click(cx, "tempo-analyse");
    assert_eq!(
        support::status(&shell, cx),
        "Smart Tempo: the project has no audio regions"
    );
}

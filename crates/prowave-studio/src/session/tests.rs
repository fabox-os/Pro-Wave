//! A session driven as an interface drives it: plain data in, no toolkit.
use super::*;
use crate::keys::dispatch::Press;
use crate::keys::{Key, Modifiers};
use crate::model::TrackKind;
use crate::musical_typing::KeyEdge;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A session on the demo song, without devices.
pub(crate) fn session() -> Session {
    Session::new(Project::demo(), env!("CARGO_PKG_VERSION"))
}

/// A waker that keeps the delays it was asked for.
fn waker() -> (Waker, Arc<Mutex<Vec<Duration>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = asked.clone();
    let waker = Waker::new(move |delay| {
        if let Ok(mut all) = kept.lock() {
            all.push(delay);
        }
    });
    (waker, asked)
}

fn tick(a: &mut Session, input: Input) -> Tick {
    a.tick(&Waker::default(), input)
}

fn idle(a: &mut Session) -> Tick {
    tick(a, Input::default())
}

fn pressing(key: Key, modifiers: Modifiers) -> Input {
    Input {
        keys: Presses {
            pressed: vec![Press::new(key, modifiers)],
            ..Presses::default()
        },
        ..Input::default()
    }
}

/// A tick in which a button is held down.
fn holding(a: &mut Session) {
    tick(
        a,
        Input {
            pointer_down: true,
            ..Input::default()
        },
    );
}

/// The interface saw a button let go.
fn release(a: &mut Session) {
    a.end_gesture();
    idle(a);
}

fn undo_once(a: &mut Session) {
    a.ui.undo_cmd = Some(crate::undo::UndoCmd::Undo);
    idle(a);
}

#[test]
fn an_idle_tick_asks_for_nothing() {
    let mut a = session();
    let at = a.project.position_beats;
    let (waker, asked) = waker();
    let done = a.tick(&waker, Input::default());
    assert_eq!(done.requests, Requests::default());
    assert!(done.keys.taken.is_empty());
    assert!(asked.lock().unwrap().is_empty());
    assert_eq!(a.project.position_beats, at);
}

#[test]
fn playing_without_a_device_moves_the_playhead_and_asks_to_be_woken() {
    let mut a = session();
    a.project.playing = true;
    let at = a.project.position_beats;
    let (waker, asked) = waker();
    let half_a_second = Input {
        dt: 0.5,
        ..Input::default()
    };
    a.tick(&waker, half_a_second);
    // 120 BPM: two beats a second.
    assert!((a.project.position_beats - at - 1.0).abs() < 1e-9);
    assert!(asked.lock().unwrap().contains(&redraw::moving_interval()));
}

#[test]
fn a_key_press_runs_its_command_and_is_reported_as_used() {
    let mut a = session();
    let done = tick(&mut a, pressing(Key::Space, Modifiers::NONE));
    assert!(a.project.playing);
    assert_eq!(done.keys.taken, [0]);

    let mut typing = pressing(Key::Space, Modifiers::NONE);
    typing.keys.in_text = true;
    let done = tick(&mut a, typing);
    assert!(done.keys.taken.is_empty() && a.project.playing);
}

#[test]
fn a_command_that_needs_the_interface_comes_back_as_a_request() {
    let mut a = session();
    let done = tick(&mut a, pressing(Key::S, Modifiers::COMMAND));
    assert_eq!(done.requests.file, Some(FileCmd::Save));
    assert_eq!(a.ui.file_cmd, None, "taken, not asked twice");

    a.ui.midi_cmd = Some(MidiCmd::Export);
    a.ui.import_cmd = Some(ImportCmd::Rex);
    (a.ui.export_xml_cmd, a.ui.import_audio_cmd) = (true, true);
    (a.ui.open_band_cmd, a.ui.update_check) = (true, true);
    let requests = idle(&mut a).requests;
    assert_eq!(
        requests,
        Requests {
            file: None,
            midi: Some(MidiCmd::Export),
            export_score: true,
            import: Some(ImportCmd::Rex),
            import_audio: true,
            open_band: true,
            check_updates: true,
        }
    );
    assert_eq!(idle(&mut a).requests, Requests::default());
}

#[test]
fn the_chooser_leaves_only_the_file_commands() {
    let mut a = session();
    a.ui.chooser = Some(crate::start_screen::Chooser::templates());
    a.ui.midi_cmd = Some(MidiCmd::Import);
    let done = tick(&mut a, pressing(Key::Space, Modifiers::NONE));
    assert!(done.keys.taken.is_empty() && !a.project.playing);
    assert_eq!(done.requests.midi, None, "waits for the chooser to close");
    let done = tick(&mut a, pressing(Key::S, Modifiers::COMMAND));
    assert_eq!(done.requests.file, Some(FileCmd::Save));
}

#[test]
fn a_key_command_entry_waiting_for_its_key_takes_the_tick() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = session();
    a.ui.key_commands.dir = Some(dir.path().to_path_buf());
    a.ui.key_commands.open = true;
    a.ui.key_commands.learn_next("Join");
    let done = tick(&mut a, pressing(Key::Space, Modifiers::ALT));
    assert_eq!(done.keys.taken, [0], "nothing else sees the key");
    assert!(!a.ui.key_commands.is_learning() && !a.project.playing);
    crate::keys::keymap::set_current(Default::default());
}

#[test]
fn dropped_files_are_imported_and_close_the_chooser() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("song.mid");
    crate::midi_file::export_path(&Project::demo(), None, &file).unwrap();
    let drop = || Input {
        dropped: vec![file.clone()],
        ..Input::default()
    };

    let mut a = session();
    let tracks = a.project.tracks.len();
    tick(&mut a, drop());
    let imported = a.project.tracks.len();
    assert!(imported > tracks);

    let mut a = session();
    a.ui.chooser = Some(crate::start_screen::Chooser::templates());
    tick(&mut a, drop());
    assert!(a.ui.chooser.is_none());
    assert_eq!(a.project.tracks.len(), imported);
}

#[test]
fn a_drag_is_one_undo_step_recorded_when_it_ends() {
    let mut a = session();
    let tempo = a.project.tempo;
    for step in 1..=40 {
        a.project.tempo = tempo + step as f32;
        holding(&mut a);
        assert!(!a.ui.can_undo, "not in the middle of a drag");
    }
    release(&mut a);
    assert!(a.ui.can_undo);
    assert_eq!(a.history.depths(), (1, 0));
    undo_once(&mut a);
    assert_eq!(a.project.tempo, tempo);
    assert!(a.ui.can_redo);
}

#[test]
fn an_edit_no_gesture_announced_is_recorded_after_the_quiet_ticks() {
    let mut a = session();
    a.project.tempo += 1.0;
    for _ in 1..QUIET_TICKS {
        idle(&mut a);
    }
    assert!(!a.ui.can_undo);
    idle(&mut a);
    assert!(a.ui.can_undo);
}

#[test]
fn a_gesture_that_ends_while_a_button_is_down_is_not_kept_for_later() {
    let mut a = session();
    a.project.tempo += 1.0;
    a.end_gesture();
    holding(&mut a);
    idle(&mut a);
    assert!(!a.ui.can_undo);
    release(&mut a);
    assert_eq!(a.history.depths(), (1, 0));
}

#[test]
fn a_key_command_ends_a_gesture_and_undo_clears_the_selection() {
    let mut a = session();
    let track = a.project.selected_track;
    tick(&mut a, pressing(Key::M, Modifiers::NONE));
    assert!(a.project.tracks[track].mute);
    assert_eq!(a.history.depths(), (1, 0), "recorded in the same tick");

    a.ui.tracks.select_only(0, 0);
    let (waker, asked) = waker();
    a.tick(&waker, pressing(Key::Z, Modifiers::COMMAND));
    assert!(!a.project.tracks[track].mute);
    assert_eq!(a.ui.tracks.selected, None);
    assert!(asked.lock().unwrap().contains(&Duration::ZERO));
}

#[test]
fn a_take_is_one_undo_step() {
    let mut a = session();
    let track = a.project.add_track(TrackKind::Instrument);
    a.project.selected_track = track;
    a.history.reset(&a.project);
    a.ui.typing.open = true;
    let key = |pressed| Typed {
        edges: vec![KeyEdge {
            key: Key::A,
            pressed,
            repeat: false,
            modified: false,
        }],
        held: if pressed { vec![Key::A] } else { Vec::new() },
        in_text: false,
    };
    let moment = |typed| Input {
        dt: 0.5,
        typed,
        ..Input::default()
    };

    a.project.playing = true;
    tick(&mut a, moment(Typed::default()));
    a.project.recording = true;
    a.end_gesture();
    tick(&mut a, moment(Typed::default()));
    assert!(a.ui.rec.active());
    // Past the quiet ticks, with gestures ending: nothing is recorded during the take.
    a.end_gesture();
    tick(&mut a, moment(key(true)));
    for _ in 0..QUIET_TICKS {
        a.end_gesture();
        tick(
            &mut a,
            Input {
                typed: Typed {
                    held: vec![Key::A],
                    ..Typed::default()
                },
                ..moment(Typed::default())
            },
        );
    }
    tick(&mut a, moment(key(false)));
    let steps = a.history.depths().0;
    a.project.recording = false;
    a.end_gesture();
    tick(&mut a, moment(Typed::default()));
    assert!(!a.ui.rec.active());
    assert_eq!(a.history.depths().0, steps + 1, "the whole take at once");
    let notes = &a.project.tracks[track].regions[0].notes;
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].pitch, 60);
    undo_once(&mut a);
    assert!(a.project.tracks[track].regions.is_empty());
}

#[test]
fn a_tick_with_an_engine_syncs_it_and_spreads_group_changes() {
    let mut a = session();
    let group = a.project.add_group("Band").unwrap();
    assert!(a.project.assign_group(0, Some(group)) && a.project.assign_group(1, Some(group)));
    let engine = prowave_engine::Engine::offline(48_000).unwrap();
    a.sync = Some(EngineSync::new(engine, &a.project));
    idle(&mut a);
    a.project.tracks[0].mute = true;
    idle(&mut a);
    assert!(a.project.tracks[1].mute);
}

#[test]
fn notes_played_without_a_device_are_not_left_queued() {
    let mut a = session();
    a.ui.audition
        .push(crate::piano_roll::Audition::Off { pitch: 60 });
    idle(&mut a);
    assert!(a.ui.audition.is_empty());
}

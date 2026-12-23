//! What particular key commands do, beyond changing something.
use super::command::{commands, Action};
use super::memory::Nudge;
use crate::model::{Note, Project, TrackKind};
use crate::waker::Waker;
use crate::ViewState;

fn run(id: &str, p: &mut Project, s: &mut ViewState) {
    let c = commands().iter().find(|c| c.id == id).expect(id);
    match c.action {
        Action::Run(f) => f(p, s),
        Action::Arg(f, n) => f(p, s, n),
        Action::Menu | Action::Editor => panic!("{id} is not run by the list"),
    }
}

/// An empty project with one instrument track and a region of two notes at bar 1, selected.
fn song() -> (Project, ViewState, usize) {
    let mut p = Project::empty();
    let t = p.add_track(TrackKind::Instrument);
    let r = p.add_midi_region(t, 1.0, 2.0).unwrap();
    let note = |start, pitch| Note {
        start,
        len: 1.0,
        pitch,
        vel: 80,
        ..Note::default()
    };
    p.tracks[t].regions[r].notes = vec![note(0.0, 60), note(1.0, 64)];
    p.selected_track = t;
    let mut s = ViewState::new();
    s.chooser = None;
    s.tracks.select_only(t, r);
    (p, s, t)
}

fn start_beats(p: &Project, t: usize) -> f64 {
    p.region_start_beats(&p.tracks[t].regions[0])
}

#[test]
fn nudging_moves_by_the_chosen_value() {
    let (mut p, mut s, t) = song();
    run("region.nudge_right", &mut p, &mut s);
    assert!((start_beats(&p, t) - 1.0).abs() < 1e-3, "a beat by default");
    s.key_commands.memory.nudge = Nudge::Bar;
    run("region.nudge_right", &mut p, &mut s);
    assert!((start_beats(&p, t) - 5.0).abs() < 1e-3);
    run("nudge.value_tick", &mut p, &mut s);
    assert_eq!(s.key_commands.memory.nudge, Nudge::Tick);
}

#[test]
fn step_input_writes_a_chord_then_moves_on() {
    let (mut p, mut s, t) = song();
    p.position_beats = 4.0;
    s.key_commands.memory.step_input.value = 4;
    run("step.chord", &mut p, &mut s);
    run("step.c", &mut p, &mut s);
    run("step.e", &mut p, &mut s);
    assert_eq!(p.position_beats, 4.0, "the chord stays under the playhead");
    run("step.chord", &mut p, &mut s);
    assert_eq!(p.position_beats, 5.0);
    run("step.sharp", &mut p, &mut s);
    run("step.f", &mut p, &mut s);
    run("step.g", &mut p, &mut s);
    let notes: Vec<(f32, u8)> = p.tracks[t].regions[0]
        .notes
        .iter()
        .filter(|n| n.start >= 4.0)
        .map(|n| (n.start, n.pitch))
        .collect();
    assert_eq!(notes, [(4.0, 60), (4.0, 64), (5.0, 66), (6.0, 67)]);
}

#[test]
fn step_input_grows_the_region_and_delete_takes_the_note_back() {
    let (mut p, mut s, t) = song();
    p.position_beats = 7.5;
    s.key_commands.memory.step_input.value = 4;
    run("step.c", &mut p, &mut s);
    assert_eq!(p.tracks[t].regions.len(), 1);
    assert_eq!(p.tracks[t].regions[0].len_bars, 3.0);
    let count = p.tracks[t].regions[0].notes.len();
    run("step.delete", &mut p, &mut s);
    assert_eq!(p.tracks[t].regions[0].notes.len(), count - 1);
    assert_eq!(p.position_beats, 7.5);
}

#[test]
fn a_screenset_keeps_its_windows_and_a_locked_one_returns_to_them() {
    let (mut p, mut s, _) = song();
    s.show_mixer = false;
    run("screenset.recall_2", &mut p, &mut s);
    s.show_mixer = true;
    run("screenset.recall_1", &mut p, &mut s);
    assert!(!s.show_mixer, "screenset 1 had no mixer");
    run("screenset.recall_2", &mut p, &mut s);
    assert!(s.show_mixer);
    run("screenset.lock", &mut p, &mut s);
    s.show_mixer = false;
    run("screenset.recall_1", &mut p, &mut s);
    run("screenset.recall_2", &mut p, &mut s);
    assert!(s.show_mixer, "a locked screenset keeps its layout");
}

#[test]
fn chords_transpose_around_the_octave() {
    let (mut p, mut s, _) = song();
    p.chords
        .push(crate::chords::Chord::parse("B/D#", 0.0, 4.0).unwrap());
    run("global.chord_up", &mut p, &mut s);
    assert_eq!((p.chords[0].root, p.chords[0].bass), (0, Some(4)));
    run("global.chord_down", &mut p, &mut s);
    assert_eq!((p.chords[0].root, p.chords[0].bass), (11, Some(3)));
}

#[test]
fn search_and_signature_windows_apply_what_is_typed() {
    use super::naming::{apply, Naming, What};
    let (mut p, mut s, t) = song();
    let other = p.add_track(TrackKind::Audio);
    p.tracks[other].name = "Lead Vocal".into();
    p.selected_track = t;
    let typed = |what, text: &str| Naming {
        what,
        text: text.into(),
    };
    apply(&mut p, &mut s, &typed(What::FindTrack, "vocal"));
    assert_eq!(p.selected_track, other);
    apply(&mut p, &mut s, &typed(What::Signature(3), "7/8"));
    assert_eq!(p.signature_of_bar(2), (7, 8));
    assert_eq!(p.signature_of_bar(1), (4, 4));
    for bad in ["7", "0/4", "4/5", "x/y", "100/4"] {
        apply(&mut p, &mut s, &typed(What::Signature(5), bad));
    }
    assert_eq!(p.signature_of_bar(4), (7, 8), "nonsense changes nothing");
}

#[test]
fn a_region_start_trims_back_to_the_transient_before_it() {
    let dir = std::env::temp_dir().join(format!("prowave-trim-{}.wav", std::process::id()));
    crate::flex_edit::tests::write_clicks(&dir, &[0.5, 1.5, 2.5], 4.0);
    let mut p = Project::empty();
    p.tempo = 120.0;
    crate::import::import_audio(&mut p, &dir, &Waker::default()).unwrap();
    let mut s = ViewState::new();
    s.chooser = None;
    let t = p.tracks.len() - 1;
    let region = &mut p.tracks[t].regions[0];
    region.start_bar = 2.0;
    region.len_bars = 0.5;
    let audio = region.audio.as_mut().unwrap();
    // The piece from 1 s to 2 s of the recording.
    (audio.start_frame, audio.len_frames) = (44_100, Some(44_100));
    s.tracks.select_only(t, 0);
    let before = start_beats(&p, t);
    run("region.start_previous_transient", &mut p, &mut s);
    // Half a second earlier: the click at 0.5 s, one beat before the old start.
    assert!(
        (before - start_beats(&p, t) - 1.0).abs() < 0.05,
        "{before} {}",
        start_beats(&p, t)
    );
    std::fs::remove_file(dir).ok();
}

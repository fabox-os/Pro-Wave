//! The global tracks through GPUI's test context: what the egui app's tests of them do, with
//! the pointer on the real window, and each gesture one undo step.

mod support;

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    point, px, Entity, Modifiers, MouseButton, Pixels, Point, Task, TestAppContext,
    VisualTestContext,
};
use prowave_document::i18n::tr;
use prowave_document::model::{Project, TrackKind};
use prowave_document::movie;
use prowave_document::waker::Waker;
use prowave_gpui::shell::{PickFile, Shell};
use prowave_studio::global_tracks::{self, FIRST};
use prowave_studio::movie_decode;
use prowave_studio::movie_track::Strip;
use prowave_studio::movie_view;
use prowave_studio::session::Session;
use prowave_studio::tracks_area::Snap;
use prowave_ui_kit::Metrics;
use support::lanes::*;
use support::*;

/// The shell on `p` with the global tracks of `shown` (in the studio's order).
fn open_global(
    cx: &mut TestAppContext,
    p: Project,
    shown: [bool; 6],
) -> (Entity<Shell>, &mut VisualTestContext) {
    let (shell, cx) = open_project(cx, p);
    change(&shell, cx, |s| {
        global_tracks::set_shown(&mut s.ui, shown);
        s.ui.tracks.bar_w = 40.0;
        s.ui.tracks.snap = Snap::Beat;
    });
    (shell, cx)
}

const ARRANGEMENT: [bool; 6] = [true, false, false, false, false, false];
const MARKER: [bool; 6] = [false, true, false, false, false, false];
const MOVIE: [bool; 6] = [false, false, true, false, false, false];
const CHORD: [bool; 6] = [false, false, false, true, false, false];
const SIGNATURE: [bool; 6] = [false, false, false, false, true, false];
const TEMPO: [bool; 6] = [false, false, false, false, false, true];

/// The window position of `beat` on the lane called `name`, `down` points under its top.
fn at(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    name: &str,
    beat: f64,
    down: f32,
) -> Point<Pixels> {
    let ppb = read(shell, cx, |s| {
        s.ui.tracks.bar_w / s.project.bar_len(0) as f32
    });
    let lane = bounds(cx, name);
    lane.origin + point(px(beat as f32 * ppb), px(down))
}

fn sections(s: &Session) -> String {
    let all = s.project.arrangement.iter();
    all.map(|a| format!("{}@{} ", a.name, a.start_bar))
        .collect()
}

fn chords(s: &Session) -> Vec<(f64, f64)> {
    s.project.chords.iter().map(|c| (c.beat, c.len)).collect()
}

fn tempo(s: &Session) -> Vec<(f64, f32)> {
    let points = s.project.tempo_points();
    points.iter().map(|t| (t.beat, t.bpm)).collect()
}

#[gpui::test]
fn hiding_the_global_tracks_remembers_which_were_shown(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[(1.0, 2.0)]]));
    assert!(!drawn(cx, "global-row"));
    click(cx, "global-tracks");
    assert_eq!(read(&shell, cx, |s| global_tracks::shown(&s.ui)), FIRST);
    assert!(drawn(cx, "global-tempo") && !drawn(cx, "global-movie"));
    change(&shell, cx, |s| s.ui.tracks.show_tempo = false);
    key(cx, "g");
    assert!(!drawn(cx, "global-row"));
    key(cx, "g");
    assert_eq!(
        read(&shell, cx, |s| global_tracks::shown(&s.ui)),
        [true, true, false, true, true, false]
    );
    assert!(drawn(cx, "global-signature") && !drawn(cx, "global-tempo"));
    assert!(!status(&shell, cx).contains("not available"));
}

#[gpui::test]
fn chords_are_added_moved_resized_and_deleted_with_the_pointer(cx: &mut TestAppContext) {
    let mut p = project(&[&[]]);
    p.key = "Gmaj";
    let (shell, cx) = open_global(cx, p, CHORD);
    // A double-click in the second bar: the key's chord, for that bar.
    let second = at(&shell, cx, "global-chord", 5.5, 12.0);
    double_click_at(cx, second);
    assert_eq!(read(&shell, cx, chords), [(4.0, 4.0)]);
    assert_eq!(read(&shell, cx, |s| s.project.chords[0].name(false)), "G");
    assert!(drawn(cx, "chord-root"), "its editor opens");
    click(cx, "chord-ok");
    assert!(!drawn(cx, "chord-root"));
    assert_eq!(undo_steps(&shell, cx), 1);

    // Drag its middle two beats to the right.
    let (from, to) = (
        at(&shell, cx, "global-chord", 6.0, 12.0),
        at(&shell, cx, "global-chord", 8.0, 12.0),
    );
    drag(cx, from, to);
    assert_eq!(read(&shell, cx, chords), [(6.0, 4.0)]);
    // Drag its right edge out by a bar.
    let edge = at(&shell, cx, "global-chord", 10.0, 12.0) - point(px(2.0), px(0.0));
    let out = at(&shell, cx, "global-chord", 14.0, 12.0);
    drag(cx, edge, out);
    assert_eq!(read(&shell, cx, chords), [(6.0, 8.0)]);
    assert_eq!(undo_steps(&shell, cx), 3);

    let middle = at(&shell, cx, "global-chord", 9.0, 12.0);
    click_at(cx, middle);
    assert_eq!(read(&shell, cx, |s| s.ui.chords.selected), Some(0));
    assert_eq!(read(&shell, cx, |s| s.project.position_beats), 6.0);
    key(cx, "delete");
    assert!(read(&shell, cx, chords).is_empty());
    key(cx, UNDO);
    assert_eq!(read(&shell, cx, chords), [(6.0, 8.0)]);
}

#[gpui::test]
fn the_plus_button_adds_a_chord_at_the_playheads_bar(cx: &mut TestAppContext) {
    let (shell, cx) = open_global(cx, project(&[&[]]), CHORD);
    change(&shell, cx, |s| s.project.position_beats = 9.0);
    click(cx, "global-add-chord");
    assert_eq!(read(&shell, cx, chords), [(8.0, 4.0)]);
    assert_eq!(undo_steps(&shell, cx), 1);
}

#[gpui::test]
fn the_chord_editor_reads_what_is_typed_and_offers_lists(cx: &mut TestAppContext) {
    let (shell, cx) = open_global(cx, project(&[&[]]), CHORD);
    click(cx, "global-add-chord");
    cx.run_until_parked();
    // The name is selected: typing replaces it.
    cx.simulate_input("Am7");
    cx.run_until_parked();
    assert_eq!(read(&shell, cx, |s| s.project.chords[0].name(false)), "Am7");
    click(cx, "chord-root");
    choose(cx, &["D"]);
    assert_eq!(read(&shell, cx, |s| s.project.chords[0].name(false)), "Dm7");
    click(cx, "chord-bass");
    choose(cx, &["C"]);
    assert_eq!(
        read(&shell, cx, |s| s.project.chords[0].name(false)),
        "Dm7/C"
    );
    click(cx, "chord-delete");
    assert!(read(&shell, cx, chords).is_empty());
    assert!(!drawn(cx, "chord-root"));
}

#[gpui::test]
fn sections_are_added_dragged_resized_and_deleted_with_the_pointer(cx: &mut TestAppContext) {
    let mut p = Project::empty();
    p.tracks.clear();
    p.add_track(TrackKind::Instrument);
    let (shell, cx) = open_global(cx, p, ARRANGEMENT);
    // "+" twice: an intro and a verse of eight bars.
    click(cx, "global-add-arrangement");
    click(cx, "global-add-arrangement");
    let (intro, verse) = (tr("Intro"), tr("Verse"));
    assert_eq!(read(&shell, cx, sections), format!("{intro}@0 {verse}@8 "));
    // Drag the intro onto the middle of the verse: they change places.
    let from = at(&shell, cx, "global-arrangement", 16.0, 12.0);
    let onto = at(&shell, cx, "global-arrangement", 48.0, 12.0);
    drag(cx, from, onto);
    assert_eq!(read(&shell, cx, sections), format!("{verse}@0 {intro}@8 "));
    assert_eq!(
        read(&shell, cx, |s| s.ui.arrangement.selected),
        Some(1),
        "the dragged one"
    );
    // Drag the right edge of the last one in by four bars.
    let edge = at(&shell, cx, "global-arrangement", 64.0, 12.0) - point(px(2.0), px(0.0));
    let in_by_four = at(&shell, cx, "global-arrangement", 48.0, 12.0);
    drag(cx, edge, in_by_four);
    assert_eq!(read(&shell, cx, |s| s.project.arrangement[1].len_bars), 4);
    // Delete empties the selected section first, then removes it.
    change(&shell, cx, |s| {
        s.project.add_midi_region(0, 1.0, 2.0).expect("a region");
    });
    let first = at(&shell, cx, "global-arrangement", 8.0, 12.0);
    click_at(cx, first);
    key(cx, "delete");
    assert!(read(&shell, cx, |s| s.project.tracks[0].regions.is_empty()));
    assert_eq!(read(&shell, cx, |s| s.project.arrangement.len()), 2);
    key(cx, "delete");
    assert_eq!(read(&shell, cx, sections), format!("{intro}@0 "));
    key(cx, UNDO);
    assert_eq!(read(&shell, cx, |s| s.project.arrangement.len()), 2);
}

#[gpui::test]
fn a_section_is_renamed_coloured_and_copied_from_its_menu(cx: &mut TestAppContext) {
    let (shell, cx) = open_global(cx, project(&[&[]]), ARRANGEMENT);
    click(cx, "global-add-arrangement");
    let block = at(&shell, cx, "global-arrangement", 8.0, 12.0);
    let menu = |cx: &mut VisualTestContext| {
        cx.simulate_mouse_down(block, MouseButton::Right, Modifiers::none());
        cx.simulate_mouse_up(block, MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
    };
    menu(cx);
    choose(cx, &[tr("Chorus")]);
    assert_eq!(
        read(&shell, cx, |s| s.project.arrangement[0].name.clone()),
        tr("Chorus")
    );
    menu(cx);
    choose(cx, &[tr("Color"), tr("Red")]);
    let red = prowave_document::model::MARKER_COLORS[4];
    assert_eq!(read(&shell, cx, |s| s.project.arrangement[0].color), red);
    menu(cx);
    choose(cx, &[tr("Duplicate Section")]);
    assert_eq!(read(&shell, cx, |s| s.project.arrangement.len()), 2);
    // A double-click puts a field over it.
    double_click_at(cx, block);
    cx.simulate_input("Hook");
    key(cx, "enter");
    assert_eq!(
        read(&shell, cx, |s| s.project.arrangement[0].name.clone()),
        "Hook"
    );
    assert!(shell.read_with(cx, |shell, _| shell.global_name_field().is_none()));
}

#[gpui::test]
fn markers_are_added_named_moved_and_deleted(cx: &mut TestAppContext) {
    let (shell, cx) = open_global(cx, project(&[&[]]), MARKER);
    let second = at(&shell, cx, "global-marker", 4.0, 12.0);
    double_click_at(cx, second);
    cx.simulate_input("Bridge");
    key(cx, "enter");
    let marker = |s: &Session| (s.project.markers[0].beat, s.project.markers[0].name.clone());
    assert_eq!(read(&shell, cx, marker), (4.0, "Bridge".to_string()));
    let steps = undo_steps(&shell, cx);
    // Drag it two bars on.
    let (from, to) = (
        at(&shell, cx, "global-marker", 6.0, 12.0),
        at(&shell, cx, "global-marker", 14.0, 12.0),
    );
    drag(cx, from, to);
    assert_eq!(read(&shell, cx, marker).0, 12.0);
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    // A click goes to its start.
    let block = at(&shell, cx, "global-marker", 15.0, 12.0);
    click_at(cx, block);
    assert_eq!(read(&shell, cx, |s| s.project.position_beats), 12.0);
    cx.simulate_mouse_down(block, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(block, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    choose(cx, &[tr("Delete Marker")]);
    assert!(read(&shell, cx, |s| s.project.markers.is_empty()));
}

#[gpui::test]
fn signature_changes_are_added_edited_dragged_and_deleted(cx: &mut TestAppContext) {
    let (shell, cx) = open_global(cx, project(&[&[]]), SIGNATURE);
    let changes = |s: &Session| {
        let all = s.project.sig_changes.iter();
        all.map(|c| (c.bar, c.num, c.den)).collect::<Vec<_>>()
    };
    // The blocks leave a margin of two points: a double-click there adds a change.
    let margin = at(&shell, cx, "global-signature", 8.0, 1.0);
    double_click_at(cx, margin);
    assert_eq!(read(&shell, cx, changes), [(3, 4, 4)]);
    assert!(drawn(cx, "signature-editor"));
    click(cx, "signature-denominator-8");
    assert_eq!(read(&shell, cx, changes), [(3, 4, 8)]);
    drag_up(cx, "signature-numerator", 20.0);
    assert_eq!(read(&shell, cx, changes), [(3, 6, 8)]);
    key(cx, "escape");
    assert!(!drawn(cx, "signature-editor"));
    // Drag the block to the fourth bar.
    let (from, to) = (
        at(&shell, cx, "global-signature", 9.0, 12.0),
        at(&shell, cx, "global-signature", 12.0, 12.0),
    );
    let steps = undo_steps(&shell, cx);
    drag(cx, from, to);
    assert_eq!(read(&shell, cx, changes)[0].0, 4);
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    // Delete it from its menu.
    let block = at(&shell, cx, "global-signature", 14.0, 12.0);
    cx.simulate_mouse_down(block, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(block, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    choose(cx, &[tr("Delete Signature Change")]);
    assert!(read(&shell, cx, changes).is_empty());
    // The "+" adds one at the playhead's bar.
    change(&shell, cx, |s| s.project.position_beats = 16.0);
    click(cx, "global-add-signature");
    assert_eq!(read(&shell, cx, changes)[0].0, 5);
}

#[gpui::test]
fn a_tempo_point_is_added_dragged_ramped_and_removed(cx: &mut TestAppContext) {
    let (shell, cx) = open_global(cx, project(&[&[]]), TEMPO);
    // Halfway up the lane at bar 3: a change there, at the middle of the range (110 to 130).
    let spot = at(&shell, cx, "global-tempo", 8.0, 23.0);
    double_click_at(cx, spot);
    let points = read(&shell, cx, tempo);
    assert_eq!(points, [(0.0, 120.0), (8.0, 120.0)]);
    assert_eq!(undo_steps(&shell, cx), 1);
    // Drag it up and a bar on; the range stays put while it is held.
    let to = at(&shell, cx, "global-tempo", 12.0, 7.0);
    drag(cx, spot, to);
    assert_eq!(read(&shell, cx, tempo)[1], (12.0, 130.0));
    assert_eq!(undo_steps(&shell, cx), 2);
    key(cx, UNDO);
    assert_eq!(read(&shell, cx, tempo)[1], (8.0, 120.0));
    // Its menu makes the start tempo's point ramp.
    let start = at(&shell, cx, "global-tempo", 0.0, 23.0) + point(px(2.0), px(0.0));
    cx.simulate_mouse_down(start, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(start, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    choose(cx, &[tr("Ramp to Next Tempo Change")]);
    assert!(read(&shell, cx, |s| s.project.tempo_points()[0].ramp));
    // A double-click removes a change.
    let point_there = at(&shell, cx, "global-tempo", 8.0, 23.0);
    double_click_at(cx, point_there);
    assert_eq!(read(&shell, cx, tempo).len(), 1);
}

#[gpui::test]
fn a_drag_on_a_hidden_lane_ends_and_is_one_step(cx: &mut TestAppContext) {
    let mut p = project(&[&[]]);
    p.add_tempo_change(8.0, 120.0);
    let (shell, cx) = open_global(cx, p, TEMPO);
    let from = at(&shell, cx, "global-tempo", 8.0, 23.0);
    let to = at(&shell, cx, "global-tempo", 12.0, 23.0);
    cx.simulate_mouse_move(from, None, Modifiers::none());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    // G hides the global tracks while the button is still down.
    key(cx, "g");
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(read(&shell, cx, tempo)[1], (12.0, 120.0));
    assert_eq!(undo_steps(&shell, cx), 1);
    // Changes after it are recorded as ever.
    change(&shell, cx, |s| s.project.tracks[0].mute = true);
    key(cx, "g");
    pass(cx, 1000);
    key(cx, UNDO);
    assert!(!read(&shell, cx, |s| s.project.tracks[0].mute));
    assert_eq!(read(&shell, cx, tempo)[1], (12.0, 120.0));
}

#[gpui::test]
fn the_track_shows_pictures_of_the_movie_and_moves_the_playhead(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let (shell, cx) = open_global(cx, project(&[&[]]), MOVIE);
    // A hundred points a beat, so that the two seconds of the movie hold many pictures.
    change(&shell, cx, |s| s.ui.tracks.bar_w = 400.0);
    let asked = Rc::new(std::cell::Cell::new(0));
    let count = asked.clone();
    let pick: PickFile = Rc::new(move |_, _, _| {
        count.set(count.get() + 1);
        Task::ready(None)
    });
    shell.update(cx, |shell, _| shell.set_file_dialogs(pick));
    // With no movie the lane asks for one.
    let spot = at(&shell, cx, "global-movie", 2.0, 20.0);
    click_at(cx, spot);
    assert_eq!(asked.get(), 1);
    let Some((_, path)) = movie_decode::test_support::test_movie(dir.path()) else {
        eprintln!("skipped: no ffmpeg on this computer");
        return;
    };
    // The test scheduler refuses wake-ups from other threads, so the movie is read and its
    // pictures are started here, with a waker of their own.
    let quiet = Waker::new(|_| {});
    let waker = quiet.clone();
    change(&shell, cx, move |s| {
        movie::open(&mut s.project, &path);
        let movie = &mut s.ui.movie;
        let (info, tools) = loop {
            if let Some(ready) = movie_view::ready(&waker, &s.project, movie) {
                break ready;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        movie.strip = Some(Strip::new(&waker, tools, path.clone(), info));
    });
    let started = Instant::now();
    while read(&shell, cx, |s| {
        s.ui.movie
            .strip
            .as_ref()
            .is_none_or(|t| t.pictures.len() < 3)
    }) {
        assert!(started.elapsed() < Duration::from_secs(30), "no pictures");
        std::thread::sleep(Duration::from_millis(10));
        change(&shell, cx, |s| s.project.song_rev += 1);
    }
    // At 120 a minute, two beats are one second.
    let spot = at(&shell, cx, "global-movie", 2.0, 20.0);
    click_at(cx, spot);
    let position = read(&shell, cx, |s| s.project.position_beats);
    assert!((position - 2.0).abs() < 0.05, "{position}");
}

#[gpui::test]
fn the_global_tracks_measure_as_the_metrics_say(cx: &mut TestAppContext) {
    let (_, cx) = open_global(cx, project(&[&[(1.0, 2.0)]]), [true; 6]);
    let m = Metrics::LOGIC;
    let lanes = [
        ("arrangement", m.global_h),
        ("marker", m.global_h),
        ("movie", m.global_movie_h),
        ("chord", m.global_h),
        ("signature", m.global_h),
        ("tempo", m.global_tempo_h),
    ];
    let ruler = bounds(cx, "ruler");
    let tracks = bounds(cx, "tracks-scroll");
    let mut top = ruler.bottom();
    for (name, height) in lanes {
        let lane = bounds(cx, &format!("global-{name}"));
        let header = bounds(cx, &format!("global-header-{name}"));
        assert_eq!(lane.size.height, px(height), "{name}");
        assert_eq!(header.size.height, px(height), "{name}");
        assert_eq!((lane.top(), header.top()), (top, top), "{name}");
        // The lanes lie under the ruler's beats, the headers over the track headers.
        assert_eq!(lane.left(), ruler.left(), "{name}");
        assert_eq!(header.left(), tracks.left(), "{name}");
        assert!(header.right() < lane.left(), "{name}");
        top = lane.bottom();
    }
    assert_eq!(top, tracks.top());
}

/// On the desktop the chord editor is a window of its own, which takes its keys itself: what is
/// typed goes into the name field, not to the key commands.
#[gpui::test]
fn the_chord_editor_of_a_native_window_takes_the_typing(cx: &mut TestAppContext) {
    cx.update(prowave_ui_kit::init);
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let mut session = Session::new(project(&[&[]]), "test");
        session.ui.control_on = false;
        let shell = Shell::with_menu_bar(session, true, cx).native_panels(cx);
        shell.focus(window, cx);
        shell
    });
    cx.run_until_parked();
    change(&shell, cx, |s| {
        global_tracks::set_shown(&mut s.ui, CHORD);
        s.project.position_beats = 0.0;
        let (p, ui) = (&mut s.project, &mut s.ui);
        ui.chords.add_at_playhead(p);
        ui.chords.edit(p, 0);
    });
    let panels = shell.read_with(cx, |shell, _| shell.panels().clone());
    let handle = panels
        .read_with(cx, |panels, _| panels.window("chord-editor"))
        .expect("a window of its own");
    let mut window = VisualTestContext::from_window(handle, cx);
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    // Letters that are key commands, too.
    window.simulate_input("Am7");
    window.run_until_parked();
    assert_eq!(
        read(&shell, &mut window, |s| s.project.chords[0].name(false)),
        "Am7"
    );
    let editor = read(&shell, &mut window, |s| s.ui.mixer.auto_editor.track);
    assert_eq!(editor, None, "no key command ran");
}

#[gpui::test]
fn a_track_renamed_in_a_native_mixer_window_takes_the_typing(cx: &mut TestAppContext) {
    cx.update(prowave_ui_kit::init);
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let mut session = Session::new(project(&[&[]]), "test");
        session.ui.control_on = false;
        let shell = Shell::with_menu_bar(session, true, cx).native_panels(cx);
        shell.focus(window, cx);
        shell
    });
    cx.run_until_parked();
    change(&shell, cx, |s| s.ui.mixer_window.open = true);
    let panels = shell.read_with(cx, |shell, _| shell.panels().clone());
    let handle = panels
        .read_with(cx, |panels, _| panels.window("mixer"))
        .expect("a window of its own");
    let mut window = VisualTestContext::from_window(handle, cx);
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    let at = center(&mut window, "name-mixer-0");
    double_click_at(&mut window, at);
    window.run_until_parked();
    window.simulate_input("Am7");
    window.run_until_parked();
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    assert_eq!(
        read(&shell, &mut window, |s| s.project.tracks[0].name.clone()),
        "Am7"
    );
}

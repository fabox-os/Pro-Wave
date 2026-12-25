//! The Score Editor as a user drives it: its tab, the pointer on the staves, the bar's menus,
//! the keys, the docked pane, the floating window, and the egui tests of it under their names.

mod support;

use gpui::{
    point, px, Entity, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext,
};
use prowave_app::shell::{Pane, PianoSurface as Surface, ScoreLayout, Shell};
use prowave_document::chords::{Chord, Quality};
use prowave_document::model::{Articulation, Note, Project, ScoreSign, SignKind, TrackKind};
use prowave_studio::editor_pane::Pane as EditorPane;
use prowave_studio::keys::command::Scope;
use prowave_studio::session::Session;
use prowave_studio::Bottom;
use support::piano::{drag, elsewhere};
use support::{
    change, choose, click, drawn, key, open_session, pass, read, run_for, status, undo_steps, UNDO,
};

/// The bottom and top line of the treble staff, as diatonic steps.
const E4: i32 = 37;
const C5: i32 = 42;
const F5: i32 = 45;

const FIRST: (usize, usize) = (0, 0);

fn note(start: f32, len: f32, pitch: u8) -> Note {
    Note {
        start,
        len,
        pitch,
        vel: 90,
        ..Note::default()
    }
}

/// An instrument track with a region of two bars in `key` holding `notes`.
fn project(key: &'static str, notes: &[Note]) -> Project {
    let mut p = Project::empty();
    p.tracks.clear();
    p.key = key;
    let t = p.add_track(TrackKind::Instrument);
    let r = p.add_midi_region(t, 0.0, 2.0).expect("a region");
    p.tracks[t].regions[r].notes = notes.to_vec();
    p.selected_track = t;
    p
}

fn session(p: Project) -> Session {
    let mut session = Session::new(p, "test");
    session.ui.control_on = false;
    session.ui.show_library = false;
    session.ui.tracks.selected = Some(FIRST);
    session
}

/// The shell on `p` with the Score tab of its first region in the bottom pane.
fn open_score(cx: &mut TestAppContext, p: Project) -> (Entity<Shell>, &mut VisualTestContext) {
    let mut session = session(p);
    session.ui.bottom = Bottom::PianoRoll;
    session.ui.score_tab = true;
    let (shell, cx) = open_session(cx, session, true);
    change(&shell, cx, |_| {});
    (shell, cx)
}

fn layout_of(shell: &Entity<Shell>, cx: &mut VisualTestContext, at: Surface) -> ScoreLayout {
    shell
        .read_with(cx, |shell, _| shell.score_layout(at))
        .expect("the score is drawn")
}

fn layout(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> ScoreLayout {
    layout_of(shell, cx, Surface::Dock)
}

/// The window position of `beat` on the line or space `step` of the first region.
fn staff(shell: &Entity<Shell>, cx: &mut VisualTestContext, beat: f32, step: i32) -> Point<Pixels> {
    layout(shell, cx)
        .staff(FIRST, beat, step)
        .expect("the beat is in view")
}

fn head(shell: &Entity<Shell>, cx: &mut VisualTestContext, i: usize) -> Point<Pixels> {
    layout(shell, cx)
        .head((FIRST, i))
        .expect("the note is in view")
}

fn press(cx: &mut VisualTestContext, at: Point<Pixels>, button: MouseButton) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, button, Modifiers::none());
    cx.simulate_mouse_up(at, button, Modifiers::none());
}

fn left(cx: &mut VisualTestContext, at: Point<Pixels>) {
    press(cx, at, MouseButton::Left);
}

fn right(cx: &mut VisualTestContext, at: Point<Pixels>) {
    press(cx, at, MouseButton::Right);
}

fn notes(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<Note> {
    read(shell, cx, |s| s.project.tracks[0].regions[0].notes.clone())
}

fn selected(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<((usize, usize), usize)> {
    read(shell, cx, |s| s.ui.score.selected)
}

#[gpui::test]
fn the_score_tab_shows_the_score_and_the_piano_roll_tab_goes_back(cx: &mut TestAppContext) {
    let mut p = session(project("Cmaj", &[note(0.0, 1.0, 72)]));
    p.ui.bottom = Bottom::PianoRoll;
    let (shell, cx) = open_session(cx, p, true);
    change(&shell, cx, |_| {});
    assert!(drawn(cx, "piano-roll"));
    assert!(!drawn(cx, "score-sheet"));
    click(cx, "score-tab");
    assert!(read(&shell, cx, |s| s.ui.score_tab));
    assert!(drawn(cx, "score-sheet"));
    assert!(!drawn(cx, "piano-roll"));
    assert!(drawn(cx, "score-layout") && drawn(cx, "score-key"));
    assert!(!drawn(cx, "score-length"), "no note is chosen");
    assert_eq!(status(&shell, cx), "");
    click(cx, "piano-roll-tab");
    assert!(drawn(cx, "piano-roll"));
}

#[gpui::test]
fn clicking_the_staff_adds_a_note_in_the_key_and_right_clicking_it_deletes_it(
    cx: &mut TestAppContext,
) {
    // G major: the top line of the treble staff is an F sharp.
    let (shell, cx) = open_score(cx, project("Gmaj", &[note(0.0, 1.0, 72)]));
    let steps = undo_steps(&shell, cx);
    let at = staff(&shell, cx, 2.0, F5);
    left(cx, at);
    let added = notes(&shell, cx);
    assert_eq!(added.len(), 2);
    let n = added[1];
    assert_eq!((n.pitch, n.start, n.len, n.vel), (78, 2.0, 1.0, 100));
    assert_eq!(selected(&shell, cx), Some((FIRST, 1)));
    assert_eq!(undo_steps(&shell, cx), steps + 1, "one click, one step");
    // It sounds for a moment and is let go of.
    assert_eq!(
        read(&shell, cx, |s| s.ui.score_heard.map(|h| h.0)),
        Some(78)
    );
    pass(cx, 500);
    assert_eq!(read(&shell, cx, |s| s.ui.score_heard), None);
    let at = head(&shell, cx, 1);
    right(cx, at);
    assert_eq!(notes(&shell, cx).len(), 1, "right-click deleted it");
    assert_eq!(selected(&shell, cx), None);
    key(cx, UNDO);
    assert_eq!(notes(&shell, cx).len(), 2, "Undo brings it back");
    // A click past the end of the region adds nothing.
    let layout = layout(&shell, cx);
    let row = layout.targets.rows[0];
    let far = layout.window(row.x0 + 9.0 * layout.targets.beat_px, row.lay.treble_bottom);
    left(cx, far);
    assert_eq!(notes(&shell, cx).len(), 2);
}

#[gpui::test]
fn a_click_on_a_note_selects_it_and_the_length_pop_up_changes_it(cx: &mut TestAppContext) {
    let (shell, cx) = open_score(cx, project("Cmaj", &[note(1.0, 1.0, 72)]));
    let at = head(&shell, cx, 0);
    left(cx, at);
    assert_eq!(selected(&shell, cx), Some((FIRST, 0)));
    assert_eq!(notes(&shell, cx).len(), 1, "no note added");
    assert!(drawn(cx, "score-length"));
    let steps = undo_steps(&shell, cx);
    click(cx, "score-length");
    choose(cx, &["1/2."]);
    assert_eq!(notes(&shell, cx)[0].len, 3.0);
    assert_eq!(undo_steps(&shell, cx), steps + 1);
}

#[gpui::test]
fn a_selected_notes_length_is_dragged_and_the_note_deleted(cx: &mut TestAppContext) {
    let (shell, cx) = open_score(cx, project("Cmaj", &[note(1.0, 1.0, 72)]));
    let at = head(&shell, cx, 0);
    left(cx, at);
    let steps = undo_steps(&shell, cx);
    let layout = layout(&shell, cx);
    let handle = shell.read_with(cx, |shell, _| {
        layout.handle(&shell.session().project, Some((FIRST, 0)))
    });
    let handle = handle.expect("the duration bar");
    let to = handle + point(px(1.6 * layout.targets.beat_px), px(0.0));
    drag(cx, &[handle, to], MouseButton::Left);
    assert_eq!(notes(&shell, cx)[0].len, 2.5);
    assert_eq!(undo_steps(&shell, cx), steps + 1, "one drag, one step");
    assert_eq!(notes(&shell, cx).len(), 1, "the drag added nothing");
    key(cx, "delete");
    assert!(notes(&shell, cx).is_empty());
    assert_eq!(
        read(&shell, cx, |s| s.project.tracks[0].regions.len()),
        1,
        "the region stays"
    );
}

#[gpui::test]
fn delete_over_the_score_deletes_the_note_not_the_region(cx: &mut TestAppContext) {
    let (shell, cx) = open_score(
        cx,
        project("Cmaj", &[note(0.0, 1.0, 72), note(1.0, 1.0, 74)]),
    );
    let at = head(&shell, cx, 1);
    left(cx, at);
    key(cx, "backspace");
    assert_eq!(notes(&shell, cx).len(), 1);
    assert_eq!(read(&shell, cx, |s| s.project.tracks[0].regions.len()), 1);
}

#[gpui::test]
fn the_scores_key_commands_act_on_the_selected_note(cx: &mut TestAppContext) {
    let (shell, cx) = open_score(
        cx,
        project("Cmaj", &[note(0.0, 1.0, 72), note(1.0, 1.0, 74)]),
    );
    let at = head(&shell, cx, 0);
    left(cx, at);
    key(cx, "right");
    assert_eq!(selected(&shell, cx), Some((FIRST, 1)));
    key(cx, "alt-up");
    assert_eq!(notes(&shell, cx)[1].pitch, 75);
    key(cx, "alt-shift-down");
    assert_eq!(notes(&shell, cx)[1].pitch, 63);
    key(cx, "alt-right");
    assert_eq!(notes(&shell, cx)[1].start, 1.25);
    // The keys stay with the score when the pointer has left it.
    cx.simulate_mouse_move(elsewhere(), None, Modifiers::none());
    key(cx, "left");
    assert_eq!(selected(&shell, cx), Some((FIRST, 0)));
}

#[gpui::test]
fn the_key_pop_up_sets_the_key_of_the_song(cx: &mut TestAppContext) {
    let (shell, cx) = open_score(cx, project("Cmaj", &[note(0.0, 1.0, 72)]));
    let rev = read(&shell, cx, |s| s.project.song_rev);
    click(cx, "score-key");
    choose(cx, &["D major"]);
    assert_eq!(read(&shell, cx, |s| s.project.key), "Dmaj");
    assert!(read(&shell, cx, |s| s.project.song_rev) > rev);
}

#[gpui::test]
fn the_layout_menu_turns_each_setting_on_and_off(cx: &mut TestAppContext) {
    let (shell, cx) = open_score(
        cx,
        project("Cmaj", &[note(0.0, 1.0, 72), note(0.0, 1.0, 67)]),
    );
    let settings = |s: &Session| {
        let x = &s.project.extras.score;
        [
            x.page_view,
            x.page_rulers,
            x.instrument_names,
            x.explode_polyphony,
            x.explode_folders,
        ]
    };
    assert_eq!(
        read(&shell, cx, settings),
        [false, true, true, false, false]
    );
    for name in [
        "Page View",
        "Page Rulers",
        "Instrument Names",
        "Explode Polyphony",
        "Explode Folders",
    ] {
        click(cx, "score-layout");
        choose(cx, &[name]);
    }
    assert_eq!(read(&shell, cx, settings), [true, false, false, true, true]);
    // Two voices, so two grand staves.
    assert_eq!(layout(&shell, cx).targets.rows.len(), 2);
}

#[gpui::test]
fn the_wheel_scrolls_the_score_and_zooms_with_command(cx: &mut TestAppContext) {
    let mut p = project("Cmaj", &[note(0.0, 1.0, 72)]);
    p.tracks[0].regions[0].len_bars = 64.0;
    let (shell, cx) = open_score(cx, p);
    let over = staff(&shell, cx, 1.0, C5);
    let wheel = |cx: &mut VisualTestContext, dy: f32, modifiers| {
        cx.simulate_mouse_move(over, None, Modifiers::none());
        cx.simulate_event(ScrollEvent {
            position: over,
            delta: ScrollDelta::Lines(point(0.0, dy)),
            modifiers,
            ..Default::default()
        });
        cx.run_until_parked();
    };
    wheel(cx, -3.0, Modifiers::none());
    let scroll = read(&shell, cx, |s| s.ui.score.scroll_x);
    assert_eq!(scroll, 120.0);
    wheel(cx, 100.0, Modifiers::none());
    assert_eq!(
        read(&shell, cx, |s| s.ui.score.scroll_x),
        0.0,
        "kept in reach"
    );
    let command = if cfg!(target_os = "macos") {
        Modifiers::command()
    } else {
        Modifiers::control()
    };
    wheel(cx, 3.0, command);
    assert!(read(&shell, cx, |s| s.ui.score.beat_px) > 56.0);
    assert!(drawn(cx, "score-h"), "a long score has a scrollbar");
}

#[gpui::test]
fn the_zoom_slider_changes_the_width_of_a_beat(cx: &mut TestAppContext) {
    let (shell, cx) = open_score(cx, project("Cmaj", &[note(0.0, 1.0, 72)]));
    let at = support::bounds(cx, "score-zoom");
    let from = at.center();
    let to = point(at.right() - px(1.0), from.y);
    drag(cx, &[from, to], MouseButton::Left);
    let wide = read(&shell, cx, |s| s.ui.score.beat_px);
    assert!(wide > 100.0, "{wide}");
}

#[gpui::test]
fn signs_are_drawn_and_a_right_click_removes_one(cx: &mut TestAppContext) {
    let mut p = project("Cmaj", &[note(1.0, 1.0, 72)]);
    p.tracks[0].regions[0].notes[0].score.finger = 3;
    for kind in [
        SignKind::Dynamic(4),
        SignKind::Crescendo,
        SignKind::Decrescendo,
        SignKind::Slur,
        SignKind::Articulation(Articulation::Accent),
        SignKind::Articulation(Articulation::Fermata),
        SignKind::Text("dolce".into()),
    ] {
        p.tracks[0].regions[0].extra.signs.push(ScoreSign {
            kind,
            beat: 1.0,
            len: 2.0,
        });
    }
    p.chords.push(Chord {
        beat: 0.0,
        len: 4.0,
        root: 0,
        quality: Quality::Major,
        bass: None,
    });
    let (shell, cx) = open_score(cx, p);
    let layout = layout(&shell, cx);
    assert_eq!(layout.targets.signs.len(), 7);
    let steps = undo_steps(&shell, cx);
    let (area, _, _) = layout.targets.signs[0];
    let at = layout.window(area.x + area.w / 2.0, area.y + area.h / 2.0);
    right(cx, at);
    let left_over = read(&shell, cx, |s| {
        s.project.tracks[0].regions[0].extra.signs.len()
    });
    assert_eq!(left_over, 6);
    assert_eq!(notes(&shell, cx).len(), 1);
    assert_eq!(undo_steps(&shell, cx), steps + 1);
}

#[gpui::test]
fn page_view_wraps_the_bars_into_systems_and_a_click_adds_a_note_there(cx: &mut TestAppContext) {
    let mut p = project("Cmaj", &[]);
    p.tracks[0].regions[0].len_bars = 40.0;
    p.extras.score.page_view = true;
    let (shell, cx) = open_score(cx, p);
    assert!(read(&shell, cx, |s| s.ui.score.pages) > 1);
    let first = layout(&shell, cx);
    assert!(!first.targets.rows.is_empty());
    let row = first.targets.rows[0];
    let at = first.window(row.x0 + 5.0 * first.targets.beat_px, row.lay.treble_bottom);
    left(cx, at);
    let added = notes(&shell, cx);
    assert_eq!(added.len(), 1);
    assert!((added[0].start - 5.0).abs() < 0.01, "{}", added[0].start);
    assert!(drawn(cx, "score-v"), "pages scroll up and down");
}

#[gpui::test]
fn the_score_draws_in_every_key_at_any_size_with_extreme_notes(cx: &mut TestAppContext) {
    let extremes = [0u8, 12, 21, 59, 60, 61, 108, 127];
    let notes: Vec<Note> = extremes
        .into_iter()
        .enumerate()
        .map(|(i, pitch)| {
            let len = [0.01, 0.3, 1.0, 1.4, 2.4, 3.0, 9.0, 0.75][i];
            note(i as f32 * 0.25, len, pitch)
        })
        .collect();
    let (shell, cx) = open_score(cx, project("Cmaj", &notes));
    for (key, _) in prowave_studio::score::KEYS {
        change(&shell, cx, |s| s.project.key = key);
        assert!(!layout(&shell, cx).targets.heads.is_empty(), "{key}");
    }
    for (w, h) in [
        (700.0, 500.0),
        (330.0, 300.0),
        (120.0, 80.0),
        (1470.0, 920.0),
    ] {
        cx.simulate_resize(gpui::size(px(w), px(h)));
        cx.run_until_parked();
    }
    // A signature change inside the region, and a region of a fraction of a bar.
    change(&shell, cx, |s| {
        s.project.set_signature_from(2, (3, 4));
    });
    change(&shell, cx, |s| {
        s.project.tracks[0].regions[0].len_bars = 0.3
    });
    assert!(drawn(cx, "score-sheet"));
}

#[gpui::test]
fn the_staff_follows_the_playhead_while_playing(cx: &mut TestAppContext) {
    let mut p = project("Cmaj", &[note(0.0, 1.0, 72)]);
    p.tracks[0].regions[0].len_bars = 64.0;
    let (shell, cx) = open_score(cx, p);
    change(&shell, cx, |s| {
        s.project.position_beats = 100.0;
        s.project.playing = true;
    });
    run_for(cx, 3);
    let (scroll, px_of) = read(&shell, cx, |s| {
        (
            s.ui.score.scroll_x,
            s.project.position_beats as f32 * s.ui.score.beat_px,
        )
    });
    assert!(scroll > 0.0 && px_of >= scroll, "{scroll} {px_of}");
    change(&shell, cx, |s| s.project.playing = false);
}

/// The signatures stay at the left: what scrolls under them is neither drawn nor pressed.
#[gpui::test]
fn a_note_scrolled_under_the_signatures_cannot_be_pressed(cx: &mut TestAppContext) {
    let mut p = project("Dmaj", &[note(0.0, 1.0, 72), note(4.0, 1.0, 74)]);
    p.tracks[0].regions[0].len_bars = 32.0;
    let (shell, cx) = open_score(cx, p);
    let at = head(&shell, cx, 0);
    // The first note goes under the signatures.
    change(&shell, cx, |s| s.ui.score.scroll_x = 40.0);
    assert!(layout(&shell, cx).head((FIRST, 0)).is_none());
    assert!(layout(&shell, cx).head((FIRST, 1)).is_some());
    let steps = undo_steps(&shell, cx);
    left(cx, at - point(px(40.0), px(0.0)));
    assert_eq!(selected(&shell, cx), None);
    assert_eq!(notes(&shell, cx).len(), 2);
    assert_eq!(undo_steps(&shell, cx), steps);
}

#[gpui::test]
fn the_scrollbar_moves_the_score(cx: &mut TestAppContext) {
    let mut p = project("Cmaj", &[note(0.0, 1.0, 72)]);
    p.tracks[0].regions[0].len_bars = 64.0;
    let (shell, cx) = open_score(cx, p);
    let bar = support::bounds(cx, "score-h");
    let from = point(bar.left() + px(20.0), bar.center().y);
    drag(
        cx,
        &[from, from + point(px(200.0), px(0.0))],
        MouseButton::Left,
    );
    assert!(read(&shell, cx, |s| s.ui.score.scroll_x) > 200.0);
}

/// The window of Go to Page and Insert Score Text; a key command asks for it.
#[gpui::test]
fn go_to_page_and_insert_score_text_ask_in_a_small_window(cx: &mut TestAppContext) {
    use prowave_studio::keys::cmds::naming::{ask, What};
    let mut p = project("Cmaj", &[note(1.0, 1.0, 72)]);
    p.tracks[0].regions[0].len_bars = 200.0;
    let (shell, cx) = open_score(cx, p);
    let at = head(&shell, cx, 0);
    left(cx, at);
    change(&shell, cx, |s| ask(&mut s.ui, What::ScorePage, ""));
    assert!(drawn(cx, "naming"));
    cx.simulate_input("2");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!drawn(cx, "naming"));
    let (pages, scroll) = read(&shell, cx, |s| {
        (s.project.extras.score.page_view, s.ui.score.scroll_y)
    });
    assert!(pages && scroll > 800.0, "{scroll}");
    change(&shell, cx, |s| {
        s.project.extras.score.page_view = false;
        ask(&mut s.ui, What::ScoreText, "");
    });
    cx.simulate_input("rit.");
    click(cx, "naming-ok");
    let text = read(&shell, cx, |s| {
        s.project.tracks[0].regions[0]
            .extra
            .signs
            .first()
            .map(|sign| sign.kind.clone())
    });
    assert_eq!(text, Some(SignKind::Text("rit.".into())));
    // Escape and Cancel put nothing in.
    change(&shell, cx, |s| ask(&mut s.ui, What::ScoreText, "x"));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!drawn(cx, "naming"));
    change(&shell, cx, |s| ask(&mut s.ui, What::ScoreText, "x"));
    click(cx, "naming-cancel");
    assert!(!drawn(cx, "naming"));
    let signs = read(&shell, cx, |s| {
        s.project.tracks[0].regions[0].extra.signs.len()
    });
    assert_eq!(signs, 1);
}

/// An audio region, or a region the Step Sequencer made, has no score.
#[gpui::test]
fn the_score_pane_says_why_it_shows_nothing(cx: &mut TestAppContext) {
    let mut p = project("Cmaj", &[]);
    let t = p.add_track(TrackKind::Drummer);
    let r = p.add_generated_region(t, true, 1.0).expect("a region");
    let mut s = session(p);
    s.ui.tracks.selected = Some((t, r));
    s.ui.bottom = Bottom::Pane(EditorPane::Score);
    let (shell, cx) = open_session(cx, s, true);
    change(&shell, cx, |_| {});
    assert!(drawn(cx, "score-message"));
    assert!(!drawn(cx, "score-sheet"));
    assert_eq!(
        read(&shell, cx, |s| prowave_studio::score_pane::region(&s.project, &s.ui)).err(),
        Some("This region is made by the Step Sequencer or a Session Player: convert it to a MIDI region to see its score.")
    );
    change(&shell, cx, |s| {
        s.ui.tracks.selected = None;
        s.project.tracks.clear();
    });
    assert!(drawn(cx, "score-message"));
}

#[gpui::test]
fn the_entries_dock_and_open_the_score(cx: &mut TestAppContext) {
    let (shell, cx) = open_session(cx, session(project("Cmaj", &[note(0.0, 1.0, 72)])), true);
    // Logic's key command for the Score Editor.
    key(cx, "n");
    assert_eq!(shell.read_with(cx, |shell, _| shell.pane()), Pane::Score);
    assert!(drawn(cx, "score-sheet") && drawn(cx, "score-close"));
    assert!(
        drawn(cx, "editor-divider"),
        "the pane can be dragged higher"
    );
    assert_eq!(status(&shell, cx), "");
    key(cx, "n");
    assert_eq!(shell.read_with(cx, |shell, _| shell.pane()), Pane::Mixer);
    pick(&shell, cx, "Show Score Editor");
    assert_eq!(shell.read_with(cx, |shell, _| shell.pane()), Pane::Score);
    click(cx, "score-close");
    assert_eq!(shell.read_with(cx, |shell, _| shell.pane()), Pane::Mixer);
    pick(&shell, cx, "Score Editor");
    assert!(read(&shell, cx, |s| s.ui.editors.score));
    assert!(drawn(cx, "panel:score-editor-window"));
    assert_eq!(status(&shell, cx), "");
}

fn pick(shell: &Entity<Shell>, cx: &mut VisualTestContext, id: &str) {
    shell.update_in(cx, |shell, window, cx| shell.pick(id, window, cx));
    cx.run_until_parked();
}

/// The docked score edits the region: a click on a staff adds a note.
#[gpui::test]
fn a_click_in_the_docked_score_adds_a_note(cx: &mut TestAppContext) {
    let mut s = session(project("Cmaj", &[]));
    s.ui.bottom = Bottom::Pane(EditorPane::Score);
    let (shell, cx) = open_session(cx, s, true);
    change(&shell, cx, |_| {});
    let at = staff(&shell, cx, 1.0, E4);
    left(cx, at);
    assert_eq!(notes(&shell, cx).len(), 1);
    // The pane has the keys, also once the pointer is gone.
    cx.simulate_mouse_move(elsewhere(), None, Modifiers::none());
    assert_eq!(
        read(&shell, cx, |s| prowave_studio::keys::focus::scope(
            &s.project, &s.ui
        )),
        Some(Scope::Score)
    );
    key(cx, "alt-up");
    assert_eq!(notes(&shell, cx)[0].pitch, 65);
}

#[gpui::test]
fn the_window_has_its_own_view_and_shares_the_selection(cx: &mut TestAppContext) {
    let mut p = project("Cmaj", &[note(0.0, 1.0, 72)]);
    p.tracks[0].regions[0].len_bars = 32.0;
    let mut s = session(p);
    s.ui.editors.score = true;
    let (shell, cx) = open_session(cx, s, true);
    change(&shell, cx, |_| {});
    let window = layout_of(&shell, cx, Surface::Window);
    let at = window.staff(FIRST, 2.0, C5).expect("in view");
    left(cx, at);
    assert_eq!(notes(&shell, cx).len(), 2);
    assert_eq!(selected(&shell, cx), Some((FIRST, 1)), "one selection");
    // Its keys act on its own view.
    key(cx, "left");
    assert_eq!(selected(&shell, cx), Some((FIRST, 0)));
    change(&shell, cx, |s| s.ui.score.scroll_x = 0.0);
    let over = layout_of(&shell, cx, Surface::Window)
        .staff(FIRST, 1.0, C5)
        .expect("in view");
    cx.simulate_mouse_move(over, None, Modifiers::none());
    cx.simulate_event(ScrollEvent {
        position: over,
        delta: ScrollDelta::Lines(point(0.0, -2.0)),
        ..Default::default()
    });
    cx.run_until_parked();
    let (window_scroll, dock_scroll) = read(&shell, cx, |s| {
        (s.ui.editors.score_view.scroll_x, s.ui.score.scroll_x)
    });
    assert_eq!((window_scroll, dock_scroll), (80.0, 0.0));
    click(cx, "panel:score-editor-window:close");
    assert!(!read(&shell, cx, |s| s.ui.editors.score));
    assert!(!drawn(cx, "score-window"));
}

/// The shell with its floating windows as windows of the desktop.
#[gpui::test]
fn the_score_opens_in_a_window_of_the_desktop(cx: &mut TestAppContext) {
    cx.update(prowave_ui_kit::init);
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let s = session(project("Cmaj", &[note(0.0, 1.0, 72), note(1.0, 1.0, 74)]));
        let shell = Shell::with_menu_bar(s, true, cx).native_panels(cx);
        shell.focus(window, cx);
        shell
    });
    cx.run_until_parked();
    pick(&shell, cx, "Score Editor");
    let panels = shell.read_with(cx, |shell, _| shell.panels().clone());
    let handle = panels
        .read_with(cx, |panels, _| panels.window("score-editor-window"))
        .expect("its window");
    let mut window = VisualTestContext::from_window(handle, cx);
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    let at = layout_of(&shell, &mut window, Surface::Window)
        .head((FIRST, 0))
        .expect("in view");
    left(&mut window, at);
    key(&mut window, "right");
    assert_eq!(selected(&shell, &mut window), Some((FIRST, 1)));
    key(&mut window, "delete");
    assert_eq!(notes(&shell, &mut window).len(), 1);
    assert_eq!(read(&shell, cx, |s| s.project.tracks[0].regions.len()), 1);
}

#[gpui::test]
fn the_score_under_a_resting_pointer_keeps_the_keys_after_one(cx: &mut TestAppContext) {
    let mut s = session(project("Cmaj", &[note(0.0, 1.0, 72)]));
    s.ui.bottom = Bottom::Pane(EditorPane::Score);
    let (shell, cx) = open_session(cx, s, true);
    change(&shell, cx, |_| {});
    let over = staff(&shell, cx, 3.0, 0);
    cx.simulate_mouse_move(over, None, Modifiers::none());
    cx.run_until_parked();
    let hovered = |s: &Session| s.ui.piano_focus;
    assert!(read(&shell, cx, hovered));
    for _ in 0..2 {
        key(cx, "shift");
        cx.run_until_parked();
        assert!(read(&shell, cx, hovered));
    }
}

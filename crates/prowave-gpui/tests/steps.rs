//! The Step Sequencer, the Drummer Editor and the Step Editor as a user drives them: the
//! pointer on their grids, the bar, the Pattern Browser, the keys, the floating windows, and
//! the egui tests of them under their names.

mod support;

use gpui::{px, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use prowave_document::model::{Control, Generator, Note, Project, TrackKind};
use prowave_document::pattern::{DrummerParams, PatternParams};
use prowave_gpui::shell::{EditorPart as Part, EditorSurface as Surface, Shell};
use prowave_studio::editor_pane::Pane;
use prowave_studio::step_editor::values::EditMode;
use prowave_studio::Bottom;
use support::editors::{canvas_of, left, on, open_editors, right, session};
use support::piano::drag;
use support::{change, choose, click, drawn, key, pass, read, undo_steps, UNDO};

/// The width of the row names and the height of a row, and the room over the first one.
const LABEL_W: f32 = 124.0;
const ROW_H: f32 = 24.0;
const TOP: f32 = 4.0;

/// A project with one generated region of four bars, from bar 2, on a track of its own.
fn generated(drummer: bool) -> Project {
    let mut p = Project::empty();
    p.tracks.clear();
    let kind = if drummer {
        TrackKind::Drummer
    } else {
        TrackKind::Instrument
    };
    let t = p.add_track(kind);
    p.add_generated_region(t, drummer, 1.0).expect("a region");
    p.selected_track = t;
    p
}

/// The shell with `pane` docked over the first region of `p`.
fn open_pane(
    cx: &mut TestAppContext,
    p: Project,
    pane: Pane,
) -> (Entity<Shell>, &mut VisualTestContext) {
    let mut s = session(p);
    s.ui.tracks.selected = Some((0, 0));
    s.ui.bottom = Bottom::Pane(pane);
    open_editors(cx, s)
}

fn pattern_editor(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    open_pane(cx, generated(false), Pane::Steps)
}

fn pattern(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> PatternParams {
    read(shell, cx, |s| {
        match &s.project.tracks[0].regions[0].generated {
            Some(g) => match &g.source {
                Generator::Pattern(p) => p.clone(),
                other => panic!("{other:?}"),
            },
            None => panic!("not generated"),
        }
    })
}

fn drummer(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> DrummerParams {
    read(shell, cx, |s| {
        match &s.project.tracks[0].regions[0].generated {
            Some(g) => match &g.source {
                Generator::Drummer(d) => d.clone(),
                other => panic!("{other:?}"),
            },
            None => panic!("not generated"),
        }
    })
}

fn notes(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    read(shell, cx, |s| s.project.tracks[0].regions[0].notes.len())
}

/// The width of a step of the docked grid, of 16.
fn step_w(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> f32 {
    let width = canvas_of(shell, cx, Part::Steps, Surface::Dock).width;
    ((width - LABEL_W - 12.0) / 16.0).clamp(10.0, 64.0)
}

/// The window position of step `step` of row `row`, `down` points under its top.
fn cell(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    row: usize,
    step: usize,
    down: f32,
) -> gpui::Point<gpui::Pixels> {
    let w = step_w(shell, cx);
    let x = LABEL_W + (step as f32 + 0.5) * w;
    on(shell, cx, Part::Steps, x, TOP + row as f32 * ROW_H + down)
}

fn on_steps(shell: &Entity<Shell>, cx: &mut VisualTestContext, row: usize) -> Vec<usize> {
    let pat = pattern(shell, cx);
    (0..16).filter(|k| pat.rows[row].steps[*k] > 0).collect()
}

#[gpui::test]
fn the_step_sequencer_pane_shows_the_pattern_and_close_puts_the_mixer_back(
    cx: &mut TestAppContext,
) {
    let (shell, cx) = pattern_editor(cx);
    assert!(drawn(cx, "editor-header") && drawn(cx, "step-bar"));
    assert!(drawn(cx, "step-mono") && drawn(cx, "step-add-row"));
    click(cx, "editor-close");
    assert!(read(&shell, cx, |s| s.ui.bottom == Bottom::Mixer));
    assert!(!drawn(cx, "step-bar"));
}

#[gpui::test]
fn clicking_an_empty_step_switches_it_on_and_the_notes_follow(cx: &mut TestAppContext) {
    let (shell, cx) = pattern_editor(cx);
    assert_eq!(notes(&shell, cx), 0);
    let steps = undo_steps(&shell, cx);
    // Near the top of the cell: a hard step.
    let at = cell(&shell, cx, 2, 4, 2.0);
    left(cx, at);
    let pat = pattern(&shell, cx);
    assert!(pat.rows[2].steps[4] >= 110, "{}", pat.rows[2].steps[4]);
    assert_eq!(on_steps(&shell, cx, 2), [4]);
    // Four bars of 4/4 loop the one bar of 16 steps four times.
    assert_eq!(notes(&shell, cx), 4);
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    // Near the bottom: soft.
    let at = cell(&shell, cx, 3, 9, ROW_H - 2.0);
    left(cx, at);
    assert!(pattern(&shell, cx).rows[3].steps[9] < 40);
    key(cx, UNDO);
    assert_eq!(on_steps(&shell, cx, 3), [0usize; 0]);
}

#[gpui::test]
fn clicking_a_step_that_is_on_switches_it_off_and_dragging_in_it_sets_its_velocity(
    cx: &mut TestAppContext,
) {
    let (shell, cx) = pattern_editor(cx);
    let at = cell(&shell, cx, 0, 1, ROW_H / 2.0);
    left(cx, at);
    assert!(pattern(&shell, cx).rows[0].steps[1] > 0);
    left(cx, at);
    assert_eq!(
        pattern(&shell, cx).rows[0].steps[1],
        0,
        "a click switched it off"
    );
    assert_eq!(notes(&shell, cx), 0);
    // On again; dragging down inside it makes it softer instead of switching it off.
    let top = cell(&shell, cx, 0, 1, 2.0);
    left(cx, top);
    let loud = pattern(&shell, cx).rows[0].steps[1];
    let steps = undo_steps(&shell, cx);
    let path = [
        cell(&shell, cx, 0, 1, 3.0),
        cell(&shell, cx, 0, 1, 12.0),
        cell(&shell, cx, 0, 1, ROW_H - 1.0),
    ];
    drag(cx, &path, MouseButton::Left);
    let soft = pattern(&shell, cx).rows[0].steps[1];
    assert!(soft > 0 && soft < loud / 2, "{loud} -> {soft}");
    assert_eq!(undo_steps(&shell, cx), steps + 1, "one step of Undo");
}

#[gpui::test]
fn dragging_across_steps_paints_them_and_a_right_drag_clears_them(cx: &mut TestAppContext) {
    let (shell, cx) = pattern_editor(cx);
    let path: Vec<_> = (3..7)
        .map(|k| cell(&shell, cx, 1, k, ROW_H / 2.0))
        .collect();
    drag(cx, &path, MouseButton::Left);
    assert_eq!(on_steps(&shell, cx, 1), [3, 4, 5, 6]);
    drag(cx, &path[1..3], MouseButton::Right);
    assert_eq!(on_steps(&shell, cx, 1), [3, 6]);
    right(cx, path[0]);
    assert_eq!(on_steps(&shell, cx, 1), [6]);
}

fn set_mode(shell: &Entity<Shell>, cx: &mut VisualTestContext, mode: EditMode) {
    change(shell, cx, |s| s.ui.steps.mode = mode);
}

#[gpui::test]
fn the_edit_modes_set_chance_repeat_and_tie_on_steps_that_are_on(cx: &mut TestAppContext) {
    let (shell, cx) = pattern_editor(cx);
    for k in [2, 3] {
        let at = cell(&shell, cx, 0, k, ROW_H / 2.0);
        left(cx, at);
    }
    // Chance: a drag to the bottom of the step lowers it; an empty step is left alone. New
    // Variation appears during the drag, and the grid must not move under the pointer.
    set_mode(&shell, cx, EditMode::Chance);
    let before = canvas_of(&shell, cx, Part::Steps, Surface::Dock).origin;
    let path = [
        cell(&shell, cx, 0, 2, 3.0),
        cell(&shell, cx, 0, 2, 10.0),
        cell(&shell, cx, 0, 2, ROW_H - 4.0),
    ];
    drag(cx, &path, MouseButton::Left);
    let chance = pattern(&shell, cx).rows[0].chance[2];
    assert!(chance < 30, "{chance}");
    assert_eq!(
        canvas_of(&shell, cx, Part::Steps, Surface::Dock).origin,
        before
    );
    let empty = cell(&shell, cx, 0, 7, ROW_H / 2.0);
    left(cx, empty);
    assert_eq!(
        pattern(&shell, cx).rows[0].steps[7],
        0,
        "no step made in this mode"
    );
    assert_eq!(pattern(&shell, cx).rows[0].chance[7], 100);
    // Repeat: each click counts up to 4 and round to 1; a right-click resets.
    set_mode(&shell, cx, EditMode::Repeat);
    let c = cell(&shell, cx, 0, 3, ROW_H / 2.0);
    let seen: Vec<u8> = (0..5)
        .map(|_| {
            left(cx, c);
            // The next press is a click of its own, not the second of a double one.
            pass(cx, 600);
            pattern(&shell, cx).rows[0].repeat[3]
        })
        .collect();
    assert_eq!(seen, [2, 3, 4, 1, 2]);
    right(cx, c);
    assert_eq!(pattern(&shell, cx).rows[0].repeat[3], 1);
    // Tie: a click ties the step to the one before, another unties it.
    set_mode(&shell, cx, EditMode::Tie);
    left(cx, c);
    assert!(pattern(&shell, cx).rows[0].tie[3]);
    // (The chance of step 2 is put back, so it plays.)
    change(&shell, cx, |s| {
        if let Some(g) = s.project.tracks[0].regions[0].generated.as_mut() {
            if let Generator::Pattern(pat) = &mut g.source {
                pat.rows[0].chance[2] = 100;
            }
        }
        s.project.regenerate(0, 0);
    });
    // Steps 2 and 3 are tied: one note a bit longer than two steps' worth, repeated in each
    // of the four bars.
    let len = read(&shell, cx, |s| s.project.tracks[0].regions[0].notes[0].len);
    assert_eq!(notes(&shell, cx), 4);
    assert!(len > 0.25 && len < 0.6, "{len}");
    left(cx, c);
    assert!(!pattern(&shell, cx).rows[0].tie[3]);
    assert_eq!(notes(&shell, cx), 8);
}

#[gpui::test]
fn dragging_a_rows_name_changes_its_pitch_and_it_sounds_while_held(cx: &mut TestAppContext) {
    let (shell, cx) = pattern_editor(cx);
    let before = pattern(&shell, cx).rows[1].pitch;
    let y = TOP + ROW_H * 1.5;
    let at = on(&shell, cx, Part::Steps, 40.0, y);
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    assert_eq!(
        read(&shell, cx, |s| s.ui.steps.held),
        Some(before),
        "it sounds"
    );
    let mut to = at;
    for dy in [8.0, 16.0, 24.0] {
        to = on(&shell, cx, Part::Steps, 40.0, y - dy);
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    let moved = i32::from(pattern(&shell, cx).rows[1].pitch) - i32::from(before);
    assert!((1..=4).contains(&moved), "{moved}");
    assert_eq!(read(&shell, cx, |s| s.ui.steps.held), None, "and it stops");
}

#[gpui::test]
fn a_right_click_on_a_rows_name_offers_to_delete_the_row(cx: &mut TestAppContext) {
    let (shell, cx) = pattern_editor(cx);
    let before = pattern(&shell, cx).rows.clone();
    let at = on(&shell, cx, Part::Steps, 40.0, TOP + ROW_H * 1.5);
    right(cx, at);
    choose(cx, &["Delete Row"]);
    let rows = pattern(&shell, cx).rows;
    assert_eq!(rows.len(), before.len() - 1);
    assert_eq!(rows[1].pitch, before[2].pitch);
    key(cx, UNDO);
    assert_eq!(pattern(&shell, cx).rows.len(), before.len());
}

#[gpui::test]
fn the_bars_buttons_change_the_pattern(cx: &mut TestAppContext) {
    let (shell, cx) = pattern_editor(cx);
    let rows = pattern(&shell, cx).rows.len();
    click(cx, "step-add-row");
    assert_eq!(pattern(&shell, cx).rows.len(), rows + 1);
    click(cx, "step-mono");
    assert!(pattern(&shell, cx).mono);
    click(cx, "step-learn");
    assert!(read(&shell, cx, |s| s.ui.steps.learn));
    click(cx, "step-mode");
    choose(cx, &["Gate"]);
    assert_eq!(read(&shell, cx, |s| s.ui.steps.mode), EditMode::Gate);
    click(cx, "step-convert");
    assert!(read(&shell, cx, |s| {
        s.project.tracks[0].regions[0].generated.is_none()
    }));
    assert!(drawn(cx, "editor-message"), "no Pattern region is left");
}

#[gpui::test]
fn the_browser_puts_a_pattern_in_the_region_and_undo_takes_it_back(cx: &mut TestAppContext) {
    let (shell, cx) = pattern_editor(cx);
    let before = pattern(&shell, cx);
    click(cx, "step-browser");
    assert!(drawn(cx, "step-pattern-browser"));
    click(cx, "step-pattern-browser-factory-1");
    assert_ne!(pattern(&shell, cx), before);
    assert!(notes(&shell, cx) > 0);
    key(cx, UNDO);
    assert_eq!(pattern(&shell, cx), before);
}

#[gpui::test]
fn an_empty_step_sequencer_makes_a_pattern_region(cx: &mut TestAppContext) {
    let mut p = Project::empty();
    p.tracks.clear();
    p.add_track(TrackKind::Instrument);
    let mut s = session(p);
    s.ui.bottom = Bottom::Pane(Pane::Steps);
    let (shell, cx) = open_editors(cx, s);
    assert!(drawn(cx, "editor-message"));
    click(cx, "editor-new-region");
    assert_eq!(read(&shell, cx, |s| s.project.tracks[0].regions.len()), 1);
    assert!(drawn(cx, "step-bar"));
}

/// The floating window over the same region as the docked pane, each with its own view; the
/// keys go to the one pressed last.
#[gpui::test]
fn the_step_sequencer_window_has_its_own_view_and_the_keys(cx: &mut TestAppContext) {
    let mut s = session(generated(false));
    s.ui.tracks.selected = Some((0, 0));
    s.ui.editors.steps = true;
    let (shell, cx) = open_editors(cx, s);
    let canvas = canvas_of(&shell, cx, Part::Steps, Surface::Window);
    let w = ((canvas.width - LABEL_W - 12.0) / 16.0).clamp(10.0, 64.0);
    let at = canvas.window(LABEL_W + 0.5 * w, TOP + ROW_H / 2.0);
    left(cx, at);
    assert_eq!(on_steps(&shell, cx, 0), [0]);
    key(cx, "right");
    key(cx, "right");
    key(cx, "'");
    assert_eq!(on_steps(&shell, cx, 0), [0, 2]);
    click(cx, "step-window-mode");
    choose(cx, &["Chance"]);
    let (window, dock) = read(&shell, cx, |s| {
        (s.ui.editors.step_view.mode, s.ui.steps.mode)
    });
    assert_eq!((window, dock), (EditMode::Chance, EditMode::Velocity));
    click(cx, "panel:step-sequencer-window:close");
    assert!(!drawn(cx, "step-window-bar"));
}

#[gpui::test]
fn the_drummer_pad_sets_complexity_and_loudness_and_the_notes_follow(cx: &mut TestAppContext) {
    let (shell, cx) = open_pane(cx, generated(true), Pane::Session);
    let canvas = canvas_of(&shell, cx, Part::DrummerPad, Surface::Dock);
    let (w, h) = (canvas.width, canvas.height);
    let centre = canvas.window(w / 2.0, h / 2.0);
    left(cx, centre);
    let d = drummer(&shell, cx);
    assert!(
        (48..=52).contains(&d.complexity) && (48..=52).contains(&d.loudness),
        "{d:?}"
    );
    let steps = undo_steps(&shell, cx);
    let past = canvas.window(w + 30.0, -30.0);
    drag(cx, &[centre, past], MouseButton::Left);
    let d = drummer(&shell, cx);
    assert_eq!(
        (d.complexity, d.loudness),
        (100, 100),
        "dragged past the corner"
    );
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    let busy = notes(&shell, cx);
    let past = canvas.window(-30.0, h + 30.0);
    drag(cx, &[centre, past], MouseButton::Left);
    let d = drummer(&shell, cx);
    assert_eq!((d.complexity, d.loudness), (0, 0));
    assert!(
        notes(&shell, cx) < busy,
        "a simple, soft drummer plays less ({} vs {busy})",
        notes(&shell, cx)
    );
}

#[gpui::test]
fn both_editors_draw_at_small_sizes_without_trouble(cx: &mut TestAppContext) {
    for drummer in [false, true] {
        let pane = if drummer { Pane::Session } else { Pane::Steps };
        let (_, cx) = open_pane(cx, generated(drummer), pane);
        for (w, h) in [(1000.0, 420.0), (640.0, 300.0), (300.0, 200.0)] {
            cx.simulate_resize(gpui::size(px(w), px(h)));
            cx.run_until_parked();
        }
    }
}

/// An instrument track whose region has two notes and a modulation control.
fn melody() -> Project {
    let mut p = Project::empty();
    p.tracks.clear();
    let t = p.add_track(TrackKind::Instrument);
    let r = p.add_midi_region(t, 0.0, 1.0).expect("a region");
    let region = &mut p.tracks[t].regions[r];
    region.notes = vec![
        Note {
            len: 0.25,
            pitch: 60,
            vel: 100,
            ..Note::default()
        },
        Note {
            start: 0.5,
            len: 0.25,
            pitch: 64,
            vel: 100,
            ..Note::default()
        },
    ];
    region.controls = vec![Control {
        start: 0.0,
        num: 1,
        val: 64,
        chan: 0,
    }];
    p.selected_track = t;
    p
}

fn step_lanes(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    let mut s = session(melody());
    s.ui.tracks.selected = Some((0, 0));
    s.ui.step_lanes.open = true;
    open_editors(cx, s)
}

#[gpui::test]
fn the_window_draws_and_a_click_sets_a_step(cx: &mut TestAppContext) {
    let (shell, cx) = step_lanes(cx);
    assert!(drawn(cx, "step-lanes"));
    assert_eq!(read(&shell, cx, |s| s.ui.step_lanes.lanes.len()), 3);
    let canvas = canvas_of(&shell, cx, Part::Lanes, Surface::Window);
    let steps = undo_steps(&shell, cx);
    // The third step of the first lane: E3's, which is over C3's.
    let at = canvas.window(130.0 + 16.0 * 2.5, 6.0);
    left(cx, at);
    let count = |shell: &Entity<Shell>, cx: &mut VisualTestContext| notes(shell, cx);
    assert_eq!(
        count(&shell, cx),
        2,
        "the note there takes the new velocity"
    );
    let at = canvas.window(130.0 + 16.0 * 5.5, 6.0);
    left(cx, at);
    assert_eq!(count(&shell, cx), 3);
    assert_eq!(undo_steps(&shell, cx), steps + 2);
    right(cx, at);
    assert_eq!(count(&shell, cx), 2);
    // Its × takes a lane out of the window.
    let at = canvas.window(130.0 - 10.0, 24.0);
    left(cx, at);
    assert_eq!(read(&shell, cx, |s| s.ui.step_lanes.lanes.len()), 2);
    click(cx, "lanes-add");
    choose(cx, &["Volume"]);
    assert_eq!(read(&shell, cx, |s| s.ui.step_lanes.lanes.len()), 3);
}

#[gpui::test]
fn dragging_in_a_lane_sets_a_controller_step_by_step_in_one_undo(cx: &mut TestAppContext) {
    let (shell, cx) = step_lanes(cx);
    let canvas = canvas_of(&shell, cx, Part::Lanes, Surface::Window);
    let steps = undo_steps(&shell, cx);
    // The third lane is the Modulation: from its second step to its fifth.
    let y = 48.0 * 2.0 + 24.0;
    let path = [
        canvas.window(130.0 + 16.0 * 1.5, y),
        canvas.window(130.0 + 16.0 * 4.5, y),
    ];
    drag(cx, &path, MouseButton::Left);
    let controls = read(&shell, cx, |s| {
        s.project.tracks[0].regions[0].controls.len()
    });
    assert!(controls >= 3, "{controls}");
    assert_eq!(undo_steps(&shell, cx), steps + 1);
}

const SAVE_PATTERN: &str = if cfg!(target_os = "macos") {
    "cmd-shift-p"
} else {
    "ctrl-shift-p"
};

#[gpui::test]
fn a_saved_pattern_is_listed_in_the_browser_and_deleted_there(cx: &mut TestAppContext) {
    let (shell, cx) = pattern_editor(cx);
    let at = cell(&shell, cx, 0, 0, ROW_H / 2.0);
    left(cx, at);
    let saved = pattern(&shell, cx);
    key(cx, SAVE_PATTERN);
    assert!(drawn(cx, "naming"));
    cx.simulate_input("Mine");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    click(cx, "step-browser");
    assert!(drawn(cx, "step-pattern-browser-saved-0"));
    // The Browser takes room at the left: the grid has moved.
    let at = cell(&shell, cx, 0, 0, ROW_H / 2.0);
    left(cx, at);
    assert_ne!(pattern(&shell, cx), saved);
    click(cx, "step-pattern-browser-saved-0");
    assert_eq!(pattern(&shell, cx), saved);
    support::right_click(cx, "step-pattern-browser-saved-0");
    choose(cx, &["Delete"]);
    assert!(!drawn(cx, "step-pattern-browser-saved-0"));
}

#[gpui::test]
fn a_shift_click_stretches_the_selection(cx: &mut TestAppContext) {
    let (shell, cx) = pattern_editor(cx);
    let at = cell(&shell, cx, 0, 2, ROW_H / 2.0);
    left(cx, at);
    let far = cell(&shell, cx, 2, 5, ROW_H / 2.0);
    cx.simulate_mouse_move(far, None, Modifiers::none());
    cx.simulate_mouse_down(far, MouseButton::Left, Modifiers::shift());
    cx.simulate_mouse_up(far, MouseButton::Left, Modifiers::shift());
    let selected = read(&shell, cx, |s| {
        prowave_studio::step_editor::grid::selected(&s.ui)
    });
    assert_eq!(selected, ((0, 2), (2, 5)));
}

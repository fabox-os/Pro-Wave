//! The Piano Roll's tools, lane and keys: the egui app's tests of it, under their names.

mod support;

use gpui::{px, Modifiers, MouseButton, TestAppContext};
use prowave_app::shell::PianoSurface;
use prowave_studio::piano_lane::LaneParam;
use prowave_studio::piano_roll::Tool;
use prowave_studio::tracks_area::Snap;
use prowave_studio::{menus, note_select};
use prowave_ui_kit::Metrics;
use support::piano::{at, drag, elsewhere, lane_at, layout, notes, open_piano, project};
use support::{change, key, read, run_for, undo_steps, SELECT_ALL, UNDO};

const COPY: &str = if cfg!(target_os = "macos") {
    "cmd-c"
} else {
    "ctrl-c"
};
const CUT: &str = if cfg!(target_os = "macos") {
    "cmd-x"
} else {
    "ctrl-x"
};
const PASTE: &str = if cfg!(target_os = "macos") {
    "cmd-v"
} else {
    "ctrl-v"
};

#[gpui::test]
fn the_brush_paints_along_the_drag(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    change(&shell, cx, |s| {
        s.ui.piano.tool = Tool::Brush;
        s.ui.tracks.snap = Snap::Beat;
    });
    let steps = undo_steps(&shell, cx);
    let path = [
        at(&shell, cx, 0.1, 64),
        at(&shell, cx, 1.4, 64),
        at(&shell, cx, 3.5, 64),
    ];
    drag(cx, &path, MouseButton::Left);
    let mut starts: Vec<f32> = notes(&shell, cx)
        .iter()
        .filter(|n| n.pitch == 64)
        .map(|n| n.start)
        .collect();
    starts.sort_by(f32::total_cmp);
    assert_eq!(starts, [0.0, 1.0, 2.0, 3.0]);
    assert_eq!(undo_steps(&shell, cx), steps + 1, "one gesture, one step");
}

#[gpui::test]
fn the_velocity_tool_drags_a_notes_velocity(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    change(&shell, cx, |s| s.ui.piano.tool = Tool::Velocity);
    let from = at(&shell, cx, 1.0, 60);
    drag(
        cx,
        &[from, from - gpui::point(px(0.0), px(30.0))],
        MouseButton::Left,
    );
    let notes = notes(&shell, cx);
    assert_eq!(notes.len(), 1);
    assert_eq!((notes[0].vel, notes[0].pitch), (110, 60));
}

#[gpui::test]
fn a_controller_is_drawn_and_erased_in_the_lane(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    change(&shell, cx, |s| {
        s.ui.piano.lane.param = LaneParam::Control(11)
    });
    let lane = layout(&shell, cx).areas.lane;
    let path = [
        lane_at(&shell, cx, 0.1, lane.h - 1.0),
        lane_at(&shell, cx, 1.0, lane.h / 2.0),
        lane_at(&shell, cx, 2.0, 1.0),
    ];
    let rev = read(&shell, cx, |s| s.project.song_rev);
    drag(cx, &path, MouseButton::Left);
    let values = |s: &prowave_studio::session::Session| -> Vec<u16> {
        s.project.tracks[0].regions[0]
            .controls
            .iter()
            .filter(|c| c.num == 11)
            .map(|c| c.val)
            .collect()
    };
    let drawn = read(&shell, cx, values);
    assert!(drawn.len() > 8, "{drawn:?}");
    assert!(drawn.windows(2).all(|w| w[0] <= w[1]), "a rising line");
    assert_eq!(drawn.last(), Some(&127));
    assert!(
        read(&shell, cx, |s| s.project.song_rev) > rev,
        "the engine is told"
    );
    let on = lane_at(&shell, cx, 2.0, 1.0);
    drag(cx, &[on], MouseButton::Right);
    assert!(read(&shell, cx, values).len() < drawn.len());
}

/// Command+A after a click in the Piano Roll selects its notes even once the pointer has left
/// it (Logic's key focus), and a click in the Tracks area gives the keys back.
#[gpui::test]
fn command_a_selects_every_note_after_a_click_in_the_editor(cx: &mut TestAppContext) {
    let mut p = project();
    p.tracks[0].regions[0]
        .notes
        .push(prowave_document::model::Note {
            start: 3.0,
            len: 1.0,
            pitch: 67,
            vel: 80,
            ..Default::default()
        });
    let (shell, cx) = open_piano(cx, p);
    let on_note = at(&shell, cx, 1.0, 60);
    cx.simulate_mouse_move(on_note, None, Modifiers::none());
    cx.simulate_click(on_note, Modifiers::none());
    assert_eq!(read(&shell, cx, |s| s.ui.piano.selected.clone()), [0]);
    cx.simulate_mouse_move(elsewhere(), None, Modifiers::none());
    assert!(
        read(&shell, cx, |s| s.ui.piano_focus),
        "the editor keeps key focus"
    );
    key(cx, SELECT_ALL);
    assert_eq!(read(&shell, cx, |s| s.ui.piano.selected.clone()), [0, 1]);
    // The menu bar's Edit entries act on the notes too.
    assert!(read(&shell, cx, |s| menus::enabled(
        "Deselect All",
        &s.project,
        &s.ui
    )));
    change(&shell, cx, |s| {
        menus::apply("Deselect All", &mut s.project, &mut s.ui);
    });
    assert!(read(&shell, cx, |s| s.ui.piano.selected.is_empty()));
    change(&shell, cx, |s| {
        menus::apply("Select All", &mut s.project, &mut s.ui);
    });
    assert_eq!(read(&shell, cx, |s| s.ui.piano.selected.clone()), [0, 1]);
    assert!(read(&shell, cx, |s| s.ui.tracks.selected.is_some()));
    // A press in the Tracks area takes the keys back.
    support::click(cx, "ruler");
    assert!(read(&shell, cx, |s| !s.ui.piano.key_focus && !s.ui.piano_focus));
}

#[gpui::test]
fn without_key_focus_command_a_is_left_to_the_tracks(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    cx.simulate_mouse_move(elsewhere(), None, Modifiers::none());
    key(cx, SELECT_ALL);
    assert!(read(&shell, cx, |s| s.ui.piano.selected.is_empty()));
    assert!(!read(&shell, cx, |s| s.ui.piano_focus));
    change(&shell, cx, |s| {
        assert!(!note_select::menu("Select All", &mut s.ui));
    });
}

#[gpui::test]
fn notes_are_copied_and_pasted_at_the_playhead(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    let on_note = at(&shell, cx, 1.0, 60);
    cx.simulate_mouse_move(on_note, None, Modifiers::none());
    cx.simulate_click(on_note, Modifiers::none());
    key(cx, COPY);
    change(&shell, cx, |s| s.project.position_beats = 4.0);
    key(cx, PASTE);
    let now = notes(&shell, cx);
    assert_eq!(now.len(), 2);
    assert_eq!((now[1].start, now[1].pitch), (4.0, 60));
    key(cx, CUT);
    assert_eq!(notes(&shell, cx).len(), 1);
    key(cx, UNDO);
    assert_eq!(notes(&shell, cx).len(), 2, "the cut is one step");
}

#[gpui::test]
fn a_click_draws_a_note_and_one_undo_takes_it_back(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    let steps = undo_steps(&shell, cx);
    let empty = at(&shell, cx, 4.0, 64);
    cx.simulate_mouse_move(empty, None, Modifiers::none());
    cx.simulate_click(empty, Modifiers::none());
    let now = notes(&shell, cx);
    assert_eq!(now.len(), 2);
    assert_eq!((now[1].start, now[1].pitch), (4.0, 64));
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    key(cx, UNDO);
    assert_eq!(notes(&shell, cx).len(), 1);
}

#[gpui::test]
fn a_note_is_moved_and_resized_in_one_step_each(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    change(&shell, cx, |s| s.ui.tracks.snap = Snap::Beat);
    let steps = undo_steps(&shell, cx);
    let from = at(&shell, cx, 1.0, 60);
    let to = at(&shell, cx, 3.0, 62);
    drag(cx, &[from, to], MouseButton::Left);
    let now = notes(&shell, cx);
    assert_eq!((now[0].start, now[0].pitch, now[0].len), (2.0, 62, 2.0));
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    // Its right edge.
    let end = at(&shell, cx, 3.95, 62);
    let longer = at(&shell, cx, 5.0, 62);
    drag(cx, &[end, longer], MouseButton::Left);
    let now = notes(&shell, cx);
    assert_eq!((now[0].start, now[0].pitch), (2.0, 62));
    assert_eq!(now[0].len, 3.0);
    assert_eq!(undo_steps(&shell, cx), steps + 2);
    key(cx, UNDO);
    key(cx, UNDO);
    let back = notes(&shell, cx);
    assert_eq!((back[0].start, back[0].pitch, back[0].len), (0.0, 60, 2.0));
}

#[gpui::test]
fn a_rubber_band_selects_and_the_keys_nudge_and_delete(cx: &mut TestAppContext) {
    let mut p = project();
    for (start, pitch) in [(2.0, 64), (4.0, 67), (6.0, 55)] {
        p.tracks[0].regions[0]
            .notes
            .push(prowave_document::model::Note {
                start,
                len: 1.0,
                pitch,
                vel: 80,
                ..Default::default()
            });
    }
    let (shell, cx) = open_piano(cx, p);
    let from = at(&shell, cx, 5.5, 70);
    let to = at(&shell, cx, 0.5, 59);
    drag(cx, &[from, to], MouseButton::Left);
    let mut chosen = read(&shell, cx, |s| s.ui.piano.selected.clone());
    chosen.sort_unstable();
    assert_eq!(chosen, [0, 1, 2]);
    assert_eq!(undo_steps(&shell, cx), 0, "selecting is not an edit");
    key(cx, "up");
    let now = notes(&shell, cx);
    assert_eq!(
        now.iter().map(|n| n.pitch).collect::<Vec<_>>(),
        [61, 65, 68, 55]
    );
    key(cx, "delete");
    assert_eq!(notes(&shell, cx).len(), 1);
    key(cx, UNDO);
    assert_eq!(notes(&shell, cx).len(), 4);
}

#[gpui::test]
fn the_right_button_deletes_a_note(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    let on_note = at(&shell, cx, 1.0, 60);
    drag(cx, &[on_note], MouseButton::Right);
    assert!(notes(&shell, cx).is_empty());
    assert_eq!(undo_steps(&shell, cx), 1);
}

#[gpui::test]
fn a_drag_survives_the_playhead_and_other_views_being_drawn(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    change(&shell, cx, |s| {
        s.ui.tracks.snap = Snap::Beat;
        s.project.playing = true;
    });
    let from = at(&shell, cx, 1.0, 60);
    let half = at(&shell, cx, 2.0, 61);
    let to = at(&shell, cx, 3.0, 62);
    cx.simulate_mouse_move(from, None, Modifiers::none());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(half, MouseButton::Left, Modifiers::none());
    // Ticks draw the Tracks area, the Mixer's window and the playhead meanwhile.
    run_for(cx, 5);
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    run_for(cx, 5);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    let now = notes(&shell, cx);
    assert_eq!(now.len(), 1);
    assert_eq!(now[0].pitch, 62);
}

const PIANO_WINDOW: &str = if cfg!(target_os = "macos") {
    "cmd-4"
} else {
    "ctrl-4"
};

/// Window > Piano Roll floats an editor of its own, with its own zoom and tool, over the
/// docked one's region and notes.
#[gpui::test]
fn the_floating_window_edits_the_same_region_with_its_own_view(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    change(&shell, cx, |s| s.ui.tracks.snap = Snap::Beat);
    key(cx, PIANO_WINDOW);
    change(&shell, cx, |_| {});
    assert!(read(&shell, cx, |s| s.ui.editors.piano));
    assert!(support::drawn(cx, "piano-window"));
    let beat_px = read(&shell, cx, |s| s.ui.piano.beat_px);
    let l = support::piano::layout_of(&shell, cx, PianoSurface::Window);
    let note = l.at(4.0, 64);
    cx.simulate_mouse_move(note, None, Modifiers::none());
    assert!(read(&shell, cx, |s| s.ui.editors.piano_focused));
    cx.simulate_click(note, Modifiers::none());
    let now = notes(&shell, cx);
    assert_eq!(now.len(), 2);
    assert_eq!((now[1].start, now[1].pitch), (4.0, 64));
    assert_eq!(undo_steps(&shell, cx), 1);
    // The pencil key sets the window's tool, not the docked one's.
    key(cx, "p");
    let tools = read(&shell, cx, |s| {
        (s.ui.piano.tool, s.ui.editors.piano_view.tool)
    });
    assert_eq!(tools.1, Tool::Pencil);
    assert_eq!(tools.0, Tool::Pointer);
    assert_eq!(read(&shell, cx, |s| s.ui.piano.beat_px), beat_px);
    key(cx, PIANO_WINDOW);
    change(&shell, cx, |_| {});
    assert!(!read(&shell, cx, |s| s.ui.editors.piano));
    assert!(!support::drawn(cx, "piano-window"));
    assert_eq!(notes(&shell, cx).len(), 2);
}

#[gpui::test]
fn the_roll_keeps_to_the_metrics(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    let m = cx.update(|_, cx| *cx.global::<Metrics>());
    let l = layout(&shell, cx);
    let a = l.areas;
    assert_eq!(a.keys.w, m.piano_keys_w);
    assert_eq!(a.ruler.h, m.piano_ruler_h);
    assert_eq!(a.strip.h, m.piano_strip_h);
    assert_eq!(a.grid.x, a.keys.x + a.keys.w);
    assert!((m.piano_lane_min_h..=m.piano_lane_max_h).contains(&a.lane.h));
    let tabs = support::bounds(cx, "editor-tabs");
    assert_eq!(f32::from(tabs.size.height), m.piano_tab_h * l.point);
    let inspector = support::bounds(cx, "piano-inspector");
    assert_eq!(
        f32::from(inspector.size.width),
        m.piano_inspector_w * l.point
    );
    // The roll fills the editor beside the inspector and under the bars.
    let roll = support::bounds(cx, "piano-roll");
    let editor = support::bounds(cx, "piano-editor");
    assert_eq!(roll.left(), inspector.right());
    assert_eq!(roll.right(), editor.right());
    assert_eq!(roll.bottom(), editor.bottom());
}

/// Every editor tab is there. The name is from before the other editors were ported: their
/// tabs now light up for the region they show and do nothing else, as in the egui app.
#[gpui::test]
fn the_tabs_of_other_editors_say_they_are_not_here_yet(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    for tab in ["steps-tab", "drummer-tab", "smart-tempo-tab"] {
        support::click(cx, tab);
        assert_eq!(support::status(&shell, cx), "");
        assert!(support::drawn(cx, "piano-roll"));
    }
    support::click(cx, "score-tab");
    // The Score Editor is here.
    assert!(read(&shell, cx, |s| s.ui.score_tab));
    assert!(support::drawn(cx, "score-sheet"));
    support::click(cx, "piano-roll-tab");
    assert!(support::drawn(cx, "piano-roll"));
}

#[gpui::test]
fn the_step_input_keyboard_enters_notes_at_the_playhead(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    change(&shell, cx, |s| {
        s.project.position_beats = 4.0;
        s.ui.key_commands.memory.step_input.open = true;
    });
    support::click(cx, "step-e");
    let now = notes(&shell, cx);
    assert_eq!(now.len(), 2);
    assert_eq!((now[1].start, now[1].pitch), (4.0, 64));
    assert_eq!(read(&shell, cx, |s| s.project.position_beats), 4.25);
    assert_eq!(undo_steps(&shell, cx), 1);
}

#[gpui::test]
fn the_keys_sound_while_held(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    let l = layout(&shell, cx);
    let on_key = |pitch| l.window(l.areas.keys.x + 10.0, l.geo.y_of(pitch) + 2.0);
    cx.simulate_mouse_move(on_key(62), None, Modifiers::none());
    cx.simulate_mouse_down(on_key(62), MouseButton::Left, Modifiers::none());
    assert_eq!(read(&shell, cx, |s| s.ui.piano.held), Some(62));
    // A drag down the keys is a glissando.
    cx.simulate_mouse_move(on_key(60), MouseButton::Left, Modifiers::none());
    assert_eq!(read(&shell, cx, |s| s.ui.piano.held), Some(60));
    cx.simulate_mouse_up(on_key(60), MouseButton::Left, Modifiers::none());
    assert_eq!(read(&shell, cx, |s| s.ui.piano.held), None);
    assert_eq!(undo_steps(&shell, cx), 0, "playing a key is not an edit");
}

#[gpui::test]
fn the_menus_and_the_inspector_edit_the_notes_in_one_step(cx: &mut TestAppContext) {
    let mut p = project();
    p.tracks[0].regions[0].notes[0].start = 0.1;
    let (shell, cx) = open_piano(cx, p);
    let start =
        |s: &prowave_studio::session::Session| s.project.tracks[0].regions[0].notes[0].start;
    support::click(cx, "q-time");
    assert_eq!(read(&shell, cx, start), 0.0);
    assert_eq!(undo_steps(&shell, cx), 1);
    // The velocity slider of the inspector, dragged.
    let velocity = notes(&shell, cx)[0].vel;
    let from = support::center(cx, "velocity");
    let to = from + gpui::point(px(-40.0), px(0.0));
    drag(cx, &[from, to], MouseButton::Left);
    assert_eq!(read(&shell, cx, |s| s.ui.piano.selected.len()), 0);
    assert_eq!(
        notes(&shell, cx)[0].vel,
        velocity,
        "nothing chosen: for new notes"
    );
    assert!(read(&shell, cx, |s| s.ui.piano.new_velocity) < velocity);
    // Edit > Delete greys until a note is chosen; Functions > Note Repeat too.
    let on_note = at(&shell, cx, 1.0, 60);
    cx.simulate_mouse_move(on_note, None, Modifiers::none());
    cx.simulate_click(on_note, Modifiers::none());
    support::click(cx, "editor-functions");
    support::choose(cx, &["Note Repeat", "1/8 Note"]);
    assert_eq!(notes(&shell, cx).len(), 4);
    assert_eq!(undo_steps(&shell, cx), 2);
    support::click(cx, "editor-view");
    let beat_px = read(&shell, cx, |s| s.ui.piano.beat_px);
    support::choose(cx, &["Zoom In"]);
    assert_eq!(read(&shell, cx, |s| s.ui.piano.beat_px), beat_px * 1.25);
    support::click(cx, "lane-param");
    support::choose(cx, &["Modulation"]);
    assert_eq!(
        read(&shell, cx, |s| s.ui.piano.lane.param),
        LaneParam::Control(1)
    );
    assert_eq!(undo_steps(&shell, cx), 2, "view changes are not edits");
}

#[gpui::test]
fn the_time_handles_stretch_the_chosen_notes(cx: &mut TestAppContext) {
    let mut p = project();
    p.tracks[0].regions[0]
        .notes
        .push(prowave_document::model::Note {
            start: 2.0,
            len: 2.0,
            pitch: 64,
            vel: 80,
            ..Default::default()
        });
    let (shell, cx) = open_piano(cx, p);
    change(&shell, cx, |s| {
        s.ui.tracks.snap = Snap::Beat;
        s.ui.piano.selected = vec![0, 1];
    });
    let l = layout(&shell, cx);
    let on_strip = |beat: f32| l.window(l.geo.x_of(beat), l.areas.strip.y + l.areas.strip.h / 2.0);
    // The end handle, from beat 4 to beat 8: twice as long.
    drag(cx, &[on_strip(4.0), on_strip(8.0)], MouseButton::Left);
    let now = notes(&shell, cx);
    assert_eq!((now[1].start, now[1].len), (4.0, 4.0));
    assert_eq!(undo_steps(&shell, cx), 1);
}

#[gpui::test]
fn the_wheel_scrolls_and_zooms_the_roll(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    let over = at(&shell, cx, 2.0, 60);
    cx.simulate_mouse_move(over, None, Modifiers::none());
    let view = |s: &prowave_studio::session::Session| (s.ui.piano.scroll_y, s.ui.piano.beat_px);
    let before = read(&shell, cx, view);
    let wheel = |cx: &mut gpui::VisualTestContext, modifiers| {
        cx.simulate_event(gpui::ScrollEvent {
            position: over,
            delta: gpui::ScrollDelta::Lines(gpui::point(0.0, -2.0)),
            modifiers,
            ..Default::default()
        });
    };
    wheel(cx, Modifiers::none());
    assert_eq!(read(&shell, cx, view).0, before.0 + 80.0);
    let command = cx.update(|_, cx| Modifiers::secondary_key(cx));
    wheel(cx, command);
    assert!(read(&shell, cx, view).1 < before.1);
}

#[gpui::test]
fn an_editor_closed_during_a_drag_lets_undo_work_again(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    change(&shell, cx, |s| s.ui.tracks.snap = Snap::Beat);
    let from = at(&shell, cx, 1.0, 60);
    let to = at(&shell, cx, 3.0, 60);
    cx.simulate_mouse_move(from, None, Modifiers::none());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    change(&shell, cx, |s| {
        s.ui.bottom = prowave_studio::Bottom::Mixer;
    });
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    change(&shell, cx, |_| {});
    assert_eq!(notes(&shell, cx)[0].start, 2.0);
    assert_eq!(undo_steps(&shell, cx), 1);
    key(cx, UNDO);
    assert_eq!(notes(&shell, cx)[0].start, 0.0);
}

/// GPUI takes the pointer for gone once a key is pressed, until it moves; the editor under it
/// still has the keys.
#[gpui::test]
fn the_editor_under_a_resting_pointer_keeps_the_keys_after_one(cx: &mut TestAppContext) {
    let (shell, cx) = open_piano(cx, project());
    let over = at(&shell, cx, 3.0, 62);
    cx.simulate_mouse_move(over, None, Modifiers::none());
    cx.run_until_parked();
    assert!(read(&shell, cx, |s| s.ui.piano_focus && !s.ui.piano.key_focus));
    change(&shell, cx, |s| s.ui.piano.selected = vec![0]);
    for _ in 0..3 {
        key(cx, "up");
        cx.run_until_parked();
    }
    assert_eq!(notes(&shell, cx)[0].pitch, 63);
    assert!(read(&shell, cx, |s| s.ui.piano_focus));
}

//! The List Editors through GPUI's test context: the Event, Tempo and Signature tables, their
//! keys, menus and filters, and the pointer gestures on their values. The tests named as the
//! egui app's are do what those do.

mod support;

use gpui::{px, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, VisualTestContext};
use gpui::{App, Entity, TestAppContext};
use prowave_document::event_edit::Source;
use prowave_document::model::{Note, Project};
use prowave_gpui::shell::Shell;
use prowave_studio::event_list::{shown_events, ListTab};
use prowave_studio::session::Session;
use prowave_ui_kit::Table;
use support::*;

/// The demo song with the first region of the first track selected and the lists open.
fn open_lists(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    let mut session = prowave_gpui::scenes::session();
    session.replace(Project::demo(), None);
    session.ui.tracks.selected = Some((0, 0));
    session.ui.show_lists = true;
    let (shell, cx) = open_session(cx, session, true);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (shell, cx)
}

fn double_click(cx: &mut VisualTestContext, name: &str) {
    let at = center(cx, name);
    for click_count in [1, 2] {
        cx.simulate_event(MouseDownEvent {
            position: at,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(MouseUpEvent {
            position: at,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count,
        });
    }
}

fn notes(s: &Session) -> Vec<(f32, u8, u8)> {
    let notes = &s.project.tracks[0].regions[0].notes;
    notes.iter().map(|n| (n.start, n.pitch, n.vel)).collect()
}

/// The note the list's row `row` is, which in the demo every first row is.
fn note_of(s: &Session, row: usize) -> usize {
    match shown_events(&s.project, &s.ui)[row].at.1 {
        Source::Note(k) => k,
        Source::Control(..) => panic!("row {row} is no note"),
    }
}

#[gpui::test]
fn a_value_is_dragged_and_an_event_deleted_in_the_list(cx: &mut TestAppContext) {
    let (shell, cx) = open_lists(cx);
    let k = read(&shell, cx, |s| note_of(s, 0));
    let before = read(&shell, cx, notes);
    drag_up(cx, "events:0:6", -40.0);
    assert_eq!(read(&shell, cx, notes)[k].2, before[k].2 - 10);
    assert_eq!(undo_steps(&shell, cx), 1, "a drag is one step");
    hover(cx, "events:0:6");
    cx.simulate_keystrokes("delete");
    assert_eq!(read(&shell, cx, notes).len(), before.len() - 1);
    assert_eq!(undo_steps(&shell, cx), 2);
}

#[gpui::test]
fn keys_select_copy_paste_and_delete_events(cx: &mut TestAppContext) {
    let (shell, cx) = open_lists(cx);
    hover(cx, "events:1:3");
    let count = read(&shell, cx, notes).len();
    let all = read(&shell, cx, |s| {
        let shown = shown_events(&s.project, &s.ui);
        shown.iter().filter(|e| !e.dim).count()
    });
    key(cx, SELECT_ALL);
    assert_eq!(read(&shell, cx, |s| s.ui.lists.selected.len()), all);
    key(
        cx,
        if cfg!(target_os = "macos") {
            "cmd-c"
        } else {
            "ctrl-c"
        },
    );
    assert_eq!(read(&shell, cx, |s| s.ui.lists.clipboard.len()), all);
    change(&shell, cx, |s| {
        let p = &mut s.project;
        p.position_beats = p.region_start_beats(&p.tracks[0].regions[0]) + 4.0;
    });
    key(
        cx,
        if cfg!(target_os = "macos") {
            "cmd-v"
        } else {
            "ctrl-v"
        },
    );
    assert_eq!(read(&shell, cx, notes).len(), count * 2);
    assert_eq!(
        read(&shell, cx, |s| s.ui.lists.selected.len()),
        all,
        "what was pasted is selected"
    );
    key(cx, "delete");
    assert_eq!(read(&shell, cx, notes).len(), count);
    assert_eq!(read(&shell, cx, |s| s.ui.lists.selected.len()), 0);
}

#[gpui::test]
fn a_double_click_types_a_value_and_every_tab_draws(cx: &mut TestAppContext) {
    let (shell, cx) = open_lists(cx);
    let k = read(&shell, cx, |s| note_of(s, 0));
    double_click(cx, "events:0:6");
    cx.simulate_input("33");
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&shell, cx, notes)[k].2, 33);

    for (name, tab, row) in [
        ("list-markers", ListTab::Markers, None),
        ("list-tempo", ListTab::Tempo, Some("tempo:0:0")),
        ("list-signature", ListTab::Signature, Some("signature:0:0")),
    ] {
        click(cx, name);
        assert_eq!(read(&shell, cx, |s| s.ui.lists.tab), tab);
        if let Some(row) = row {
            assert!(drawn(cx, row), "{row}");
        }
    }
    change(&shell, cx, |s| {
        s.ui.lists.tab = ListTab::Events;
        (s.ui.lists.time_positions, s.ui.lists.end_positions) = (true, true);
    });
    assert!(drawn(cx, "events:0:7"));
}

#[gpui::test]
fn a_drag_on_one_of_several_selected_events_changes_them_all(cx: &mut TestAppContext) {
    let (shell, cx) = open_lists(cx);
    let at = read(&shell, cx, |s| [note_of(s, 0), note_of(s, 1)]);
    let before = read(&shell, cx, notes);
    click(cx, "events:0:3");
    let second = center(cx, "events:1:3");
    cx.simulate_click(second, Modifiers::shift());
    assert_eq!(read(&shell, cx, |s| s.ui.lists.selected.len()), 2);
    drag_up(cx, "events:1:6", 8.0);
    for k in at {
        assert_eq!(read(&shell, cx, notes)[k].2, before[k].2 + 2, "note {k}");
    }
    assert_eq!(read(&shell, cx, |s| s.ui.lists.selected.len()), 2);
    assert_eq!(undo_steps(&shell, cx), 1);
    // A press and release with no drag selects the one row.
    click(cx, "events:1:6");
    assert_eq!(read(&shell, cx, |s| s.ui.lists.selected.len()), 1);
    // A drag on a row that is not selected selects it alone and changes only it.
    let now = read(&shell, cx, notes);
    drag_up(cx, "events:0:6", 4.0);
    assert_eq!(read(&shell, cx, notes)[at[0]].2, now[at[0]].2 + 1);
    assert_eq!(read(&shell, cx, notes)[at[1]].2, now[at[1]].2);
    assert_eq!(read(&shell, cx, |s| s.ui.lists.selected.len()), 1);
}

#[gpui::test]
fn the_type_buttons_the_menus_and_the_header_work(cx: &mut TestAppContext) {
    let (shell, cx) = open_lists(cx);
    let count = read(&shell, cx, notes).len();
    // Notes hidden: no rows.
    click(cx, "list-filter-0");
    assert!(!drawn(cx, "events:0:0"));
    click(cx, "list-filter-0");
    assert!(drawn(cx, "events:0:0"));

    click(cx, "list-add");
    assert_eq!(read(&shell, cx, notes).len(), count + 1);
    click(cx, "list-edit");
    choose(cx, &["Undo"]);
    assert_eq!(read(&shell, cx, notes).len(), count);

    click(cx, "list-edit");
    choose(cx, &["Select All"]);
    assert!(read(&shell, cx, |s| !s.ui.lists.selected.is_empty()));
    click(cx, "list-view");
    choose(cx, &["Show Positions as Time"]);
    assert!(read(&shell, cx, |s| s.ui.lists.time_positions));
    click(cx, "list-view");
    choose(cx, &["Show Lengths as End Positions"]);
    assert!(read(&shell, cx, |s| s.ui.lists.end_positions));

    let follow = read(&shell, cx, |s| s.ui.lists.follow);
    click(cx, "list-catch");
    assert_eq!(read(&shell, cx, |s| s.ui.lists.follow), !follow);

    // The SysEx button asks for its window, and Insert puts the message in the region.
    click(cx, "list-sysex");
    click(cx, "sysex-bytes");
    cx.simulate_input("F0 7E F7");
    click(cx, "sysex-insert");
    assert_eq!(read(&shell, cx, |s| s.ui.sysex_entry.clone()), None);
    let shown = read(&shell, cx, |s| {
        shown_events(&s.project, &s.ui)
            .iter()
            .filter(|e| e.text == "F0 7E F7")
            .count()
    });
    assert_eq!(shown, 1);

    click(cx, "list-functions");
    choose(cx, &["MIDI Transform…"]);
    assert!(read(&shell, cx, |s| s.ui.transform.open));
}

#[gpui::test]
fn the_tempo_list_adds_drags_types_and_deletes_changes(cx: &mut TestAppContext) {
    let (shell, cx) = open_lists(cx);
    change(&shell, cx, |s| {
        s.ui.lists.tab = ListTab::Tempo;
        s.project.position_beats = 8.0;
    });
    click(cx, "list-change-add");
    let bpm = |s: &Session| {
        s.project
            .tempo_changes
            .iter()
            .map(|t| t.bpm)
            .collect::<Vec<_>>()
    };
    let start = read(&shell, cx, |s| s.project.tempo);
    assert_eq!(read(&shell, cx, bpm), [start]);
    let steps = undo_steps(&shell, cx);
    drag_up(cx, "tempo:1:1", 8.0);
    assert_eq!(read(&shell, cx, bpm), [start.round() + 2.0]);
    assert_eq!(undo_steps(&shell, cx), steps + 1);

    double_click(cx, "tempo:1:1");
    cx.simulate_input("90,5");
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&shell, cx, bpm), [90.5]);

    double_click(cx, "tempo:1:0");
    cx.simulate_input("5 1");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        read(&shell, cx, |s| s.project.tempo_changes[0].beat),
        16.0,
        "a typed position moves the change"
    );

    // The curve is the change's, and the last has none.
    change(&shell, cx, |s| {
        s.project.add_tempo_change(32.0, 100.0);
        s.project.song_rev += 1;
    });
    assert!(!read(&shell, cx, |s| s.project.tempo_changes[0].ramp));
    click(cx, "list-curve-1");
    assert!(read(&shell, cx, |s| s.project.tempo_changes[0].ramp));
    assert!(!drawn(cx, "list-curve-2"));

    hover(cx, "tempo:1:0");
    click(cx, "tempo:1:0");
    cx.simulate_keystrokes("delete");
    assert_eq!(read(&shell, cx, bpm), [100.0]);
    // The first stays.
    click(cx, "tempo:0:0");
    cx.simulate_keystrokes("delete");
    assert_eq!(read(&shell, cx, bpm), [100.0]);
}

#[gpui::test]
fn the_signature_list_adds_and_types_changes(cx: &mut TestAppContext) {
    let (shell, cx) = open_lists(cx);
    change(&shell, cx, |s| {
        s.ui.lists.tab = ListTab::Signature;
        s.project.position_beats = 8.0;
    });
    click(cx, "list-change-add");
    let changes = |s: &Session| {
        s.project
            .sig_changes
            .iter()
            .map(|c| (c.bar, c.num, c.den))
            .collect::<Vec<_>>()
    };
    assert_eq!(read(&shell, cx, changes), [(3, 4, 4)]);
    double_click(cx, "signature:1:1");
    cx.simulate_input("7/8");
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&shell, cx, changes), [(3, 7, 8)]);
    drag_up(cx, "signature:1:1", 4.0);
    assert_eq!(read(&shell, cx, changes), [(3, 8, 8)]);
    click(cx, "signature:1:0");
    cx.simulate_keystrokes("delete");
    assert_eq!(read(&shell, cx, changes), []);
}

#[gpui::test]
fn a_right_click_on_a_marker_renames_or_deletes_it(cx: &mut TestAppContext) {
    let (shell, cx) = open_lists(cx);
    change(&shell, cx, |s| {
        s.ui.lists.tab = ListTab::Markers;
        s.project.markers.clear();
        s.project.add_marker(0.0);
        s.project.add_marker(16.0);
    });
    right_click(cx, "markers:1:0");
    choose(cx, &["Rename Marker"]);
    cx.simulate_input("Out");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        read(&shell, cx, |s| s.project.markers[1].name.clone()),
        "Out"
    );
    right_click(cx, "markers:0:0");
    choose(cx, &["Delete Marker"]);
    assert_eq!(read(&shell, cx, |s| s.project.markers.len()), 1);
}

#[gpui::test]
fn the_event_list_draws_the_rows_in_view_and_catches_the_playhead(cx: &mut TestAppContext) {
    let (shell, cx) = open_lists(cx);
    change(&shell, cx, |s| {
        let region = &mut s.project.tracks[0].regions[0];
        region.notes = (0..2000)
            .map(|i| Note {
                start: i as f32 * 0.25,
                len: 0.2,
                pitch: 60,
                vel: 100,
                ..Note::default()
            })
            .collect();
        region.len_bars = 125.0;
    });
    assert!(drawn(cx, "events:0:0") && !drawn(cx, "events:200:0"));
    let table = shell
        .read_with(cx, |shell, _| shell.event_table().cloned())
        .expect("the lists are open");
    // The demo starts at beat 16: the notes up to it, and the one on it, are played.
    let line = |t: &Table, _: &App| t.line().map(|(row, _)| row);
    assert_eq!(table.read_with(cx, line), Some(65));
    change(&shell, cx, |s| {
        let p = &mut s.project;
        p.position_beats = p.region_start_beats(&p.tracks[0].regions[0]) + 200.0;
        p.playing = true;
    });
    pass(cx, 33);
    let row = table.read_with(cx, line).unwrap_or(0);
    assert!((801..810).contains(&row), "{row}");
    assert!(table.read_with(cx, |t, _| t.scroll().offset().y) < px(0.0));
    assert!(drawn(cx, &format!("events:{row}:0")));
    // The line of the playhead is drawn over the first row not reached.
    assert!(drawn(cx, "events:line"));
}

#[gpui::test]
fn the_list_s_key_commands_work_after_a_click(cx: &mut TestAppContext) {
    let (shell, cx) = open_lists(cx);
    let selected = |s: &Session| {
        let shown = shown_events(&s.project, &s.ui);
        let chosen = &s.ui.lists.selected;
        (0..shown.len())
            .filter(|&i| chosen.contains(&shown[i].at))
            .collect::<Vec<_>>()
    };
    let count = read(&shell, cx, |s| shown_events(&s.project, &s.ui).len());
    click(cx, "events:2:0");
    cx.simulate_keystrokes("down");
    assert_eq!(read(&shell, cx, selected), [3]);
    cx.simulate_keystrokes("shift-down");
    assert_eq!(read(&shell, cx, selected), [3, 4]);
    cx.simulate_keystrokes("shift-end");
    assert_eq!(read(&shell, cx, selected), [count - 1]);
    cx.simulate_keystrokes("shift-home");
    assert_eq!(read(&shell, cx, selected), [0]);
    cx.simulate_keystrokes("shift-d");
    assert_eq!(read(&shell, cx, selected), [] as [usize; 0]);
}

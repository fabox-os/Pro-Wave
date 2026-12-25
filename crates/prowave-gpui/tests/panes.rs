//! The shell's panes through GPUI's test context: renaming a track in place, the list editors
//! and the Note Pad, the editor's divider, the scrolling of tracks and strips, and the Plugin
//! Manager panel.

mod support;

use gpui::{
    point, px, Bounds, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels,
    ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
};
use prowave_document::model::{Project, TrackKind};
use prowave_gpui::shell::{Shell, StripKey};
use prowave_studio::event_list::shown_events;
use prowave_studio::session::Session;
use prowave_ui_kit::{typing_in_field, TextField};
use support::*;

fn bounds(cx: &mut VisualTestContext, name: &str) -> Bounds<Pixels> {
    let name: &'static str = Box::leak(name.to_string().into_boxed_str());
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("nothing drawn called {name}"))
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

fn wheel(cx: &mut VisualTestContext, name: &str, dx: f32, dy: f32) {
    let at = center(cx, name);
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(dx), px(dy))),
        ..Default::default()
    });
}

/// An active window, so that its fields hear of the focus.
fn activate(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
}

fn typing(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| typing_in_field(window, cx))
}

fn renaming(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<String> {
    shell.read_with(cx, |shell, cx| {
        shell
            .rename_field()
            .map(|field| field.read(cx).text().to_string())
    })
}

fn name(s: &Session) -> String {
    s.project.tracks[0].name.clone()
}

#[gpui::test]
fn a_track_is_renamed_where_its_name_stands(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    activate(cx);
    assert!(!typing(cx));
    double_click(cx, "name-header-0");
    assert_eq!(renaming(&shell, cx).as_deref(), Some("Audio 1"));
    assert!(typing(cx));
    // The name is selected: typing replaces it, letters and Space included.
    cx.simulate_input("Lead vox");
    cx.simulate_keystrokes("enter");
    assert_eq!(renaming(&shell, cx), None);
    assert_eq!(read(&shell, cx, name), "Lead vox");
    assert!(!typing(cx));
    assert!(!read(&shell, cx, |s| s.project.playing), "nothing else ran");
    assert_eq!(undo_steps(&shell, cx), 1);

    // The strips show it, and rename it too; Escape leaves it.
    double_click(cx, "name-mixer-0");
    assert_eq!(renaming(&shell, cx).as_deref(), Some("Lead vox"));
    cx.simulate_input("No");
    cx.simulate_keystrokes("escape");
    assert_eq!(read(&shell, cx, name), "Lead vox");

    // A press elsewhere takes the name, and works what was pressed.
    double_click(cx, "name-inspector-0");
    cx.simulate_input("  Pad  ");
    click(cx, "mixer-t0-M");
    assert_eq!(read(&shell, cx, name), "Pad");
    assert!(read(&shell, cx, |s| s.project.tracks[0].mute));

    // Never to nothing, and never longer than the egui app allows.
    double_click(cx, "name-header-0");
    cx.simulate_keystrokes("backspace enter");
    assert_eq!(read(&shell, cx, name), "Pad");
    double_click(cx, "name-header-0");
    cx.simulate_input(&"x".repeat(80));
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&shell, cx, name), "x".repeat(64));

    // The outputs keep their names.
    for (name, key) in [("out", StripKey::StereoOut), ("master", StripKey::Master)] {
        double_click(cx, &format!("name-mixer-{name}"));
        assert_eq!(renaming(&shell, cx), None, "{key:?}");
    }
}

/// The demo song with its first MIDI region selected and three markers.
fn song() -> Session {
    let mut session = prowave_gpui::scenes::session();
    let mut project = Project::demo();
    let track = project
        .tracks
        .iter()
        .position(|t| t.kind != TrackKind::Audio && !t.regions.is_empty())
        .expect("a track with notes");
    project.markers.clear();
    for bar in [0.0, 4.0, 8.0] {
        project.add_marker(project.bar_to_beats(bar));
    }
    project.selected_track = track;
    session.replace(project, None);
    session.ui.tracks.selected = Some((track, 0));
    session
}

#[gpui::test]
fn the_list_editors_edit_the_project_in_their_cells(cx: &mut TestAppContext) {
    let (shell, cx) = open_session(cx, song(), true);
    activate(cx);
    assert!(!drawn(cx, "events"));
    click(cx, "lists");
    assert!(drawn(cx, "events"));
    let events = |s: &Session| {
        shown_events(&s.project, &s.ui)
            .iter()
            .map(|e| (e.beats, e.pitch, e.vel))
            .collect::<Vec<_>>()
    };
    let before = read(&shell, cx, events);
    assert!(before.len() > 4);

    double_click(cx, "events:1:6");
    assert!(typing(cx));
    cx.simulate_input("12");
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&shell, cx, events)[1].2, 12);
    assert_eq!(undo_steps(&shell, cx), 1);
    // What does not read as a velocity changes nothing.
    double_click(cx, "events:1:6");
    cx.simulate_input("x");
    cx.simulate_keystrokes("enter");
    assert_eq!(read(&shell, cx, events)[1].2, 12);

    click(cx, "events:1:0");
    cx.simulate_keystrokes("delete");
    assert_eq!(read(&shell, cx, events).len(), before.len() - 1);
    assert_eq!(undo_steps(&shell, cx), 2);
    key(cx, UNDO);
    assert_eq!(read(&shell, cx, events).len(), before.len());

    click(cx, "list-markers");
    double_click(cx, "markers:2:1");
    cx.simulate_input("Drop");
    cx.simulate_keystrokes("enter");
    let names = |s: &Session| {
        let markers = &s.project.markers;
        markers.iter().map(|m| m.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(read(&shell, cx, names)[2], "Drop");
    // A click on a marker goes there; Delete removes it.
    click(cx, "markers:1:0");
    let beat = read(&shell, cx, |s| s.project.markers[1].beat);
    assert_eq!(read(&shell, cx, |s| s.project.position_beats), beat);
    cx.simulate_keystrokes("delete");
    assert_eq!(read(&shell, cx, names).len(), 2);

    // Tempo and Signature have their tables.
    click(cx, "list-tempo");
    assert!(drawn(cx, "tempo:0:1") && !drawn(cx, "markers:0:0"));
    click(cx, "list-signature");
    assert!(drawn(cx, "signature:0:1") && !drawn(cx, "tempo:0:1"));
    click(cx, "lists");
    assert!(!drawn(cx, "signature:0:1"));
}

#[gpui::test]
fn the_note_pad_writes_the_project_s_notes(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    activate(cx);
    click(cx, "note-pad");
    let field: Entity<TextField> = shell
        .read_with(cx, |shell, _| shell.notes_field().cloned())
        .expect("shown");
    let text = |field: &Entity<TextField>, cx: &mut VisualTestContext| {
        field.read_with(cx, |f, _| f.text().to_string())
    };
    let notes = |s: &Session| s.project.notes.clone();
    click(cx, "notes");
    cx.simulate_input("mix");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("s m r");
    assert_eq!(read(&shell, cx, notes), "mix\ns m r");
    assert!(typing(cx));
    assert!(!read(&shell, cx, |s| s.project.playing), "typed, not run");
    // A burst of typing is one undo step, taken once it pauses.
    pass(cx, 1_000);
    assert_eq!(undo_steps(&shell, cx), 1);

    // Hidden and shown again, as it was.
    click(cx, "note-pad");
    assert!(!drawn(cx, "notes"));
    assert!(!typing(cx));
    click(cx, "note-pad");
    assert!(drawn(cx, "notes"));
    assert_eq!(text(&field, cx), "mix\ns m r");

    // Undo reaches the field too.
    key(cx, UNDO);
    assert_eq!(read(&shell, cx, notes), "");
    assert_eq!(text(&field, cx), "");
}

#[gpui::test]
fn the_editor_s_divider_is_dragged_within_its_limits(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    assert!(!drawn(cx, "editor-divider"), "the Mixer has its own height");
    click(cx, "pane-editors");
    let usual = center(cx, "editor-divider").y;
    let height = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.editor_height());
    drag_up(cx, "editor-divider", 100.0);
    assert_eq!(center(cx, "editor-divider").y, usual - px(100.0));
    let dragged = height(cx).expect("set");
    drag_up(cx, "editor-divider", 900.0);
    let most = height(cx).expect("set");
    assert!(most > dragged && most < 920.0 - 60.0 - 100.0, "{most}");
    drag_up(cx, "editor-divider", -900.0);
    assert_eq!(height(cx), Some(160.0));
    let at = center(cx, "editor-divider");
    cx.simulate_event(MouseDownEvent {
        position: at,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_event(MouseUpEvent {
        position: at,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 2,
    });
    assert_eq!(center(cx, "editor-divider").y, usual);
    assert_eq!(undo_steps(&shell, cx), 0, "not an edit");
}

#[gpui::test]
fn the_tracks_and_strips_scroll(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| {
        for _ in 0..30 {
            s.project.add_track(TrackKind::Audio);
        }
        s.project.selected_track = 0;
    });
    let header = bounds(cx, "track-M");
    let lanes = bounds(cx, "lanes");
    let tool = bounds(cx, "add-track");
    wheel(cx, "tracks-scroll", 0.0, -112.0);
    assert_eq!(bounds(cx, "track-M").origin.y, header.origin.y - px(112.0));
    assert_eq!(bounds(cx, "lanes").origin.y, lanes.origin.y - px(112.0));
    assert_eq!(bounds(cx, "add-track"), tool, "the ruler stays");

    // Along the song: the lanes move, the headers do not.
    let moved = bounds(cx, "lanes");
    let at = point(moved.origin.x + px(400.0), header.origin.y + px(20.0));
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(-300.0), px(0.0))),
        ..Default::default()
    });
    assert_eq!(bounds(cx, "lanes").origin.x, moved.origin.x - px(300.0));
    assert_eq!(bounds(cx, "lanes").origin.y, moved.origin.y);
    assert_eq!(bounds(cx, "track-M").origin.x, header.origin.x);
    // The last track can be reached.
    wheel(cx, "tracks-scroll", 0.0, -9000.0);
    let last = bounds(cx, "track30-M");
    assert!(last.bottom() <= bounds(cx, "tracks-scroll").bottom());

    // The strips scroll sideways, under the row names that stay.
    let strip = bounds(cx, "mixer-t2-fader");
    wheel(cx, "strips", -138.0, 0.0);
    assert_eq!(
        bounds(cx, "mixer-t2-fader").origin.x,
        strip.origin.x - px(138.0)
    );
    wheel(cx, "strips", -90_000.0, 0.0);
    let master = bounds(cx, "mixer-master-fader");
    assert!(master.right() <= bounds(cx, "strips").right());
}

#[gpui::test]
fn the_plugin_manager_opens_from_the_menu_searches_and_sorts(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    activate(cx);
    shell.update(cx, |shell, _| {
        shell.set_plugin_source(prowave_gpui::scenes::plugins());
    });
    click(cx, "menubar:Window");
    click(cx, "menu:0:Plugin Manager");
    cx.run_until_parked();
    assert!(drawn(cx, "panel:plugin-manager"));
    let view = shell
        .read_with(cx, |shell, _| shell.plugin_manager().cloned())
        .expect("built");
    let table = view.read_with(cx, |view, _| view.table().clone());
    let rows = |cx: &mut VisualTestContext| table.read_with(cx, |t, _| t.rows());
    assert_eq!(rows(cx), 2_000);
    click(cx, "plugin-search");
    cx.simulate_input("reverb 1");
    assert!(rows(cx) < 200 && rows(cx) > 10, "{}", rows(cx));
    cx.simulate_keystrokes(SELECT_ALL);
    cx.simulate_keystrokes("backspace");
    click(cx, "Fathom");
    assert!(rows(cx) > 100 && rows(cx) < 400, "{}", rows(cx));

    // Sorting keeps the selection with its plug-in.
    let row = |cx: &mut VisualTestContext, row: usize| {
        view.read_with(cx, |v, _| {
            v.row(row).map(|e| (e.name.clone(), e.latency.clone()))
        })
    };
    click(cx, "plugins:0:1");
    let chosen = row(cx, 0).expect("row");
    click(cx, "plugins:head:4");
    click(cx, "plugins:head:4");
    let latencies: Vec<String> = (0..3).filter_map(|i| row(cx, i).map(|e| e.1)).collect();
    assert_eq!(latencies, ["640", "640", "640"], "from the greatest");
    let now = table.read_with(cx, |t, _| t.selection().rows().next());
    assert_eq!(now.and_then(|i| row(cx, i)), Some(chosen));

    click(cx, "plugin-done");
    assert!(!drawn(cx, "panel:plugin-manager"));
    assert!(!read(&shell, cx, |s| s.ui.show_plugin_manager));
}

#[gpui::test]
fn on_the_desktop_the_plugin_manager_is_a_window(cx: &mut TestAppContext) {
    cx.update(prowave_ui_kit::init);
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let session = prowave_gpui::scenes::session();
        let mut shell = Shell::with_menu_bar(session, true, cx).native_panels(cx);
        shell.set_plugin_source(prowave_gpui::scenes::plugins());
        shell.focus(window, cx);
        shell
    });
    cx.run_until_parked();
    change(&shell, cx, |s| s.ui.show_plugin_manager = true);
    let panels = shell.read_with(cx, |shell, _| shell.panels().clone());
    let handle = panels
        .read_with(cx, |panels, _| panels.window("plugin-manager"))
        .expect("a window of its own");
    assert_eq!(cx.update(|_, cx| cx.windows().len()), 2);
    let mut panel = VisualTestContext::from_window(handle, cx);
    assert!(panel.debug_bounds("plugins:0:0").is_some());
    click(&mut panel, "plugin-done");
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| cx.windows().len()), 1);
}

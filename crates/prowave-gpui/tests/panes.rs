//! The shell's panes through GPUI's test context: renaming a track in place, the list editors
//! and the Note Pad, the editor's divider, the scrolling of tracks and strips, and the Plugin
//! Manager panel.

mod support;

use gpui::{
    point, px, Bounds, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels,
    ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
};
use prowave_gpui::shell::{Shell, AUDIO, MASTER, STEREO_OUT};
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

/// The shell in an active window, so that its fields hear of the focus.
fn open_active(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    let (shell, cx) = open(cx);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (shell, cx)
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

fn name_of(shell: &Entity<Shell>, cx: &mut VisualTestContext, channel: usize) -> String {
    demo(shell, cx, |d| d.channels[channel].name.clone())
}

#[gpui::test]
fn a_track_is_renamed_where_its_name_stands(cx: &mut TestAppContext) {
    let (shell, cx) = open_active(cx);
    assert!(!typing(cx));
    double_click(cx, "name-header-0");
    assert_eq!(renaming(&shell, cx).as_deref(), Some("Audio 1"));
    assert!(typing(cx));
    // The name is selected: typing replaces it, letters and Space included.
    cx.simulate_input("Lead vox");
    cx.simulate_keystrokes("enter");
    assert_eq!(renaming(&shell, cx), None);
    assert_eq!(name_of(&shell, cx, AUDIO), "Lead vox");
    assert!(!typing(cx));
    assert!(demo(&shell, cx, |d| !d.playing), "nothing else happened");

    // The strips show it, and rename it too; Escape leaves it.
    double_click(cx, "name-mixer-0");
    assert_eq!(renaming(&shell, cx).as_deref(), Some("Lead vox"));
    cx.simulate_input("No");
    cx.simulate_keystrokes("escape");
    assert_eq!(name_of(&shell, cx, AUDIO), "Lead vox");

    // A press elsewhere takes the name, and works what was pressed.
    double_click(cx, "name-inspector-0");
    cx.simulate_input("  Pad  ");
    click(cx, "mixer-audio-M");
    assert_eq!(name_of(&shell, cx, AUDIO), "Pad");
    assert!(demo(&shell, cx, |d| d.channels[AUDIO].mute));

    // Never to nothing, and never longer than the egui app allows.
    double_click(cx, "name-header-0");
    cx.simulate_keystrokes("backspace enter");
    assert_eq!(name_of(&shell, cx, AUDIO), "Pad");
    double_click(cx, "name-header-0");
    cx.simulate_input(&"x".repeat(80));
    cx.simulate_keystrokes("enter");
    assert_eq!(name_of(&shell, cx, AUDIO), "x".repeat(64));

    // The outputs keep their names.
    for channel in [STEREO_OUT, MASTER] {
        double_click(cx, &format!("name-mixer-{channel}"));
        assert_eq!(renaming(&shell, cx), None, "{channel}");
    }
}

#[gpui::test]
fn the_list_editors_edit_in_their_cells(cx: &mut TestAppContext) {
    let (shell, cx) = open_active(cx);
    assert!(!drawn(cx, "events"));
    click(cx, "lists");
    assert!(drawn(cx, "events"));
    let count = |d: &prowave_gpui::shell::Demo| d.events.len();
    assert_eq!(demo(&shell, cx, count), 10_000);
    double_click(cx, "events:1:4");
    cx.simulate_input("12");
    assert!(typing(cx));
    cx.simulate_keystrokes("enter");
    assert_eq!(demo(&shell, cx, |d| d.events[1].velocity), 12);
    // What does not read as a velocity changes nothing.
    double_click(cx, "events:1:4");
    cx.simulate_input("900");
    cx.simulate_keystrokes("enter");
    assert_eq!(demo(&shell, cx, |d| d.events[1].velocity), 12);

    // A new position moves the note and the selection with it.
    let first = demo(&shell, cx, |d| d.events[0]);
    double_click(cx, "events:0:0");
    cx.simulate_input("1 1 3 2");
    cx.simulate_keystrokes("enter");
    let moved = demo(&shell, cx, |d| {
        d.events
            .iter()
            .position(|e| e.pitch == first.pitch && e.at == 481)
    });
    assert_eq!(moved, Some(2));
    let selected = shell.read_with(cx, |shell, cx| {
        let table = shell.event_table().expect("shown").read(cx);
        table.selection().rows().collect::<Vec<_>>()
    });
    assert_eq!(selected, [2]);
    cx.simulate_keystrokes("shift-down delete");
    assert_eq!(demo(&shell, cx, count), 9_998);

    click(cx, "list markers");
    double_click(cx, "markers:2:1");
    cx.simulate_input("Drop");
    cx.simulate_keystrokes("enter");
    assert_eq!(demo(&shell, cx, |d| d.markers[2].name.clone()), "Drop");
    click(cx, "markers:2:0");
    cx.simulate_keystrokes("delete");
    assert_eq!(demo(&shell, cx, |d| d.markers.len()), 6);
    click(cx, "lists");
    assert!(!drawn(cx, "markers"));
}

#[gpui::test]
fn the_note_pad_keeps_its_text(cx: &mut TestAppContext) {
    let (shell, cx) = open_active(cx);
    click(cx, "note-pad");
    let field: Entity<TextField> = shell
        .read_with(cx, |shell, _| shell.notes_field().cloned())
        .expect("shown");
    click(cx, "notes");
    cx.simulate_input("mix");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("s m r");
    assert_eq!(demo(&shell, cx, |d| d.notes.clone()), "mix\ns m r");
    assert!(typing(cx));
    // Hidden and shown again, as it was.
    click(cx, "note-pad");
    assert!(!drawn(cx, "notes"));
    assert!(!typing(cx));
    click(cx, "note-pad");
    assert!(drawn(cx, "notes"));
    assert_eq!(
        field.read_with(cx, |f, _| f.text().to_string()),
        "mix\ns m r"
    );
}

#[gpui::test]
fn the_editor_s_divider_is_dragged_within_its_limits(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    assert!(!drawn(cx, "editor-divider"), "the Mixer has its own height");
    click(cx, "pane-editors");
    let usual = center(cx, "editor-divider").y;
    drag_up(cx, "editor-divider", 100.0);
    assert_eq!(center(cx, "editor-divider").y, usual - px(100.0));
    let height = demo(&shell, cx, |d| d.editor_h).expect("set");
    drag_up(cx, "editor-divider", 900.0);
    let most = demo(&shell, cx, |d| d.editor_h).expect("set");
    assert!(most > height && most < 920.0 - 60.0 - 100.0, "{most}");
    drag_up(cx, "editor-divider", -900.0);
    assert_eq!(demo(&shell, cx, |d| d.editor_h), Some(160.0));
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
    assert!(demo(&shell, cx, |d| d.history.is_empty()), "not an edit");
}

#[gpui::test]
fn the_tracks_and_strips_scroll(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    shell.update(cx, |shell, cx| shell.demo_tracks(29, cx));
    cx.run_until_parked();
    let header = bounds(cx, "track-M");
    let lanes = bounds(cx, "lanes");
    let tool = bounds(cx, "add-track");
    wheel(cx, "tracks-scroll", 0.0, -88.0);
    assert_eq!(bounds(cx, "track-M").origin.y, header.origin.y - px(88.0));
    assert_eq!(bounds(cx, "lanes").origin.y, lanes.origin.y - px(88.0));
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
    let last = bounds(cx, "track31-M");
    assert!(last.bottom() <= bounds(cx, "tracks-scroll").bottom());

    // The strips scroll sideways, under the row names that stay.
    let strip = bounds(cx, "mixer-audio-fader");
    wheel(cx, "strips", -138.0, 0.0);
    assert_eq!(
        bounds(cx, "mixer-audio-fader").origin.x,
        strip.origin.x - px(138.0)
    );
    wheel(cx, "strips", -90_000.0, 0.0);
    let master = bounds(cx, "mixer-master-fader");
    assert!(master.right() <= bounds(cx, "strips").right());
}

#[gpui::test]
fn the_plugin_manager_opens_from_the_menu_searches_and_sorts(cx: &mut TestAppContext) {
    let (shell, cx) = open_active(cx);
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
    cx.simulate_keystrokes("secondary-a backspace");
    click(cx, "Fathom");
    assert!(rows(cx) > 100 && rows(cx) < 400, "{}", rows(cx));

    // Sorting keeps the selection with its plug-in.
    click(cx, "plugins:0:0");
    let chosen = view.read_with(cx, |v, _| v.row(0).cloned()).expect("row");
    click(cx, "plugins:head:3");
    click(cx, "plugins:head:3");
    let latencies: Vec<u32> = view.read_with(cx, |v, _| {
        (0..3)
            .filter_map(|row| v.row(row).map(|p| p.latency))
            .collect()
    });
    assert_eq!(latencies, [640, 640, 640], "from the greatest");
    let now = table.read_with(cx, |t, _| t.selection().rows().next());
    let same = view.read_with(cx, |v, _| now.and_then(|row| v.row(row).cloned()));
    assert_eq!(same, Some(chosen));

    click(cx, "plugin-done");
    assert!(!drawn(cx, "panel:plugin-manager"));
}

#[gpui::test]
fn on_the_desktop_the_plugin_manager_is_a_window(cx: &mut TestAppContext) {
    cx.update(prowave_ui_kit::init);
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let shell =
            Shell::with_menu_bar(prowave_gpui::shell::Pane::Mixer, true, cx).native_panels(cx);
        shell.focus(window, cx);
        shell
    });
    cx.run_until_parked();
    shell.update_in(cx, |shell, window, cx| {
        shell.open_plugin_manager(window, cx)
    });
    cx.run_until_parked();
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

//! The Toolbar under the control bar and the small windows of the bar's commands: Customize
//! Toolbar, Go to Position, Automation Quick Access and Quick Help.

mod support;

use gpui::{px, size, Entity, TestAppContext, VisualTestContext};
use prowave_document::i18n::tr;
use prowave_gpui::shell::Shell;
use prowave_studio::session::Session;
use support::*;

fn pick(shell: &Entity<Shell>, cx: &mut VisualTestContext, name: &str) {
    shell.update_in(cx, |shell, window, cx| shell.pick(name, window, cx));
    cx.run_until_parked();
}

fn position(s: &Session) -> f64 {
    s.project.position_beats
}

#[gpui::test]
fn the_toolbar_opens_under_the_control_bar_and_its_buttons_work(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    assert!(!drawn(cx, "app-toolbar"));
    click(cx, "view-toolbar");
    let bar = bounds(cx, "control-bar");
    let toolbar = bounds(cx, "app-toolbar");
    assert!(toolbar.top() >= bar.bottom() - px(1.0), "{toolbar:?}");
    assert_eq!(toolbar.size.width, bar.size.width);

    // Undo is dim until something can be undone.
    let tracks = |s: &Session| s.project.tracks.len();
    click(cx, "toolbar:Undo");
    assert_eq!(read(&shell, cx, tracks), 1);
    drag_up(cx, "lcd-tempo", 40.0);
    click(cx, "toolbar:Undo");
    assert_eq!(read(&shell, cx, |s| s.project.tempo_at(0.0)), 120.0);
    click(cx, "toolbar:Redo");
    assert_eq!(read(&shell, cx, |s| s.project.tempo_at(0.0)), 140.0);

    click(cx, "view-toolbar");
    assert!(!drawn(cx, "app-toolbar"));
}

#[gpui::test]
fn a_right_click_on_the_toolbar_customizes_it(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    cx.simulate_resize(size(px(1470.0), px(920.0)));
    click(cx, "view-toolbar");
    right_click(cx, "app-toolbar");
    choose(cx, &[tr("Customize Toolbar…")]);
    assert!(drawn(cx, "panel:customize-toolbar"));

    assert!(!drawn(cx, "toolbar:Cut"));
    click(cx, "toolbar-choice:Cut");
    assert!(drawn(cx, "toolbar:Cut"));
    click(cx, "toolbar-choice:Undo");
    assert!(!drawn(cx, "toolbar:Undo"));
    assert!(read(&shell, cx, |s| s.ui.toolbar.has("Cut")));
    click(cx, "toolbar-restore");
    assert!(drawn(cx, "toolbar:Undo") && !drawn(cx, "toolbar:Cut"));
    click(cx, "toolbar-done");
    assert!(!drawn(cx, "panel:customize-toolbar"));
    assert_eq!(
        undo_steps(&shell, cx),
        0,
        "the choice is not a project edit"
    );
}

#[gpui::test]
fn customize_toolbar_from_the_menu_shows_the_toolbar_and_closes_on_escape(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    pick(&shell, cx, "Customize Toolbar…");
    assert!(drawn(cx, "app-toolbar"));
    assert!(drawn(cx, "panel:customize-toolbar"));
    key(cx, "escape");
    assert!(!drawn(cx, "panel:customize-toolbar"));
    pick(&shell, cx, "Customize Toolbar…");
    click(cx, "panel:customize-toolbar:close");
    assert!(!drawn(cx, "panel:customize-toolbar"));
}

#[gpui::test]
fn slash_opens_go_to_position_and_return_moves_the_playhead(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    key(cx, "/");
    cx.run_until_parked();
    assert!(drawn(cx, "panel:goto-position"));
    // The position is selected: typing replaces it, and the "/" that opened is not typed.
    cx.simulate_input("5");
    key(cx, "enter");
    cx.run_until_parked();
    assert_eq!(read(&shell, cx, position), 16.0);
    assert!(!drawn(cx, "panel:goto-position"));
}

#[gpui::test]
fn go_to_position_takes_a_time_and_refuses_what_it_cannot_read(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    pick(&shell, cx, "Go to Position…");
    cx.simulate_input("nowhere");
    assert_eq!(
        read(&shell, cx, |s| s.ui.goto.as_ref().map(|d| d.by_time)),
        Some(false)
    );
    click(cx, "goto-ok");
    assert!(drawn(cx, "panel:goto-position"), "OK is dim");
    assert_eq!(read(&shell, cx, position), 0.0);

    // A time of one second past the start is two beats at 120 BPM.
    click(cx, "goto-time");
    key(cx, SELECT_ALL);
    cx.simulate_input("01:00:01:00");
    click(cx, "goto-ok");
    assert!(!drawn(cx, "panel:goto-position"));
    assert!((read(&shell, cx, position) - 2.0).abs() < 1e-6);
}

#[gpui::test]
fn go_to_position_is_left_by_cancel_escape_and_its_close_box(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    for leave in ["goto-cancel", "panel:goto-position:close"] {
        pick(&shell, cx, "Go to Position…");
        cx.simulate_input("9");
        click(cx, leave);
        assert!(!drawn(cx, "panel:goto-position"), "{leave}");
    }
    pick(&shell, cx, "Go to Position…");
    cx.simulate_input("9");
    key(cx, "escape");
    cx.run_until_parked();
    assert!(!drawn(cx, "panel:goto-position"));
    assert_eq!(read(&shell, cx, position), 0.0);
}

#[gpui::test]
fn quick_access_learns_a_controller_and_forgets_it(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    pick(&shell, cx, "Automation Quick Access…");
    assert!(drawn(cx, "panel:quick-access"));
    let learning = |s: &Session| s.ui.quick_access.learning;
    click(cx, "quick-access-learn");
    assert!(read(&shell, cx, learning));
    click(cx, "quick-access-learn");
    assert!(!read(&shell, cx, learning));

    change(&shell, cx, |s| s.ui.quick_access.learned = Some((0, 74)));
    click(cx, "quick-access-forget");
    assert_eq!(read(&shell, cx, |s| s.ui.quick_access.learned), None);
    click(cx, "panel:quick-access:close");
    assert!(!drawn(cx, "panel:quick-access"));
}

#[gpui::test]
fn quick_help_is_a_window_the_bar_button_opens_and_its_box_closes(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    click(cx, "view-help");
    assert!(drawn(cx, "panel:quick-help"));
    click(cx, "panel:quick-help:close");
    assert!(!drawn(cx, "panel:quick-help"));
    assert!(!read(&shell, cx, |s| s.ui.show_quick_help));
}

/// The shell with its small windows as windows of the desktop, as the app has them.
fn open_native(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(prowave_ui_kit::init);
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let session = prowave_gpui::scenes::session();
        let shell = Shell::with_menu_bar(session, true, cx).native_panels(cx);
        shell.focus(window, cx);
        shell
    });
    cx.run_until_parked();
    (shell, cx)
}

/// The window of the desktop called `id`, active.
fn window_of(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    id: &'static str,
) -> Option<VisualTestContext> {
    let panels = shell.read_with(cx, |shell, _| shell.panels().clone());
    let handle = panels.read_with(cx, |panels, _| panels.window(id))?;
    let mut window = VisualTestContext::from_window(handle, cx);
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    Some(window)
}

#[gpui::test]
fn go_to_position_in_a_window_of_its_own_takes_the_typing(cx: &mut TestAppContext) {
    let (shell, cx) = open_native(cx);
    key(cx, "/");
    cx.run_until_parked();
    let mut window = window_of(&shell, cx, "goto-position").expect("its window");
    window.simulate_input("3");
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    assert_eq!(read(&shell, cx, position), 8.0);
    assert!(window_of(&shell, cx, "goto-position").is_none());

    pick(&shell, cx, "Go to Position…");
    let mut window = window_of(&shell, cx, "goto-position").expect("its window");
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    assert!(window_of(&shell, cx, "goto-position").is_none());
    assert_eq!(read(&shell, cx, position), 8.0);
}

#[gpui::test]
fn escape_closes_customize_toolbar_in_a_window_of_its_own(cx: &mut TestAppContext) {
    let (shell, cx) = open_native(cx);
    pick(&shell, cx, "Customize Toolbar…");
    let mut window = window_of(&shell, cx, "customize-toolbar").expect("its window");
    click(&mut window, "toolbar-choice:Cut");
    assert!(drawn(cx, "toolbar:Cut"));
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    assert!(window_of(&shell, cx, "customize-toolbar").is_none());
}

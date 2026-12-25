//! The interface's size: a narrow window shrinks it to fit, as the egui app did, and every
//! window of the program takes the same size.

mod support;

use std::time::Duration;

use gpui::{px, size, Entity, TestAppContext, VisualTestContext};
use prowave_app::shell::Shell;
use support::*;

/// The shell as the program has it: it fits itself to its window, and its small windows are
/// windows of the desktop.
fn open_fitting(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(prowave_ui_kit::init);
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let session = prowave_app::scenes::session();
        let shell = Shell::with_menu_bar(session, true, cx)
            .native_panels(cx)
            .fit_narrow_windows();
        shell.focus(window, cx);
        shell
    });
    cx.run_until_parked();
    (shell, cx)
}

fn resize(cx: &mut VisualTestContext, width: f32) {
    cx.simulate_resize(size(px(width), px(900.0)));
    cx.run_until_parked();
}

/// Lets the window stop changing size.
fn settle(cx: &mut VisualTestContext) {
    pass(cx, Duration::from_millis(250).as_millis() as u64);
}

/// The window's scale, in hundredths.
fn scale(cx: &mut VisualTestContext) -> u32 {
    let rem = cx.update(|window, _| window.rem_size());
    (f32::from(rem) / 16.0 * 100.0).round() as u32
}

#[gpui::test]
fn a_narrow_window_scales_the_interface_down(cx: &mut TestAppContext) {
    let (shell, cx) = open_fitting(cx);
    resize(cx, 1920.0);
    settle(cx);
    assert_eq!(scale(cx), 100);

    resize(cx, 1280.0);
    assert_eq!(scale(cx), 100, "not while the window is changing");
    settle(cx);
    assert_eq!(scale(cx), 85, "1280 / 1480, in steps of 5 %");

    // The user's own size goes on top.
    change(&shell, cx, |s| s.ui.ui_scale = 1.2);
    assert_eq!(scale(cx), 102);
    change(&shell, cx, |s| s.ui.ui_scale = 1.0);

    resize(cx, 1920.0);
    settle(cx);
    assert_eq!(scale(cx), 100);
}

#[gpui::test]
fn a_window_of_its_own_takes_the_main_windows_size(cx: &mut TestAppContext) {
    let (shell, cx) = open_fitting(cx);
    resize(cx, 1920.0);
    settle(cx);
    change(&shell, cx, |s| s.ui.show_quick_help = true);
    let panels = shell.read_with(cx, |shell, _| shell.panels().clone());
    let id = panels.read_with(cx, |panels, _| panels.ids()[0].clone());
    let panel = panels.read_with(cx, |panels, _| panels.window(&id));
    let mut panel = VisualTestContext::from_window(panel.expect("a window"), cx);
    assert_eq!(scale(&mut panel), 100);
    resize(cx, 1280.0);
    settle(cx);
    assert_eq!(scale(&mut panel), 85);
}

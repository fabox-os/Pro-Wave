//! The shell in a test window, and what the tests do to it.

// Each test binary uses its own part of these.
#![allow(dead_code)]

use std::time::Duration;

use gpui::{
    point, px, Entity, KeyUpEvent, Keystroke, Modifiers, MouseButton, Pixels, Point,
    TestAppContext, VisualTestContext,
};
use prowave_gpui::shell::{Demo, Pane, Shell};

/// The shell with the menu bar drawn in the window, as on Linux and Windows.
pub fn open(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    open_with(cx, true)
}

pub fn open_with(
    cx: &mut TestAppContext,
    drawn_menu_bar: bool,
) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(prowave_ui_kit::init);
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let shell = Shell::with_menu_bar(Pane::Mixer, drawn_menu_bar, cx);
        shell.focus(window, cx);
        shell
    });
    cx.simulate_resize(gpui::size(px(1470.0), px(920.0)));
    cx.run_until_parked();
    (shell, cx)
}

pub fn demo<T>(shell: &Entity<Shell>, cx: &mut VisualTestContext, read: impl Fn(&Demo) -> T) -> T {
    shell.read_with(cx, |shell, _| read(shell.demo()))
}

pub fn center(cx: &mut VisualTestContext, name: &str) -> Point<Pixels> {
    // GPUI asks for a name that lives as long as the program.
    let name: &'static str = Box::leak(name.to_string().into_boxed_str());
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("nothing drawn called {name}"))
        .center()
}

pub fn drawn(cx: &mut VisualTestContext, name: &str) -> bool {
    let name: &'static str = Box::leak(name.to_string().into_boxed_str());
    cx.debug_bounds(name).is_some()
}

pub fn hover(cx: &mut VisualTestContext, name: &str) {
    let at = center(cx, name);
    cx.simulate_mouse_move(at, None, Modifiers::none());
}

pub fn click(cx: &mut VisualTestContext, name: &str) {
    let at = center(cx, name);
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_click(at, Modifiers::none());
}

pub fn right_click(cx: &mut VisualTestContext, name: &str) {
    let at = center(cx, name);
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
}

/// Picks through the open menu: rests on each title until its submenu opens and clicks the
/// last.
pub fn choose(cx: &mut VisualTestContext, path: &[&str]) {
    for (depth, title) in path.iter().enumerate() {
        let name = format!("menu:{depth}:{title}");
        if depth + 1 == path.len() {
            click(cx, &name);
        } else {
            hover(cx, &name);
            pass(cx, 200);
        }
    }
}

/// Drags the control `name` upwards by `up` pixels, in a few moves.
pub fn drag_up(cx: &mut VisualTestContext, name: &str, up: f32) {
    let at = center(cx, name);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    let mut to = at;
    for part in 1..=4 {
        to = point(at.x, at.y - px(up * part as f32 / 4.0));
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
}

/// Presses and releases a key; GPUI's own `simulate_keystrokes` never releases.
pub fn key(cx: &mut VisualTestContext, name: &'static str) {
    cx.simulate_keystrokes(name);
    let keystroke = Keystroke::parse(name).expect("a key name");
    cx.simulate_event(KeyUpEvent { keystroke });
}

pub fn pass(cx: &mut VisualTestContext, milliseconds: u64) {
    cx.executor()
        .advance_clock(Duration::from_millis(milliseconds));
    cx.run_until_parked();
}

/// Lets `ticks` meter ticks pass.
pub fn run_for(cx: &mut VisualTestContext, ticks: usize) {
    for _ in 0..ticks {
        pass(cx, 33);
    }
}

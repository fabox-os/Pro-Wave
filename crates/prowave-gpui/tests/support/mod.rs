//! The shell in a test window over a real session, with no audio device, and what the tests do
//! to it.

// Each test binary uses its own part of these.
#![allow(dead_code)]

pub mod banks;
pub mod browsers;
pub mod editors;
pub mod lanes;
pub mod piano;

use std::time::Duration;

use gpui::{
    point, px, Entity, KeyUpEvent, Keystroke, Modifiers, MouseButton, Pixels, Point,
    TestAppContext, VisualTestContext,
};
use prowave_gpui::shell::Shell;
use prowave_studio::session::Session;

/// The platform's Command key, with letters the tests press.
pub const UNDO: &str = if cfg!(target_os = "macos") {
    "cmd-z"
} else {
    "ctrl-z"
};
pub const REDO: &str = if cfg!(target_os = "macos") {
    "cmd-shift-z"
} else {
    "ctrl-shift-z"
};
pub const SELECT_ALL: &str = if cfg!(target_os = "macos") {
    "cmd-a"
} else {
    "ctrl-a"
};
pub const SAVE: &str = if cfg!(target_os = "macos") {
    "cmd-s"
} else {
    "ctrl-s"
};

/// The shell on a new project with one audio track, the menu bar drawn in the window as on
/// Linux and Windows.
pub fn open(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    open_session(cx, prowave_gpui::scenes::session(), true)
}

pub fn open_session(
    cx: &mut TestAppContext,
    session: Session,
    drawn_menu_bar: bool,
) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(prowave_ui_kit::init);
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let shell = Shell::with_menu_bar(session, drawn_menu_bar, cx);
        shell.focus(window, cx);
        shell
    });
    cx.simulate_resize(gpui::size(px(1470.0), px(920.0)));
    cx.run_until_parked();
    (shell, cx)
}

pub fn read<T>(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    read: impl Fn(&Session) -> T,
) -> T {
    shell.read_with(cx, |shell, _| read(shell.session()))
}

/// Changes the session from outside the controls.
pub fn change(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    change: impl FnOnce(&mut Session),
) {
    shell.update_in(cx, |shell, window, cx| shell.change(change, window, cx));
    cx.run_until_parked();
}

/// Closes the plug-in window in use, which as a box over the main window hides what is
/// under it.
pub fn close_plugin(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    change(shell, cx, |s| s.ui.mixer.fx_window = None);
}

/// How many steps Undo can take back.
pub fn undo_steps(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    read(shell, cx, |s| s.history.depths().0)
}

pub fn status(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    read(shell, cx, |s| s.ui.status.clone().unwrap_or_default())
}

pub fn center(cx: &mut VisualTestContext, name: &str) -> Point<Pixels> {
    // GPUI asks for a name that lives as long as the program.
    let name: &'static str = Box::leak(name.to_string().into_boxed_str());
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("nothing drawn called {name}"))
        .center()
}

pub fn bounds(cx: &mut VisualTestContext, name: &str) -> gpui::Bounds<Pixels> {
    let name: &'static str = Box::leak(name.to_string().into_boxed_str());
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("nothing drawn called {name}"))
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

/// Lets `ticks` frames of a moving window pass.
pub fn run_for(cx: &mut VisualTestContext, ticks: usize) {
    for _ in 0..ticks {
        pass(cx, 33);
    }
}

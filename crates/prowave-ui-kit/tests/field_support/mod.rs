//! A window with a one-line field, a field of several lines and a blank area, driven through
//! GPUI's test context. The owner records what the fields tell it.

// Each test binary uses its own part of these.
#![allow(dead_code)]

use gpui::{
    div, point, px, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement, Pixels, Point, Render,
    Styled, TestAppContext, VisualTestContext, Window,
};
use prowave_ui_kit::{TextField, TextFieldEvent};

/// Where the one-line field's box starts, and how wide both fields are.
pub const LEFT: f32 = 100.0;
pub const WIDTH: f32 = 200.0;

pub struct Owner {
    pub line: Entity<TextField>,
    pub lines: Entity<TextField>,
    pub events: Vec<TextFieldEvent>,
    /// The view's own focus, where the fields give theirs back.
    pub home: FocusHandle,
    /// Whether the one-line field is drawn.
    pub shown: bool,
}

impl Render for Owner {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let place = |top: f32, height: f32| {
            div()
                .absolute()
                .left(px(LEFT))
                .top(px(top))
                .w(px(WIDTH))
                .h(px(height))
        };
        div()
            .size_full()
            .track_focus(&self.home)
            .text_size(px(12.0))
            .line_height(px(16.0))
            .child(place(50.0, 20.0).children(self.shown.then(|| self.line.clone())))
            .child(place(100.0, 80.0).child(self.lines.clone()))
    }
}

/// The window, active as the front window of a program is, with the focus on the view.
pub fn open(cx: &mut TestAppContext) -> (Entity<Owner>, &mut VisualTestContext) {
    cx.update(prowave_ui_kit::init);
    let (owner, cx) = cx.add_window_view(|window, cx| {
        let home = cx.focus_handle();
        window.focus(&home, cx);
        let line = cx.new(|cx| {
            TextField::new("line", window, cx)
                .placeholder("Search")
                .home(home.clone())
        });
        let lines = cx.new(|cx| {
            TextField::new("lines", window, cx)
                .multiline()
                .home(home.clone())
        });
        for field in [&line, &lines] {
            cx.subscribe(field, |owner: &mut Owner, _, event, _| {
                owner.events.push(event.clone());
            })
            .detach();
        }
        Owner {
            line,
            lines,
            events: Vec::new(),
            home,
            shown: true,
        }
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (owner, cx)
}

pub fn line(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Entity<TextField> {
    owner.read_with(cx, |owner, _| owner.line.clone())
}

pub fn lines(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Entity<TextField> {
    owner.read_with(cx, |owner, _| owner.lines.clone())
}

pub fn text(field: &Entity<TextField>, cx: &mut VisualTestContext) -> String {
    field.read_with(cx, |field, _| field.text().to_string())
}

pub fn selected(field: &Entity<TextField>, cx: &mut VisualTestContext) -> std::ops::Range<usize> {
    field.read_with(cx, |field, _| field.selection())
}

/// Whether the focus is in `field`.
pub fn focused(field: &Entity<TextField>, cx: &mut VisualTestContext) -> bool {
    use gpui::Focusable;
    field.update_in(cx, |field, window, cx| {
        field.focus_handle(cx).is_focused(window)
    })
}

pub fn at_home(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> bool {
    owner.update_in(cx, |owner, window, _| owner.home.is_focused(window))
}

pub fn events(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Vec<TextFieldEvent> {
    owner.update(cx, |owner, _| std::mem::take(&mut owner.events))
}

/// Focuses `field` as its owner does, with `text` in it and the caret at the end.
pub fn fill(field: &Entity<TextField>, text: &str, cx: &mut VisualTestContext) {
    field.update_in(cx, |field, window, cx| {
        field.set_text(text, cx);
        field.focus(window, cx);
    });
    cx.run_until_parked();
}

/// A point `x` pixels into the box of the field `name`, at the middle of its row `row`.
pub fn inside(cx: &mut VisualTestContext, name: &'static str, x: f32, row: usize) -> Point<Pixels> {
    let bounds = cx.debug_bounds(name).expect(name);
    let y = if name == "line" {
        f32::from(bounds.size.height) / 2.0
    } else {
        4.0 + 16.0 * row as f32 + 8.0
    };
    bounds.origin + point(px(x), px(y))
}

pub fn press(cx: &mut VisualTestContext, at: Point<Pixels>, clicks: usize, modifiers: Modifiers) {
    cx.simulate_event(MouseDownEvent {
        position: at,
        modifiers,
        button: MouseButton::Left,
        click_count: clicks,
        first_mouse: false,
    });
    cx.simulate_event(MouseUpEvent {
        position: at,
        modifiers,
        button: MouseButton::Left,
        click_count: clicks,
    });
}

/// The word movement keys of the machine the test runs on.
pub fn word(key: &str) -> String {
    let modifier = if cfg!(target_os = "macos") {
        "alt"
    } else {
        "ctrl"
    };
    format!("{modifier}-{key}")
}

/// The keys to the start and end of a line.
pub fn line_key(end: bool) -> &'static str {
    match (cfg!(target_os = "macos"), end) {
        (true, false) => "cmd-left",
        (true, true) => "cmd-right",
        (false, false) => "home",
        (false, true) => "end",
    }
}

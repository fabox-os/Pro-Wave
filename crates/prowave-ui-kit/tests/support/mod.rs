//! A window with controls in it, driven through GPUI's test context: what the owner holds, and
//! everything the controls told it.

// Each test binary uses its own part of these.
#![allow(dead_code)]

use std::rc::Rc;

use gpui::{
    div, point, px, AnyElement, Bounds, Context, FocusHandle, InteractiveElement, IntoElement,
    KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement,
    Pixels, Point, Render, Styled, TestAppContext, VisualTestContext, Window,
};
use prowave_ui_kit::Edit;

/// Draws the controls under test from the owner's state.
type Build = Rc<dyn Fn(&mut Owner, &mut Context<Owner>) -> AnyElement>;

/// The owner of the controls: it holds the values, as a program's view does.
pub struct Owner {
    pub value: f32,
    pub on: bool,
    /// Whether the controls are drawn at all.
    pub shown: bool,
    pub edits: Vec<Edit>,
    /// Anything a button or a slot reported.
    pub events: Vec<String>,
    pub focus: FocusHandle,
    build: Build,
}

impl Owner {
    /// What a value control calls: record, apply, redraw.
    pub fn edit(
        cx: &mut Context<Self>,
    ) -> impl Fn(&Edit, &mut Window, &mut gpui::App) + 'static + use<> {
        let owner = cx.entity();
        move |edit, _, cx| {
            owner.update(cx, |owner, cx| {
                owner.edits.push(*edit);
                if let Edit::Change(value) = *edit {
                    owner.value = value;
                }
                cx.notify();
            });
        }
    }
}

impl Render for Owner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let controls = self.shown.then(|| (self.build.clone())(self, cx));
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(|event, window, cx| {
                if event.keystroke.key == "tab" {
                    window.focus_next(cx);
                }
            })
            // Away from the edges, so that a drag has room in every direction.
            .pt(px(300.0))
            .pl(px(300.0))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(20.0))
            .children(controls)
    }
}

/// Opens a window whose controls are drawn by `build`, with the focus on the window's view.
pub fn open(
    cx: &mut TestAppContext,
    value: f32,
    build: impl Fn(&mut Owner, &mut Context<Owner>) -> AnyElement + 'static,
) -> (gpui::Entity<Owner>, &mut VisualTestContext) {
    cx.update(prowave_ui_kit::init);
    let (owner, cx) = cx.add_window_view(|window, cx| {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Owner {
            value,
            on: false,
            shown: true,
            edits: Vec::new(),
            events: Vec::new(),
            focus,
            build: Rc::new(build),
        }
    });
    cx.run_until_parked();
    (owner, cx)
}

pub fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("nothing drawn called {selector}"))
}

pub fn center(cx: &mut VisualTestContext, selector: &'static str) -> Point<Pixels> {
    bounds(cx, selector).center()
}

/// `from` moved by `(dx, dy)` pixels.
pub fn off(from: Point<Pixels>, dx: f32, dy: f32) -> Point<Pixels> {
    point(from.x + px(dx), from.y + px(dy))
}

pub fn down(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
}

/// A move with the left button held.
pub fn move_to(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
}

pub fn fine_move_to(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::shift());
}

pub fn up(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
}

/// Presses at `from`, goes through `to` and lets go at the last of them.
pub fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: &[Point<Pixels>]) {
    down(cx, from);
    let mut last = from;
    for &next in to {
        move_to(cx, next);
        last = next;
    }
    up(cx, last);
}

/// The second press and release of a double click, which the platform counts.
pub fn second_click(cx: &mut VisualTestContext, at: Point<Pixels>) {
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
}

/// Presses and releases a key; GPUI's own `simulate_keystrokes` never releases.
pub fn key(cx: &mut VisualTestContext, name: &'static str) {
    cx.simulate_keystrokes(name);
    let keystroke = Keystroke::parse(name).expect("a key name");
    cx.simulate_event(KeyUpEvent { keystroke });
}

/// The edits so far, taken away.
pub fn edits(owner: &gpui::Entity<Owner>, cx: &mut VisualTestContext) -> Vec<Edit> {
    owner.update(cx, |owner, _| std::mem::take(&mut owner.edits))
}

pub fn events(owner: &gpui::Entity<Owner>, cx: &mut VisualTestContext) -> Vec<String> {
    owner.update(cx, |owner, _| std::mem::take(&mut owner.events))
}

pub fn value(owner: &gpui::Entity<Owner>, cx: &mut VisualTestContext) -> f32 {
    owner.read_with(cx, |owner, _| owner.value)
}

/// Asserts that `edits` are one whole gesture ending at `last`.
#[track_caller]
pub fn assert_one_gesture(edits: &[Edit], last: f32) {
    assert!(edits.len() >= 3, "{edits:?}");
    assert_eq!(edits[0], Edit::Begin, "{edits:?}");
    assert_eq!(edits[edits.len() - 1], Edit::End, "{edits:?}");
    for edit in &edits[1..edits.len() - 1] {
        assert!(matches!(edit, Edit::Change(_)), "{edits:?}");
    }
    let Edit::Change(value) = edits[edits.len() - 2] else {
        unreachable!();
    };
    assert_close(value, last);
}

#[track_caller]
pub fn assert_close(value: f32, expected: f32) {
    assert!((value - expected).abs() < 1e-3, "{value} is not {expected}");
}

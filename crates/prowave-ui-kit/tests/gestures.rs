//! The value controls, driven by the pointer and the keys through GPUI's test context: what they
//! tell their owner, and when a gesture starts and ends.

mod support;

use gpui::{
    div, point, px, AnyElement, Context, IntoElement, Modifiers, ParentElement, ScrollDelta,
    ScrollEvent, Styled, TestAppContext, TouchPhase,
};
use prowave_ui_kit::{DragValue, Edit, Fader, Knob, Slider, Taper};
use support::*;

/// A fader over 0 to 1 with 200 pixels of travel (230 high, its cap 30).
fn fader(owner: &mut Owner, cx: &mut Context<Owner>) -> AnyElement {
    div()
        .w(px(30.0))
        .h(px(230.0))
        .child(
            Fader::new("fader", owner.value, Taper::linear(0.0, 1.0))
                .default_value(0.5)
                .marks(&[0.0, 0.5, 1.0])
                .format(|v| format!("{v:.2}"))
                .on_edit(Owner::edit(cx)),
        )
        .into_any_element()
}

fn pan(owner: &mut Owner, cx: &mut Context<Owner>) -> AnyElement {
    Knob::pan("pan", owner.value)
        .on_edit(Owner::edit(cx))
        .into_any_element()
}

/// A thin slider 200 pixels wide: 190 pixels of travel, the thumb 5 in from each end.
fn slider(owner: &mut Owner, cx: &mut Context<Owner>) -> AnyElement {
    Slider::new("slider", owner.value, Taper::linear(0.0, 1.0))
        .width(200.0)
        .default_value(0.25)
        .on_edit(Owner::edit(cx))
        .into_any_element()
}

/// A whole number from 0 to 100, one step every four points.
fn whole(owner: &mut Owner, cx: &mut Context<Owner>) -> AnyElement {
    DragValue::new("whole", owner.value, 0.0, 100.0, 0.25)
        .step(1.0)
        .default_value(50.0)
        .on_edit(Owner::edit(cx))
        .into_any_element()
}

#[gpui::test]
fn a_fader_drag_is_one_gesture_of_relative_steps(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.5, fader);
    let at = center(cx, "fader");

    down(cx, at);
    assert_eq!(edits(&owner, cx), [], "a press alone changes nothing");
    move_to(cx, off(at, 0.0, -20.0));
    let first = edits(&owner, cx);
    assert_eq!(first[0], Edit::Begin);
    assert_close(value(&owner, cx), 0.6);
    // Sideways is no part of a fader's drag, and it goes on outside the fader.
    move_to(cx, off(at, 250.0, -20.0));
    assert_eq!(edits(&owner, cx), []);
    move_to(cx, off(at, 250.0, -50.0));
    assert_close(value(&owner, cx), 0.75);
    assert_eq!(edits(&owner, cx).len(), 1);
    up(cx, off(at, 250.0, -50.0));
    assert_eq!(edits(&owner, cx), [Edit::End]);

    // Let go: the pointer no longer moves it.
    cx.simulate_mouse_move(off(at, 0.0, -90.0), None, Modifiers::none());
    assert_eq!(edits(&owner, cx), []);
    assert_close(value(&owner, cx), 0.75);
}

#[gpui::test]
fn shift_makes_the_drag_five_times_finer_without_a_jump(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.5, fader);
    let at = center(cx, "fader");

    down(cx, at);
    fine_move_to(cx, off(at, 0.0, -50.0));
    assert_close(value(&owner, cx), 0.55);
    move_to(cx, off(at, 0.0, -70.0));
    assert_close(value(&owner, cx), 0.65);
    fine_move_to(cx, off(at, 0.0, -90.0));
    assert_close(value(&owner, cx), 0.67);
    up(cx, off(at, 0.0, -90.0));
    assert_one_gesture(&edits(&owner, cx), 0.67);
}

#[gpui::test]
fn the_travel_ends_and_the_way_back_answers_at_once(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.5, fader);
    let at = center(cx, "fader");

    down(cx, at);
    move_to(cx, off(at, 0.0, -280.0));
    assert_close(value(&owner, cx), 1.0);
    move_to(cx, off(at, 0.0, -260.0));
    assert_close(value(&owner, cx), 0.9);
    up(cx, off(at, 0.0, -260.0));
}

#[gpui::test]
fn a_click_changes_nothing_and_a_double_click_goes_back_to_the_default(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.9, fader);
    let at = center(cx, "fader");

    cx.simulate_click(at, Modifiers::none());
    assert_eq!(edits(&owner, cx), []);
    second_click(cx, at);
    assert_eq!(
        edits(&owner, cx),
        [Edit::Begin, Edit::Change(0.5), Edit::End]
    );
    // Already there: nothing to report.
    second_click(cx, at);
    assert_eq!(edits(&owner, cx), []);
}

#[gpui::test]
fn a_release_that_never_arrives_ends_the_gesture_at_the_next_move(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.5, fader);
    let at = center(cx, "fader");

    down(cx, at);
    move_to(cx, off(at, 0.0, -20.0));
    cx.simulate_mouse_move(off(at, 0.0, -60.0), None, Modifiers::none());
    let told = edits(&owner, cx);
    assert_eq!(told.last(), Some(&Edit::End), "{told:?}");
    assert_close(value(&owner, cx), 0.6);
    move_to(cx, off(at, 0.0, -80.0));
    assert_eq!(edits(&owner, cx), []);
}

#[gpui::test]
fn a_control_that_goes_away_during_a_drag_still_ends_it(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.5, fader);
    let at = center(cx, "fader");

    down(cx, at);
    move_to(cx, off(at, 0.0, -20.0));
    edits(&owner, cx);
    owner.update(cx, |owner, cx| {
        owner.shown = false;
        cx.notify();
    });
    cx.run_until_parked();
    // The state goes with the frame after the one that no longer draws the control.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(edits(&owner, cx), [Edit::End]);
}

#[gpui::test]
fn a_disabled_fader_says_nothing(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.5, |owner, cx| {
        div()
            .w(px(30.0))
            .h(px(230.0))
            .child(
                Fader::new("fader", owner.value, Taper::linear(0.0, 1.0))
                    .default_value(0.0)
                    .disabled(true)
                    .on_edit(Owner::edit(cx)),
            )
            .into_any_element()
    });
    let at = center(cx, "fader");
    drag(cx, at, &[off(at, 0.0, -40.0)]);
    second_click(cx, at);
    key(cx, "tab");
    key(cx, "up");
    assert_eq!(edits(&owner, cx), []);
}

#[gpui::test]
fn the_keys_move_a_focused_fader_a_gesture_at_a_time(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.5, fader);
    key(cx, "up");
    assert_eq!(edits(&owner, cx), [], "not focused yet");

    key(cx, "tab");
    key(cx, "up");
    assert_one_gesture(&edits(&owner, cx), 0.51);
    key(cx, "shift-down");
    assert_one_gesture(&edits(&owner, cx), 0.508);
    key(cx, "pageup");
    assert_one_gesture(&edits(&owner, cx), 0.608);
    key(cx, "home");
    assert_one_gesture(&edits(&owner, cx), 0.0);
    key(cx, "left");
    assert_eq!(edits(&owner, cx), [], "already at the bottom");
    key(cx, "end");
    assert_one_gesture(&edits(&owner, cx), 1.0);
    key(cx, "backspace");
    assert_one_gesture(&edits(&owner, cx), 0.5);
    key(cx, "ctrl-up");
    assert_eq!(edits(&owner, cx), [], "the program's keys pass");
}

#[gpui::test]
fn a_pan_knob_moves_a_hundredth_per_point_and_centres_on_a_double_click(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.0, pan);
    let at = center(cx, "pan");

    drag(cx, at, &[off(at, 0.0, -30.0)]);
    assert_one_gesture(&edits(&owner, cx), 0.3);
    drag(cx, at, &[off(at, 40.0, 0.0)]);
    assert_eq!(edits(&owner, cx), [], "only up and down turn it");
    down(cx, at);
    fine_move_to(cx, off(at, 0.0, 30.0));
    up(cx, off(at, 0.0, 30.0));
    assert_one_gesture(&edits(&owner, cx), 0.24);
    second_click(cx, at);
    assert_one_gesture(&edits(&owner, cx), 0.0);
}

#[gpui::test]
fn the_wheel_turns_only_a_knob_that_asks_for_it(cx: &mut TestAppContext) {
    let wheel = |cx: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>, lines: f32| {
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Lines(point(0.0, lines)),
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Moved,
            ..Default::default()
        });
    };
    let (owner, cx) = open(cx, 0.0, |owner, cx| {
        div()
            .flex()
            .gap(px(40.0))
            .child(Knob::pan("still", owner.value).on_edit(Owner::edit(cx)))
            .child(
                Knob::pan("turns", owner.value)
                    .wheel()
                    .on_edit(Owner::edit(cx)),
            )
            .into_any_element()
    });
    let still = center(cx, "still");
    wheel(cx, still, 1.0);
    assert_eq!(edits(&owner, cx), []);
    let turns = center(cx, "turns");
    wheel(cx, turns, 1.0);
    assert_one_gesture(&edits(&owner, cx), 0.02);
    wheel(cx, turns, -1.0);
    assert_one_gesture(&edits(&owner, cx), 0.0);
}

#[gpui::test]
fn a_slider_goes_where_it_is_pressed_and_follows(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.0, slider);
    let left = bounds(cx, "slider").left();
    let middle = center(cx, "slider").y;
    let at = |fraction: f32| point(left + px(5.0 + 190.0 * fraction), middle);

    down(cx, at(0.5));
    let told = edits(&owner, cx);
    assert_eq!(told[0], Edit::Begin);
    assert_close(value(&owner, cx), 0.5);
    move_to(cx, at(0.75));
    assert_close(value(&owner, cx), 0.75);
    move_to(cx, off(at(0.75), 0.0, 40.0));
    assert_eq!(edits(&owner, cx).len(), 1, "up and down are no part of it");
    move_to(cx, at(2.0));
    assert_close(value(&owner, cx), 1.0);
    up(cx, at(2.0));
    assert_eq!(edits(&owner, cx).last(), Some(&Edit::End));

    // With Shift the pointer's travel counts, five times finer.
    down(cx, at(0.5));
    cx.simulate_mouse_up(at(0.5), gpui::MouseButton::Left, Modifiers::none());
    assert_close(value(&owner, cx), 0.5);
    edits(&owner, cx);
    cx.simulate_mouse_down(at(0.2), gpui::MouseButton::Left, Modifiers::shift());
    assert_eq!(edits(&owner, cx), [], "Shift does not jump");
    fine_move_to(cx, off(at(0.2), 95.0, 0.0));
    assert_close(value(&owner, cx), 0.6);
    up(cx, off(at(0.2), 95.0, 0.0));
    assert_one_gesture(&edits(&owner, cx), 0.6);

    second_click(cx, at(0.9));
    assert_one_gesture(&edits(&owner, cx), 0.25);
}

#[gpui::test]
fn a_drag_value_steps_every_four_points_however_slowly(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 10.0, whole);
    let at = center(cx, "whole");

    down(cx, at);
    for y in 1..=40 {
        move_to(cx, off(at, 0.0, -(y as f32)));
    }
    up(cx, off(at, 0.0, -40.0));
    let told = edits(&owner, cx);
    assert_one_gesture(&told, 20.0);
    for edit in &told {
        if let Edit::Change(value) = edit {
            assert_eq!(value.fract(), 0.0, "{told:?}");
        }
    }
    assert_eq!(told.len(), 12, "ten steps between Begin and End");

    second_click(cx, at);
    assert_one_gesture(&edits(&owner, cx), 50.0);
    key(cx, "tab");
    key(cx, "up");
    assert_one_gesture(&edits(&owner, cx), 51.0);
}

/// [`whole`] that a click opens a field on.
fn typed(owner: &mut Owner, cx: &mut Context<Owner>) -> AnyElement {
    DragValue::new("typed", owner.value, 0.0, 100.0, 0.25)
        .step(1.0)
        .typed()
        .on_edit(Owner::edit(cx))
        .into_any_element()
}

#[gpui::test]
fn a_click_on_a_typed_value_takes_a_figure(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 40.0, typed);
    cx.update(|window, _| window.activate_window());
    let at = center(cx, "typed");
    cx.simulate_click(at, Modifiers::none());
    assert_eq!(edits(&owner, cx), [], "a click alone changes nothing");
    cx.run_until_parked();
    // The field is there with the figure selected: typing replaces it.
    cx.simulate_input("72.4");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        edits(&owner, cx),
        [Edit::Begin, Edit::Change(72.0), Edit::End]
    );
    assert!(cx.debug_bounds("typed").is_some(), "the box is back");

    // Kept within the range, and Escape or what is no number changes nothing.
    for (text, keys, want) in [
        ("900", "enter", Some(100.0)),
        ("12", "escape", None),
        ("abc", "enter", None),
    ] {
        let at = center(cx, "typed");
        cx.simulate_click(at, Modifiers::none());
        cx.run_until_parked();
        cx.simulate_input(text);
        cx.simulate_keystrokes(keys);
        let changes: Vec<f32> = edits(&owner, cx)
            .into_iter()
            .filter_map(|edit| match edit {
                Edit::Change(to) => Some(to),
                _ => None,
            })
            .collect();
        assert_eq!(changes, want.into_iter().collect::<Vec<_>>(), "{text}");
    }

    // A drag is still a drag, and opens nothing.
    let at = center(cx, "typed");
    down(cx, at);
    move_to(cx, off(at, 0.0, 24.0));
    up(cx, off(at, 0.0, 24.0));
    assert!(edits(&owner, cx).contains(&Edit::Begin));
    cx.run_until_parked();
    assert!(cx.debug_bounds("typed").is_some());
}

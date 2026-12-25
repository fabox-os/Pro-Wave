//! Buttons, toggles, slots and the peak readout through GPUI's test context, and what every
//! control does about the keyboard focus and screen readers.

mod support;

use gpui::{
    div, px, AnyElement, Context, IntoElement, Modifiers, MouseButton, ParentElement, Styled,
    TestAppContext,
};
use prowave_ui_kit::{Button, ButtonLook, Knob, PeakReadout, Slot, SlotEvent};
use support::*;

fn record(
    cx: &mut Context<Owner>,
    what: &'static str,
) -> impl Fn(&mut gpui::Window, &mut gpui::App) + use<> {
    let owner = cx.entity();
    move |_, cx| owner.update(cx, |owner, _| owner.events.push(what.to_string()))
}

/// A toggle that is on or off as its owner says, a plain button, a disabled one.
fn buttons(owner: &mut Owner, cx: &mut Context<Owner>) -> AnyElement {
    let entity = cx.entity();
    div()
        .flex()
        .gap(px(20.0))
        .child(
            Button::new("mute")
                .look(ButtonLook::Letter)
                .text("M")
                .on(owner.on)
                .on_toggle(move |on, _, cx| {
                    entity.update(cx, |owner, cx| {
                        owner.on = on;
                        owner.events.push(format!("mute {on}"));
                        cx.notify();
                    });
                }),
        )
        .child(
            Button::new("dead")
                .text("No")
                .disabled(true)
                .on_click(record(cx, "dead")),
        )
        .child(
            Button::new("stop")
                .text("Stop")
                .on_click(record(cx, "stop")),
        )
        .into_any_element()
}

fn slots(cx: &mut Context<Owner>) -> AnyElement {
    let entity = cx.entity();
    let report = move |name: &'static str| {
        let owner = entity.clone();
        move |event: &SlotEvent, _: &mut gpui::Window, cx: &mut gpui::App| {
            let what = match event {
                SlotEvent::Open => "open",
                SlotEvent::ToggleBypass => "bypass",
                SlotEvent::Menu(_) => "menu",
                SlotEvent::ContextMenu(_) => "context",
            };
            owner.update(cx, |owner, _| owner.events.push(format!("{name} {what}")));
        }
    };
    div()
        .w(px(70.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            Slot::new("insert", "Audio FX")
                .text("Channel EQ")
                .zones()
                .on_event(report("insert")),
        )
        .child(
            Slot::new("output", "Output")
                .text("St Out")
                .on_event(report("output")),
        )
        .child(Slot::new("empty", "Audio FX").on_event(report("empty")))
        .into_any_element()
}

#[gpui::test]
fn a_toggle_asks_for_the_other_state(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.0, buttons);
    let mute = center(cx, "mute");
    cx.simulate_click(mute, Modifiers::none());
    cx.simulate_click(mute, Modifiers::none());
    assert_eq!(events(&owner, cx), ["mute true", "mute false"]);

    // A press that is let go elsewhere is no click.
    down(cx, mute);
    move_to(cx, off(mute, 0.0, 80.0));
    up(cx, off(mute, 0.0, 80.0));
    assert_eq!(events(&owner, cx), [] as [&str; 0]);
}

#[gpui::test]
fn buttons_answer_space_and_enter_and_a_disabled_one_answers_nothing(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.0, buttons);
    let dead = center(cx, "dead");
    cx.simulate_click(dead, Modifiers::none());
    assert_eq!(events(&owner, cx), [] as [&str; 0]);

    key(cx, "tab");
    key(cx, "space");
    assert_eq!(events(&owner, cx), ["mute true"]);
    // The disabled button is no stop of the Tab round.
    key(cx, "tab");
    key(cx, "enter");
    assert_eq!(events(&owner, cx), ["stop"]);
}

#[gpui::test]
fn a_press_on_a_control_leaves_the_keyboard_focus_where_it_is(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.0, |owner, cx| {
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(20.0))
            .child(buttons(owner, cx))
            .child(slots(cx))
            .child(Knob::pan("pan", owner.value).on_edit(Owner::edit(cx)))
            .into_any_element()
    });
    for name in ["mute", "insert-open", "output", "empty", "pan"] {
        let at = center(cx, name);
        drag(cx, at, &[]);
        let kept = owner.read_with(cx, |owner, _| owner.focus.clone());
        assert!(
            cx.update(|window, _| kept.is_focused(window)),
            "{name} took the focus"
        );
    }
}

#[gpui::test]
fn the_three_parts_of_an_effect_slot_bypass_open_and_offer_a_menu(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.0, |_, cx| slots(cx));
    for (part, asked) in [
        ("insert-bypass", "insert bypass"),
        ("insert-open", "insert open"),
        ("insert-menu", "insert menu"),
        ("output", "output menu"),
        ("empty", "empty menu"),
    ] {
        let at = center(cx, part);
        cx.simulate_click(at, Modifiers::none());
        assert_eq!(events(&owner, cx), [asked], "{part}");
    }
}

#[gpui::test]
fn a_right_click_asks_a_filled_slot_for_its_context_menu(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.0, |_, cx| slots(cx));
    for part in ["insert-bypass", "insert-open", "output", "empty"] {
        let at = center(cx, part);
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    }
    assert_eq!(
        events(&owner, cx),
        ["insert context", "insert context", "output context"]
    );
}

#[gpui::test]
fn enter_and_space_work_a_focused_slot(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.0, |_, cx| slots(cx));
    key(cx, "tab");
    key(cx, "enter");
    key(cx, "space");
    assert_eq!(events(&owner, cx), ["insert open", "insert open"]);
    key(cx, "tab");
    key(cx, "enter");
    assert_eq!(events(&owner, cx), ["output menu"]);
}

#[gpui::test]
fn a_click_on_the_peak_figure_asks_to_reset_it(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 0.0, |_, cx| {
        div()
            .flex()
            .w(px(40.0))
            .child(PeakReadout::new("peak", 1.5).on_reset(record(cx, "reset")))
            .into_any_element()
    });
    let at = center(cx, "peak");
    cx.simulate_click(at, Modifiers::none());
    assert_eq!(events(&owner, cx), ["reset"]);
}

#[gpui::test]
fn screen_readers_are_told_what_each_control_is(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, 0.25, |owner, cx| {
        div()
            .flex()
            .flex_col()
            .child(buttons(owner, cx))
            .child(Knob::pan("pan", owner.value).on_edit(Owner::edit(cx)))
            .into_any_element()
    });
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let tree = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree");
    for said in ["\"Slider\"", "\"Pan\"", "0.25", "\"Button\"", "\"Stop\""] {
        assert!(tree.contains(said), "{said} is missing from {tree}");
    }
}

//! What the platform's text input asks of a field: the composition of an input method, ranges in
//! UTF-16 units and where the text is on screen.

mod field_support;

use field_support::*;
use gpui::{px, Entity, EntityInputHandler, Modifiers, TestAppContext, VisualTestContext};
use prowave_ui_kit::{TextField, TextFieldEvent};

/// The input method puts `text` under composition with `caret` (UTF-16, within `text`).
fn compose(field: &Entity<TextField>, text: &str, caret: usize, cx: &mut VisualTestContext) {
    field.update_in(cx, |field, window, cx| {
        field.replace_and_mark_text_in_range(None, text, Some(caret..caret), window, cx);
    });
    cx.run_until_parked();
}

fn commit(field: &Entity<TextField>, text: &str, cx: &mut VisualTestContext) {
    field.update_in(cx, |field, window, cx| {
        field.replace_text_in_range(None, text, window, cx);
    });
    cx.run_until_parked();
}

fn marked(field: &Entity<TextField>, cx: &mut VisualTestContext) -> Option<std::ops::Range<usize>> {
    field.update_in(cx, |field, window, cx| field.marked_text_range(window, cx))
}

fn selection_utf16(
    field: &Entity<TextField>,
    cx: &mut VisualTestContext,
) -> std::ops::Range<usize> {
    field.update_in(cx, |field, window, cx| {
        field
            .selected_text_range(false, window, cx)
            .expect("a selection")
            .range
    })
}

#[gpui::test]
fn marked_text_is_replaced_until_it_is_committed(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = line(&owner, cx);
    fill(&field, "🎹 ", cx);
    events(&owner, cx);
    compose(&field, "に", 1, cx);
    assert_eq!(text(&field, cx), "🎹 に");
    assert_eq!(
        marked(&field, cx),
        Some(3..4),
        "after the two units of the emoji"
    );
    assert_eq!(selection_utf16(&field, cx), 4..4);
    compose(&field, "にほん", 3, cx);
    assert_eq!(text(&field, cx), "🎹 にほん");
    assert_eq!(marked(&field, cx), Some(3..6));
    // A part of the composition selected, as when it is being converted.
    field.update_in(cx, |field, window, cx| {
        field.replace_and_mark_text_in_range(None, "日本", Some(0..2), window, cx);
    });
    assert_eq!(selected(&field, cx), 5..11);
    commit(&field, "日本", cx);
    assert_eq!(
        (text(&field, cx), marked(&field, cx)),
        ("🎹 日本".into(), None)
    );
    assert!(matches!(
        events(&owner, cx).last(),
        Some(TextFieldEvent::Changed(t)) if t.as_ref() == "🎹 日本"
    ));
    // The whole composition is one undo step.
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(&field, cx), "🎹 ");
}

#[gpui::test]
fn return_and_the_arrows_are_the_input_method_s_while_it_composes(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = line(&owner, cx);
    fill(&field, "a", cx);
    compose(&field, "ni", 2, cx);
    events(&owner, cx);
    cx.simulate_keystrokes("enter left backspace tab");
    assert_eq!(events(&owner, cx), []);
    assert_eq!(
        (text(&field, cx), selected(&field, cx)),
        ("ani".into(), 3..3)
    );
    assert!(focused(&field, cx));
    // Escape drops the composition and keeps the edit open.
    cx.simulate_keystrokes("escape");
    assert_eq!((text(&field, cx), marked(&field, cx)), ("a".into(), None));
    assert!(focused(&field, cx));
}

#[gpui::test]
fn losing_the_field_keeps_what_was_being_composed(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = line(&owner, cx);
    fill(&field, "", cx);
    compose(&field, "ha", 2, cx);
    events(&owner, cx);
    cx.simulate_click(gpui::point(px(500.0), px(300.0)), Modifiers::none());
    assert_eq!(marked(&field, cx), None);
    assert_eq!(text(&field, cx), "ha");
    assert!(matches!(
        events(&owner, cx)[..],
        [TextFieldEvent::Commit { ref text, .. }] if text.as_ref() == "ha"
    ));
}

#[gpui::test]
fn ranges_are_in_utf16_units_and_have_a_place_on_screen(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = line(&owner, cx);
    fill(&field, "e🙂漢", cx);
    let at = inside(cx, "line", 0.0, 0);
    field.update_in(cx, |field, window, cx| {
        assert_eq!(field.text_length_utf16(window, cx), Some(4));
        field.set_selected_text_range(1..3, window, cx);
        assert_eq!(field.selection(), 1..5);
        let mut adjusted = None;
        // A range inside a surrogate pair takes the whole character.
        let part = field.text_for_range(2..4, &mut adjusted, window, cx);
        assert_eq!((part.as_deref(), adjusted), (Some("漢"), Some(3..4)));
        field.set_selected_text_range(3..99, window, cx);
        assert_eq!(field.selection(), 5..8);

        let element = gpui::Bounds::default();
        let all = field
            .bounds_for_range(0..4, element, window, cx)
            .expect("painted");
        let start = field
            .bounds_for_range(0..0, element, window, cx)
            .expect("painted");
        assert!(all.size.width > px(20.0), "{all:?}");
        assert!(start.origin.x >= at.x && start.origin.x < at.x + px(10.0));
        assert_eq!(start.size.width, px(0.0));
        let found = field.character_index_for_point(all.origin, window, cx);
        assert_eq!(found, Some(0));
        let end = gpui::point(all.right(), all.center().y);
        assert_eq!(field.character_index_for_point(end, window, cx), Some(4));
    });
}

#[gpui::test]
fn the_platform_reaches_the_field_that_has_the_focus(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let (one, other) = (line(&owner, cx), lines(&owner, cx));
    // Typed text comes through the input handler the focused field installed when painted.
    fill(&one, "", cx);
    cx.simulate_input("ab");
    fill(&other, "", cx);
    cx.simulate_input("cd");
    assert_eq!(
        (text(&one, cx), text(&other, cx)),
        ("ab".into(), "cd".into())
    );
}

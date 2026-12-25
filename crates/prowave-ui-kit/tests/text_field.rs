//! The text field through GPUI's test context: typing, the keys, the clipboard, the pointer,
//! and how an edit ends.

mod field_support;

use field_support::*;
use gpui::{Modifiers, MouseButton, TestAppContext};
use prowave_ui_kit::{in_text_field, typing_in_field, CommitBy, TextFieldEvent};

fn commit(text: &str, by: CommitBy) -> TextFieldEvent {
    TextFieldEvent::Commit {
        text: text.to_string().into(),
        by,
    }
}

fn changed(text: &str) -> TextFieldEvent {
    TextFieldEvent::Changed(text.to_string().into())
}

#[gpui::test]
fn typing_and_the_caret_keys_edit_the_text(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = line(&owner, cx);
    let at = inside(cx, "line", 10.0, 0);
    cx.simulate_click(at, Modifiers::none());
    assert!(focused(&field, cx));
    cx.simulate_input("kick");
    assert_eq!(text(&field, cx), "kick");
    assert_eq!(
        events(&owner, cx),
        [changed("k"), changed("ki"), changed("kic"), changed("kick")]
    );
    cx.simulate_keystrokes("left left s backspace delete");
    assert_eq!(text(&field, cx), "kik");
    cx.simulate_keystrokes(line_key(false));
    cx.simulate_keystrokes("a space shift-right shift-right");
    assert_eq!(
        (text(&field, cx), selected(&field, cx)),
        ("a kik".into(), 2..4)
    );
    cx.simulate_keystrokes("x");
    assert_eq!(text(&field, cx), "a xk");
    // With a selection, an arrow goes to that end of it.
    cx.simulate_keystrokes("secondary-a left");
    assert_eq!(selected(&field, cx), 0..0);
    cx.simulate_keystrokes("secondary-a right");
    assert_eq!(selected(&field, cx), 4..4);
}

#[gpui::test]
fn words_move_and_delete_with_the_platform_s_modifier(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = line(&owner, cx);
    fill(&field, "bass drum loop", cx);
    cx.simulate_keystrokes(&word("left"));
    assert_eq!(selected(&field, cx), 10..10);
    cx.simulate_keystrokes(&word("shift-left"));
    assert_eq!(selected(&field, cx), 5..10);
    cx.simulate_keystrokes(&word("right"));
    assert_eq!(selected(&field, cx), 9..9);
    cx.simulate_keystrokes(&word("backspace"));
    assert_eq!(text(&field, cx), "bass  loop");
    cx.simulate_keystrokes(&word("delete"));
    assert_eq!(text(&field, cx), "bass ");
    cx.simulate_keystrokes(line_key(false));
    cx.simulate_keystrokes(&word("shift-right"));
    assert_eq!(selected(&field, cx), 0..4);
}

#[gpui::test]
fn the_clipboard_and_undo_stay_in_the_field(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = line(&owner, cx);
    let clipboard =
        |cx: &mut gpui::VisualTestContext| cx.read_from_clipboard().and_then(|item| item.text());
    fill(&field, "snare", cx);
    cx.simulate_keystrokes("secondary-a secondary-c");
    assert_eq!(clipboard(cx).as_deref(), Some("snare"));
    cx.simulate_keystrokes("right secondary-v secondary-v");
    assert_eq!(text(&field, cx), "snaresnaresnare");
    cx.simulate_keystrokes("shift-left shift-left secondary-x");
    assert_eq!(clipboard(cx).as_deref(), Some("re"));
    assert_eq!(text(&field, cx), "snaresnaresna");
    cx.simulate_keystrokes("secondary-z secondary-z");
    assert_eq!(text(&field, cx), "snaresnare");
    cx.simulate_keystrokes("secondary-shift-z");
    assert_eq!(text(&field, cx), "snaresnaresnare");
    // Nothing selected: copy leaves the clipboard alone.
    cx.simulate_keystrokes("secondary-c");
    assert_eq!(clipboard(cx).as_deref(), Some("re"));
    // A paste of several lines into one line.
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("a\nb\r\nc".into()));
    cx.simulate_keystrokes("secondary-a secondary-v");
    assert_eq!(text(&field, cx), "a b c");
}

#[gpui::test]
fn return_escape_and_tab_end_the_edit_and_give_the_focus_back(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = line(&owner, cx);
    assert!(at_home(&owner, cx));
    fill(&field, "Audio 1", cx);
    cx.simulate_input("2");
    events(&owner, cx);
    cx.simulate_keystrokes("enter");
    assert_eq!(events(&owner, cx), [commit("Audio 12", CommitBy::Enter)]);
    assert!(at_home(&owner, cx));

    fill(&field, "Audio 1", cx);
    cx.simulate_input("x");
    events(&owner, cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(events(&owner, cx), [TextFieldEvent::Cancel]);
    assert!(at_home(&owner, cx));

    fill(&field, "tab", cx);
    cx.simulate_keystrokes("tab");
    assert_eq!(events(&owner, cx), [commit("tab", CommitBy::Tab)]);
    let next = lines(&owner, cx);
    assert!(focused(&next, cx), "Tab goes on to the next field");
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(&field, cx));
    assert_eq!(events(&owner, cx), [commit("", CommitBy::Tab)]);
    // Reached with Tab, it gives the focus to its home.
    cx.simulate_keystrokes("enter");
    assert!(at_home(&owner, cx));
}

#[gpui::test]
fn a_press_outside_or_a_focus_taken_away_commits_once(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = line(&owner, cx);
    fill(&field, "lead", cx);
    let outside = gpui::point(gpui::px(500.0), gpui::px(300.0));
    cx.simulate_click(outside, Modifiers::none());
    assert_eq!(events(&owner, cx), [commit("lead", CommitBy::Blur)]);
    assert!(at_home(&owner, cx));
    // Nothing more once the edit is over.
    cx.simulate_click(outside, Modifiers::none());
    assert_eq!(events(&owner, cx), []);

    fill(&field, "pad", cx);
    cx.update(|window, cx| {
        let home = owner.read(cx).home.clone();
        window.focus(&home, cx);
    });
    cx.run_until_parked();
    assert_eq!(events(&owner, cx), [commit("pad", CommitBy::Blur)]);

    // A press on the other field moves the edit there.
    fill(&field, "one", cx);
    let other = lines(&owner, cx);
    let at = inside(cx, "lines", 5.0, 0);
    cx.simulate_click(at, Modifiers::none());
    assert!(focused(&other, cx));
    assert_eq!(events(&owner, cx), [commit("one", CommitBy::Blur)]);
    cx.simulate_keystrokes("escape");
    assert!(at_home(&owner, cx));
}

#[gpui::test]
fn another_window_taking_over_ends_nothing(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = line(&owner, cx);
    fill(&field, "keep", cx);
    events(&owner, cx);
    cx.deactivate_window();
    cx.run_until_parked();
    assert_eq!(events(&owner, cx), []);
    assert!(field.read_with(cx, |field, _| field.is_editing()));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.simulate_input("!");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        events(&owner, cx),
        [changed("keep!"), commit("keep!", CommitBy::Enter)]
    );
}

#[gpui::test]
fn a_field_that_stops_being_drawn_commits_and_lets_the_keys_go(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = line(&owner, cx);
    fill(&field, "gone", cx);
    events(&owner, cx);
    owner.update(cx, |owner, cx| {
        owner.shown = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(events(&owner, cx), [commit("gone", CommitBy::Blur)]);
    assert!(at_home(&owner, cx));
}

#[gpui::test]
fn the_pointer_places_the_caret_and_selects(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = line(&owner, cx);
    field.update(cx, |field, cx| field.set_text("kick snare hat", cx));
    cx.run_until_parked();
    let none = Modifiers::none();
    let start = inside(cx, "line", 2.0, 0);
    let end = inside(cx, "line", 190.0, 0);
    press(cx, end, 1, none);
    assert_eq!(selected(&field, cx), 14..14);
    press(cx, start, 1, none);
    assert_eq!(selected(&field, cx), 0..0);
    press(cx, end, 1, Modifiers::shift());
    assert_eq!(selected(&field, cx), 0..14);
    // Two clicks take a word, three everything.
    let in_first = inside(cx, "line", 12.0, 0);
    press(cx, in_first, 1, none);
    press(cx, in_first, 2, none);
    assert_eq!(selected(&field, cx), 0..4);
    press(cx, in_first, 3, none);
    assert_eq!(selected(&field, cx), 0..14);
    // A drag, out past the end of the box.
    cx.simulate_mouse_down(start, MouseButton::Left, none);
    let beyond = gpui::point(end.x + gpui::px(300.0), end.y + gpui::px(40.0));
    cx.simulate_mouse_move(beyond, MouseButton::Left, none);
    cx.simulate_mouse_up(beyond, MouseButton::Left, none);
    assert_eq!(selected(&field, cx), 0..14);
    cx.simulate_mouse_move(start, None, none);
    assert_eq!(selected(&field, cx), 0..14, "the drag is over");
    // A drag by words.
    cx.simulate_event(gpui::MouseDownEvent {
        position: in_first,
        modifiers: none,
        button: MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_move(end, MouseButton::Left, none);
    assert_eq!(selected(&field, cx), 0..14);
    cx.simulate_mouse_move(in_first, MouseButton::Left, none);
    assert_eq!(selected(&field, cx), 0..4);
    cx.simulate_mouse_up(in_first, MouseButton::Left, none);
}

#[gpui::test]
fn a_long_line_scrolls_to_its_caret(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = line(&owner, cx);
    let long = "0123456789 ".repeat(12);
    fill(&field, &long, cx);
    // At the end: a press at the left edge lands well into the text.
    let left = inside(cx, "line", 6.0, 0);
    press(cx, left, 1, Modifiers::none());
    assert!(
        selected(&field, cx).start > 60,
        "{:?}",
        selected(&field, cx)
    );
    cx.simulate_keystrokes(line_key(false));
    press(cx, left, 1, Modifiers::none());
    assert_eq!(selected(&field, cx), 0..0);
}

#[gpui::test]
fn several_lines_take_breaks_and_move_up_and_down(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = lines(&owner, cx);
    fill(&field, "", cx);
    cx.simulate_input("alpha");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("be");
    cx.simulate_keystrokes("shift-enter");
    cx.simulate_input("gamma");
    assert_eq!(text(&field, cx), "alpha\nbe\ngamma");
    // The column is kept across a shorter line.
    cx.simulate_keystrokes("up");
    assert_eq!(selected(&field, cx), 8..8);
    cx.simulate_keystrokes("up");
    assert_eq!(selected(&field, cx), 5..5);
    cx.simulate_keystrokes("up");
    assert_eq!(selected(&field, cx), 0..0, "above the first line");
    cx.simulate_keystrokes("down down down");
    assert_eq!(selected(&field, cx), 14..14);
    cx.simulate_keystrokes(line_key(false));
    assert_eq!(selected(&field, cx), 9..9);
    cx.simulate_keystrokes("shift-up");
    assert_eq!(selected(&field, cx), 6..9);
    let at = inside(cx, "lines", 2.0, 1);
    press(cx, at, 1, Modifiers::none());
    assert_eq!(selected(&field, cx), 6..6);
    press(cx, at, 3, Modifiers::none());
    assert_eq!(selected(&field, cx), 6..8);
    // Escape leaves the text and ends the edit.
    events(&owner, cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(events(&owner, cx), [TextFieldEvent::Cancel]);
    assert_eq!(text(&field, cx), "alpha\nbe\ngamma");
}

#[gpui::test]
fn a_wrapped_line_has_rows_with_their_own_ends(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = lines(&owner, cx);
    let long = "wrap ".repeat(16);
    fill(&field, &long, cx);
    cx.simulate_keystrokes(line_key(false));
    let start_of_last = selected(&field, cx).start;
    assert!(
        start_of_last > 0 && start_of_last.is_multiple_of(5),
        "{start_of_last}"
    );
    cx.simulate_keystrokes("up");
    let above = selected(&field, cx).start;
    assert!(above < start_of_last && above.is_multiple_of(5), "{above}");
    // End stays on the row, before the blank the line wrapped at.
    cx.simulate_keystrokes(line_key(true));
    assert_eq!(selected(&field, cx).start, start_of_last - 1);
    cx.simulate_keystrokes(line_key(false));
    assert_eq!(selected(&field, cx).start, above);
}

#[gpui::test]
fn many_lines_scroll_to_the_caret(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = lines(&owner, cx);
    let many: Vec<String> = (0..40).map(|i| format!("line {i}")).collect();
    let many = many.join("\n");
    fill(&field, &many, cx);
    // The caret is at the end, so the first visible row is near it.
    let at = inside(cx, "lines", 2.0, 0);
    press(cx, at, 1, Modifiers::none());
    let near_end = selected(&field, cx).start;
    assert!(near_end > many.len() - 60, "{near_end}");
    cx.simulate_keystrokes("pageup pageup");
    assert!(selected(&field, cx).start < near_end - 30);
    cx.simulate_keystrokes("secondary-a left");
    let at = inside(cx, "lines", 2.0, 0);
    press(cx, at, 1, Modifiers::none());
    assert_eq!(selected(&field, cx), 0..0, "scrolled back to the top");
}

#[derive(Default)]
struct Letters(Vec<String>);

impl gpui::Global for Letters {}

/// The test a program's key commands make: letters are commands only outside a field.
#[gpui::test]
fn single_letter_commands_leave_a_field_its_letters(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    cx.update(|_, cx| {
        cx.set_global(Letters::default());
        cx.intercept_keystrokes(|event, _, cx| {
            if !in_text_field(&event.context_stack) {
                cx.global_mut::<Letters>()
                    .0
                    .push(event.keystroke.key.clone());
                cx.stop_propagation();
            }
        })
        .detach();
    });
    cx.simulate_keystrokes("r m space");
    assert!(!cx.update(|window, cx| typing_in_field(window, cx)));
    let field = line(&owner, cx);
    let at = inside(cx, "line", 4.0, 0);
    cx.simulate_click(at, Modifiers::none());
    assert!(cx.update(|window, cx| typing_in_field(window, cx)));
    cx.simulate_keystrokes("s space x backspace enter");
    assert_eq!(text(&field, cx), "s ");
    cx.simulate_keystrokes("k");
    let letters = cx.update(|_, cx| cx.global::<Letters>().0.clone());
    assert_eq!(letters, ["r", "m", "space", "k"]);
}

#[gpui::test]
fn a_disabled_field_takes_nothing(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let field = line(&owner, cx);
    field.update(cx, |field, cx| {
        field.set_text("fixed", cx);
        field.set_disabled(true, cx);
    });
    cx.run_until_parked();
    let at = inside(cx, "line", 4.0, 0);
    cx.simulate_click(at, Modifiers::none());
    assert!(!focused(&field, cx));
    cx.simulate_keystrokes("x");
    assert_eq!(text(&field, cx), "fixed");
    assert_eq!(events(&owner, cx), []);
}

//! The table through GPUI's test context: only the rows in view are built, the pointer and the
//! keys select, the header asks for a sort, columns resize and cells are edited in place.

mod table_support;

use gpui::{px, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext};
use prowave_ui_kit::TableEvent;
use table_support::*;

const ROWS: usize = 50_000;

/// Command on a Mac, Control elsewhere.
fn secondary() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers::command()
    } else {
        Modifiers::control()
    }
}

#[gpui::test]
fn only_the_rows_in_view_are_built(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, ROWS);
    let built = built_rows(&owner, cx);
    // 200 pixels of 18 point rows.
    assert!(built.len() >= 10 && built.len() < 30, "{built:?}");
    assert!(cx.debug_bounds("t:0:0").is_some());
    assert!(cx.debug_bounds("t:200:0").is_none());

    let table = table(&owner, cx);
    table.update(cx, |table, cx| table.reveal(ROWS - 1, cx));
    cx.run_until_parked();
    let built = built_rows(&owner, cx);
    assert!(built.contains(&(ROWS - 1)), "{built:?}");
    assert!(built.len() < 40);
    let last = bounds(cx, "t:49999:0");
    let area = bounds(cx, "t");
    assert!(
        last.bottom() <= area.bottom() + px(0.5),
        "{last:?} {area:?}"
    );
}

#[gpui::test]
fn the_wheel_and_the_scrollbar_move_the_rows(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, ROWS);
    let table = table(&owner, cx);
    let at = bounds(cx, "t:3:0").center();
    wheel(cx, at, 0.0, -180.0);
    let offset = |cx: &mut gpui::VisualTestContext| {
        f32::from(table.read_with(cx, |t, _| t.scroll()).offset().y)
    };
    assert_eq!(offset(cx), -180.0);
    assert!(cx.debug_bounds("t:12:0").is_some());

    // A drag of the thumb to the bottom of its track.
    let track = bounds(cx, "t-v");
    let thumb = gpui::point(track.center().x, track.origin.y + px(4.0));
    cx.simulate_mouse_down(thumb, MouseButton::Left, Modifiers::none());
    let below = gpui::point(thumb.x, track.bottom() + px(50.0));
    cx.simulate_mouse_move(below, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(below, MouseButton::Left, Modifiers::none());
    let most = f32::from(table.read_with(cx, |t, _| t.scroll()).max_offset().y);
    assert!(most > (ROWS as f32 - 20.0) * 18.0, "{most}");
    assert_eq!(offset(cx), -most);
    assert!(cx.debug_bounds("t:49999:0").is_some());
    // A press on the track goes back one view; the rows under it are not selected.
    events(&owner, cx);
    let above = gpui::point(track.center().x, track.origin.y + px(30.0));
    cx.simulate_click(above, Modifiers::none());
    let view = f32::from(table.read_with(cx, |t, _| t.scroll()).bounds().size.height);
    assert!((offset(cx) - (view - most)).abs() < 0.5, "{}", offset(cx));
    assert_eq!(events(&owner, cx), []);
}

#[gpui::test]
fn the_pointer_and_the_keys_select(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, ROWS);
    click(cx, "t:2:0", Modifiers::none());
    assert_eq!(selected(&owner, cx), [2]);
    assert_eq!(events(&owner, cx), [TableEvent::Selected]);
    click(cx, "t:5:1", Modifiers::shift());
    assert_eq!(selected(&owner, cx), [2, 3, 4, 5]);
    click(cx, "t:3:1", secondary());
    assert_eq!(selected(&owner, cx), [2, 4, 5]);
    cx.simulate_keystrokes("escape down");
    assert_eq!(selected(&owner, cx), [4]);
    cx.simulate_keystrokes("shift-down shift-down");
    assert_eq!(selected(&owner, cx), [4, 5, 6]);
    cx.simulate_keystrokes("end");
    assert_eq!(selected(&owner, cx), [ROWS - 1]);
    assert!(cx.debug_bounds("t:49999:0").is_some(), "the view follows");
    cx.simulate_keystrokes("pageup");
    let at = selected(&owner, cx)[0];
    assert!(at < ROWS - 5 && at > ROWS - 30, "{at}");
    cx.simulate_keystrokes("home");
    assert_eq!(selected(&owner, cx), [0]);
    cx.simulate_keystrokes("secondary-a");
    assert_eq!(selected(&owner, cx).len(), ROWS);
    events(&owner, cx);
    cx.simulate_keystrokes("delete");
    assert_eq!(events(&owner, cx), [TableEvent::Delete]);
    // Fewer rows: the selection keeps what is left.
    table(&owner, cx).update(cx, |table, cx| table.set_rows(3, cx));
    assert_eq!(selected(&owner, cx), [0, 1, 2]);
}

#[gpui::test]
fn tab_reaches_the_table_and_return_activates(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 10);
    cx.simulate_keystrokes("tab down down enter");
    assert_eq!(
        events(&owner, cx),
        [
            TableEvent::Selected,
            TableEvent::Selected,
            TableEvent::Activate {
                row: 1,
                column: None
            }
        ]
    );
}

#[gpui::test]
fn the_header_asks_for_a_sort_and_a_column_resizes(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 100);
    click(cx, "t:head:0", Modifiers::none());
    assert_eq!(events(&owner, cx), [TableEvent::SortBy(0)]);
    // A column that does not sort.
    click(cx, "t:head:1", Modifiers::none());
    assert_eq!(events(&owner, cx), []);

    let table = table(&owner, cx);
    let head = bounds(cx, "t:head:0");
    let grip = gpui::point(head.right() - px(3.0), head.center().y);
    let drag = |cx: &mut gpui::VisualTestContext, from: gpui::Point<gpui::Pixels>, by: f32| {
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
        let to = gpui::point(from.x + px(by), from.y);
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    };
    drag(cx, grip, 40.0);
    assert_eq!(table.read_with(cx, |t, _| t.column_width(0)), 140.0);
    assert_eq!(events(&owner, cx), [], "a resize is not a sort");
    assert_eq!(bounds(cx, "t:0:0").size.width, px(140.0));
    let head = bounds(cx, "t:head:0");
    let grip = gpui::point(head.right() - px(3.0), head.center().y);
    drag(cx, grip, -500.0);
    assert_eq!(
        table.read_with(cx, |t, _| t.column_width(0)),
        40.0,
        "the least"
    );
}

#[gpui::test]
fn columns_wider_than_the_view_scroll_sideways_with_their_header(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 100);
    let table = table(&owner, cx);
    let head = bounds(cx, "t:head:0");
    let grip = gpui::point(head.right() - px(3.0), head.center().y);
    cx.simulate_mouse_down(grip, MouseButton::Left, Modifiers::none());
    let to = gpui::point(grip.x + px(400.0), grip.y);
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    let (head, cell) = (bounds(cx, "t:head:1"), bounds(cx, "t:0:1"));
    assert_eq!(head.origin.x, cell.origin.x);
    let at = bounds(cx, "t:3:0").center();
    wheel(cx, at, -120.0, 0.0);
    let moved = bounds(cx, "t:head:1");
    assert_eq!(moved.origin.x, head.origin.x - px(120.0));
    assert_eq!(bounds(cx, "t:0:1").origin.x, moved.origin.x);
    // The rows did not move with a sideways wheel.
    assert_eq!(
        f32::from(table.read_with(cx, |t, _| t.scroll()).offset().y),
        0.0
    );
}

fn double_click(cx: &mut gpui::VisualTestContext, name: &'static str) {
    let at = bounds(cx, name).center();
    for click_count in [1, 2] {
        cx.simulate_event(MouseDownEvent {
            position: at,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(MouseUpEvent {
            position: at,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count,
        });
    }
}

fn edited(row: usize, text: &str) -> TableEvent {
    TableEvent::Edited {
        row,
        column: 1,
        text: text.to_string().into(),
    }
}

#[gpui::test]
fn a_double_click_edits_a_cell_in_place(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 100);
    double_click(cx, "t:2:1");
    assert_eq!(editing(&owner, cx), Some((2, 1, "value 2".into())));
    events(&owner, cx);
    // The text is selected, so typing replaces it; the table leaves the field its keys.
    cx.simulate_input("new");
    cx.simulate_keystrokes("left delete down backspace");
    assert_eq!(selected(&owner, cx), [2]);
    assert_eq!(editing(&owner, cx), Some((2, 1, "n".into())));
    cx.simulate_keystrokes("enter");
    assert_eq!(editing(&owner, cx), None);
    assert_eq!(events(&owner, cx), [edited(2, "n")]);
    // The focus is the table's again.
    cx.simulate_keystrokes("down");
    assert_eq!(selected(&owner, cx), [3]);

    double_click(cx, "t:3:1");
    events(&owner, cx);
    cx.simulate_input("no");
    cx.simulate_keystrokes("escape");
    assert_eq!(editing(&owner, cx), None);
    assert_eq!(events(&owner, cx), []);
}

#[gpui::test]
fn an_edit_ends_before_what_the_same_press_asks_for(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 100);
    double_click(cx, "t:2:1");
    cx.simulate_input("a");
    events(&owner, cx);
    click(cx, "t:4:0", Modifiers::none());
    assert_eq!(events(&owner, cx), [edited(2, "a"), TableEvent::Selected]);

    double_click(cx, "t:2:1");
    cx.simulate_input("b");
    events(&owner, cx);
    click(cx, "t:head:0", Modifiers::none());
    assert_eq!(events(&owner, cx), [edited(2, "b"), TableEvent::SortBy(0)]);
    assert_eq!(editing(&owner, cx), None);
}

#[gpui::test]
fn an_edited_row_that_scrolls_away_keeps_the_text(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, ROWS);
    double_click(cx, "t:2:1");
    cx.simulate_input("away");
    events(&owner, cx);
    let at = bounds(cx, "t:6:0").center();
    wheel(cx, at, 0.0, -900.0);
    assert_eq!(editing(&owner, cx), None);
    assert_eq!(events(&owner, cx), [edited(2, "away")]);
    cx.simulate_keystrokes("down");
    assert_eq!(selected(&owner, cx), [3], "the keys are the table's again");
}

#[gpui::test]
fn a_single_selection_table_takes_one_row(cx: &mut TestAppContext) {
    let (owner, cx) = open_single(cx, 10);
    click(cx, "t:1:0", Modifiers::none());
    click(cx, "t:4:0", Modifiers::shift());
    assert_eq!(selected(&owner, cx), [4]);
    cx.simulate_keystrokes("shift-down secondary-a");
    assert_eq!(selected(&owner, cx), [5]);
}

#[gpui::test]
fn a_right_click_asks_for_a_menu_and_a_line_is_drawn(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, 4);
    let at = bounds(cx, "t:2:0").center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    assert!(matches!(
        events(&owner, cx)[..],
        [TableEvent::Menu { row: 2, at: to }] if to == at
    ));
    assert_eq!(selected(&owner, cx), [] as [usize; 0]);

    let table = table(&owner, cx);
    let red = gpui::rgb(0xff0000);
    assert!(cx.debug_bounds("t:line").is_none());
    table.update(cx, |table, cx| table.set_line(Some((1, red)), cx));
    cx.run_until_parked();
    let line = bounds(cx, "t:line");
    assert!((line.top() - bounds(cx, "t:1").top()).abs() < px(1.0));
    // Under the last row when every row is passed.
    table.update(cx, |table, cx| table.set_line(Some((4, red)), cx));
    cx.run_until_parked();
    let line = bounds(cx, "t:line");
    assert!((line.bottom() - bounds(cx, "t:3").bottom()).abs() < px(1.0));
}

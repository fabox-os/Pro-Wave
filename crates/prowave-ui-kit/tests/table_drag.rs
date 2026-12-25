//! A cell of a draggable column, dragged up and down.

mod table_support;

use gpui::{point, px, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use prowave_ui_kit::{Column, TableEvent, DRAG_STEP};
use table_support::{bounds, click, events, selected, Owner};

/// A table of five rows whose second column is dragged.
fn open(cx: &mut TestAppContext) -> (gpui::Entity<Owner>, &mut VisualTestContext) {
    table_support::open_columns(
        cx,
        5,
        vec![
            Column::new("Name", 100.0),
            Column::new("Value", 90.0).draggable(),
        ],
    )
}

fn drags(owner: &gpui::Entity<Owner>, cx: &mut VisualTestContext) -> Vec<TableEvent> {
    events(owner, cx)
        .into_iter()
        .filter(|e| matches!(e, TableEvent::Drag { .. } | TableEvent::DragEnd))
        .collect()
}

fn drag(cx: &mut VisualTestContext, name: &str, up: &[f32]) {
    let at = bounds(cx, name).center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    for &by in up {
        let to = point(at.x, at.y - px(by));
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    }
    let last = up.last().copied().unwrap_or(0.0);
    let to = point(at.x, at.y - px(last));
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
}

#[gpui::test]
fn a_drag_reports_a_step_for_every_few_points(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let step = |steps| TableEvent::Drag {
        row: 1,
        column: 1,
        steps,
    };
    // Less than a step is nothing; what is left over counts with the next move. The pointer
    // goes past the rows and the drag goes on.
    drag(
        cx,
        "t:1:1",
        &[DRAG_STEP - 1.0, DRAG_STEP + 1.0, 100.0, -4.0],
    );
    assert_eq!(
        drags(&owner, cx),
        [step(1), step(24), step(-26), TableEvent::DragEnd]
    );
    // A column that is not draggable selects and reports nothing more.
    drag(cx, "t:2:0", &[40.0]);
    assert_eq!(drags(&owner, cx), []);
}

#[gpui::test]
fn a_press_on_one_of_several_selected_rows_keeps_them_for_the_drag(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    click(cx, "t:1:0", Modifiers::none());
    click(cx, "t:3:0", Modifiers::shift());
    assert_eq!(selected(&owner, cx), [1, 2, 3]);
    drag(cx, "t:2:1", &[8.0]);
    assert_eq!(selected(&owner, cx), [1, 2, 3]);
    // With no drag, letting go leaves the one pressed.
    click(cx, "t:2:1", Modifiers::none());
    assert_eq!(selected(&owner, cx), [2]);
}

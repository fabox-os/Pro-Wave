//! A window with a table of two columns over made-up rows.

// Each test binary uses its own part of these.
#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    div, point, px, AppContext, Bounds, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, Modifiers, ParentElement, Pixels, Point, Render, ScrollDelta, ScrollEvent, Styled,
    TestAppContext, VisualTestContext, Window,
};
use prowave_ui_kit::{Column, Table, TableEvent};

pub struct Owner {
    pub table: Entity<Table>,
    focus: FocusHandle,
    pub events: Vec<TableEvent>,
    /// The rows whose first cell was built since the last time they were asked for.
    built: Rc<RefCell<Vec<usize>>>,
}

impl Render for Owner {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            .text_size(px(11.0))
            // Tab between the controls, as a program's window does.
            .on_key_down(|event, window, cx| {
                if event.keystroke.key == "tab" {
                    window.focus_next(cx);
                }
            })
            .child(
                div()
                    .absolute()
                    .left(px(50.0))
                    .top(px(50.0))
                    .w(px(400.0))
                    .h(px(220.0))
                    .child(self.table.clone()),
            )
    }
}

fn columns() -> Vec<Column> {
    vec![
        Column::new("Name", 100.0).min_width(40.0).sortable(),
        Column::new("Value", 90.0).stretch().end(),
    ]
}

/// A table with these columns.
pub fn open_columns(
    cx: &mut TestAppContext,
    rows: usize,
    columns: Vec<Column>,
) -> (Entity<Owner>, &mut VisualTestContext) {
    open_with(cx, rows, false, columns)
}

fn open_with(
    cx: &mut TestAppContext,
    rows: usize,
    single: bool,
    columns: Vec<Column>,
) -> (Entity<Owner>, &mut VisualTestContext) {
    cx.update(prowave_ui_kit::init);
    let (owner, cx) = cx.add_window_view(|window, cx| {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let built = Rc::new(RefCell::new(Vec::new()));
        let seen = built.clone();
        let table = cx.new(|cx| {
            let table = Table::new(
                "t",
                columns,
                move |row, column, _, _| {
                    if column == 0 {
                        seen.borrow_mut().push(row);
                        format!("row {row}").into_any_element()
                    } else {
                        format!("value {row}").into_any_element()
                    }
                },
                cx,
            );
            if single {
                table.single()
            } else {
                table
            }
        });
        table.update(cx, |table, cx| table.set_rows(rows, cx));
        cx.subscribe_in(
            &table,
            window,
            |owner: &mut Owner, table, event, window, cx| {
                owner.events.push(event.clone());
                if let TableEvent::Activate {
                    row,
                    column: Some(column),
                } = *event
                {
                    let text = format!("value {row}");
                    table.update(cx, |table, cx| table.edit(row, column, &text, window, cx));
                }
            },
        )
        .detach();
        Owner {
            table,
            focus,
            events: Vec::new(),
            built,
        }
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (owner, cx)
}

pub fn open(cx: &mut TestAppContext, rows: usize) -> (Entity<Owner>, &mut VisualTestContext) {
    open_with(cx, rows, false, columns())
}

pub fn open_single(
    cx: &mut TestAppContext,
    rows: usize,
) -> (Entity<Owner>, &mut VisualTestContext) {
    open_with(cx, rows, true, columns())
}

pub fn table(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Entity<Table> {
    owner.read_with(cx, |owner, _| owner.table.clone())
}

/// The rows the table builds when it draws itself again.
pub fn built_rows(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Vec<usize> {
    owner.update(cx, |owner, _| owner.built.borrow_mut().clear());
    let table = table(owner, cx);
    table.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    let mut rows = owner.update(cx, |owner, _| owner.built.borrow().clone());
    rows.sort_unstable();
    rows.dedup();
    // The list measures its first row whether it is in view or not.
    if rows.len() > 1 && rows[0] == 0 && rows[1] > 1 {
        rows.remove(0);
    }
    rows
}

pub fn selected(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Vec<usize> {
    table(owner, cx).read_with(cx, |table, _| table.selection().rows().collect())
}

pub fn editing(
    owner: &Entity<Owner>,
    cx: &mut VisualTestContext,
) -> Option<(usize, usize, String)> {
    let table = table(owner, cx);
    table.read_with(cx, |table, cx| {
        table
            .editing()
            .map(|(row, column, field)| (row, column, field.read(cx).text().to_string()))
    })
}

pub fn events(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Vec<TableEvent> {
    owner.update(cx, |owner, _| std::mem::take(&mut owner.events))
}

pub fn bounds(cx: &mut VisualTestContext, name: &str) -> Bounds<Pixels> {
    // GPUI asks for a name that lives as long as the program.
    let name: &'static str = Box::leak(name.to_string().into_boxed_str());
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("nothing drawn called {name}"))
}

pub fn click(cx: &mut VisualTestContext, name: &str, modifiers: Modifiers) {
    let at = bounds(cx, name).center();
    cx.simulate_click(at, modifiers);
}

pub fn wheel(cx: &mut VisualTestContext, at: Point<Pixels>, dx: f32, dy: f32) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(dx), px(dy))),
        ..Default::default()
    });
}

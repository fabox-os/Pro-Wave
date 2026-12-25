//! A table: a header with columns, rows of which only those in view are built, selection,
//! sorting by the header, and editing a cell in place.
//!
//! It is an entity that holds what is the view's own: the selection, the column widths, the
//! scroll and the edit under way. The data is the owner's: the table asks for each cell it
//! shows, and tells what the user did with [`TableEvent`]. Rows are known by their place, so an
//! owner that sorts or deletes sets the selection again.

mod drag;
mod render;
pub(crate) mod selection;

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    KeyDownEvent, Pixels, Point, Rgba, ScrollHandle, ScrollStrategy, SharedString, Subscription,
    UniformListScrollHandle, Window,
};

use crate::list::list_scroll;
use crate::{TextField, TextFieldEvent};
pub use drag::DRAG_STEP;
pub use selection::Selection;

/// The widest a column is dragged.
const MAX_COLUMN: f32 = 2000.0;

/// A column.
#[derive(Clone, Debug)]
pub struct Column {
    pub title: SharedString,
    /// Its width in points; the least it has if it stretches.
    pub width: f32,
    min_width: f32,
    /// Text and figures against its right edge.
    end: bool,
    sortable: bool,
    /// Takes the room the others leave.
    stretch: bool,
    /// Its figures change by dragging them up and down.
    draggable: bool,
}

impl Column {
    pub fn new(title: impl Into<SharedString>, width: f32) -> Self {
        Self {
            title: title.into(),
            width,
            min_width: 24.0,
            end: false,
            sortable: false,
            stretch: false,
            draggable: false,
        }
    }

    pub fn min_width(mut self, points: f32) -> Self {
        self.min_width = points;
        self
    }

    pub fn end(mut self) -> Self {
        self.end = true;
        self
    }

    /// A press on its header asks to sort by it.
    pub fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }

    pub fn stretch(mut self) -> Self {
        self.stretch = true;
        self
    }

    /// Its cells are dragged up and down to change them: see [`TableEvent::Drag`].
    pub fn draggable(mut self) -> Self {
        self.draggable = true;
        self
    }
}

/// What a table tells its owner.
#[derive(Clone, Debug, PartialEq)]
pub enum TableEvent {
    /// The selection changed.
    Selected,
    /// The header of this column was pressed. The owner sorts its rows and says so with
    /// [`Table::set_sort`].
    SortBy(usize),
    /// A double click on a cell, or Return on a row (no column).
    Activate { row: usize, column: Option<usize> },
    /// An edit in a cell stands. It comes before anything the same press asks for.
    Edited {
        row: usize,
        column: usize,
        text: SharedString,
    },
    /// Delete or Backspace with rows selected.
    Delete,
    /// A cell of a [`Column::draggable`] column is dragged `steps` up (down when negative):
    /// one step for every [`DRAG_STEP`] points, counted from the press.
    Drag {
        row: usize,
        column: usize,
        steps: i32,
    },
    /// The drag that reported [`TableEvent::Drag`] is over.
    DragEnd,
    /// A right click on a row, at this place in the window.
    Menu { row: usize, at: Point<Pixels> },
}

/// Builds the cell at `(row, column)`.
type Cell = Rc<dyn Fn(usize, usize, &mut Window, &mut App) -> AnyElement>;

struct Editing {
    row: usize,
    column: usize,
    field: Entity<TextField>,
    _events: Subscription,
}

pub struct Table {
    name: &'static str,
    columns: Vec<Column>,
    count: usize,
    cell: Cell,
    selection: Selection,
    single: bool,
    /// The column sorted by, and whether from the least.
    sort: Option<(usize, bool)>,
    focus: FocusHandle,
    list: UniformListScrollHandle,
    across: ScrollHandle,
    editing: Option<Editing>,
    /// The press on a draggable cell, while the button is down.
    held: Option<drag::Held>,
    /// A line over this row (under the last one when it is the row count), in this colour.
    line: Option<(usize, Rgba)>,
}

impl EventEmitter<TableEvent> for Table {}

impl Focusable for Table {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Table {
    /// A table with no rows yet. `name` is its identity; its rows are `name:row`, its cells
    /// `name:row:column` and its headers `name:head:column`.
    pub fn new(
        name: &'static str,
        columns: Vec<Column>,
        cell: impl Fn(usize, usize, &mut Window, &mut App) -> AnyElement + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            name,
            columns,
            count: 0,
            cell: Rc::new(cell),
            selection: Selection::default(),
            single: false,
            sort: None,
            focus: cx.focus_handle().tab_stop(true),
            list: UniformListScrollHandle::new(),
            across: ScrollHandle::new(),
            editing: None,
            held: None,
            line: None,
        }
    }

    /// Only one row can be selected.
    pub fn single(mut self) -> Self {
        self.single = true;
        self
    }

    /// How many rows there are now. An edit of a row that is gone is dropped.
    pub fn set_rows(&mut self, count: usize, cx: &mut Context<Self>) {
        self.count = count;
        self.selection.truncate(count);
        if self.editing.as_ref().is_some_and(|e| e.row >= count) {
            self.editing = None;
        }
        cx.notify();
    }

    pub fn rows(&self) -> usize {
        self.count
    }

    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// Selects these rows, with no event.
    pub fn select(&mut self, rows: impl IntoIterator<Item = usize>, cx: &mut Context<Self>) {
        let count = self.count;
        self.selection
            .set(rows.into_iter().filter(|&row| row < count));
        cx.notify();
    }

    /// Shows the header of `column` as sorted, from the least if `rising`.
    pub fn set_sort(&mut self, sort: Option<(usize, bool)>, cx: &mut Context<Self>) {
        self.sort = sort;
        cx.notify();
    }

    pub fn sort(&self) -> Option<(usize, bool)> {
        self.sort
    }

    pub fn column_width(&self, column: usize) -> f32 {
        self.columns.get(column).map_or(0.0, |c| c.width)
    }

    /// Draws a line over `row`, or under the last row when `row` is the row count.
    pub fn set_line(&mut self, line: Option<(usize, Rgba)>, cx: &mut Context<Self>) {
        if self.line != line {
            self.line = line;
            cx.notify();
        }
    }

    pub fn line(&self) -> Option<(usize, Rgba)> {
        self.line
    }

    /// Brings a row into view.
    pub fn reveal(&mut self, row: usize, cx: &mut Context<Self>) {
        self.list.scroll_to_item(row, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// The scroll of the rows.
    pub fn scroll(&self) -> ScrollHandle {
        list_scroll(&self.list)
    }

    /// The cell being edited and its field.
    pub fn editing(&self) -> Option<(usize, usize, &Entity<TextField>)> {
        self.editing.as_ref().map(|e| (e.row, e.column, &e.field))
    }

    /// Puts a field over the cell, with `text` selected. It ends with [`TableEvent::Edited`],
    /// or with nothing on Escape.
    pub fn edit(
        &mut self,
        row: usize,
        column: usize,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if row >= self.count || column >= self.columns.len() {
            return;
        }
        self.commit_edit(cx);
        let home = self.focus.clone();
        let name = SharedString::from(format!("{}-edit", self.name));
        let field = cx.new(|cx| TextField::new(name, window, cx).bare().home(home));
        window.focus(&self.focus, cx);
        field.update(cx, |field, cx| {
            field.set_text(text, cx);
            field.select_all(cx);
            field.focus(window, cx);
        });
        let events = cx.subscribe(&field, |table, _, event, cx| match event {
            TextFieldEvent::Commit { .. } => table.commit_edit(cx),
            TextFieldEvent::Cancel => {
                table.editing = None;
                cx.notify();
            }
            TextFieldEvent::Changed(_) => {}
        });
        self.editing = Some(Editing {
            row,
            column,
            field,
            _events: events,
        });
        self.list.scroll_to_item(row, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Ends the edit under way, if any, keeping its text.
    fn commit_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.editing.take() else {
            return;
        };
        let text = SharedString::from(edit.field.read(cx).text().to_string());
        cx.emit(TableEvent::Edited {
            row: edit.row,
            column: edit.column,
            text,
        });
        cx.notify();
    }

    fn selection_changed(&mut self, before: &Selection, cx: &mut Context<Self>) {
        if *before != self.selection {
            cx.emit(TableEvent::Selected);
        }
        cx.notify();
    }

    /// A press on a cell.
    fn press(
        &mut self,
        (row, column): (usize, usize),
        clicks: usize,
        (toggle, extend): (bool, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_edit(cx);
        window.focus(&self.focus, cx);
        let before = self.selection.clone();
        // A press on one of several selected rows that may start a drag keeps them all until
        // the button is let go without one.
        let draggable = self.columns.get(column).is_some_and(|c| c.draggable);
        let keep = draggable
            && !toggle
            && !extend
            && self.selection.contains(row)
            && self.selection.len() > 1;
        if !keep {
            self.selection
                .click(row, toggle && !self.single, extend && !self.single);
        }
        self.selection_changed(&before, cx);
        if draggable && clicks == 1 {
            self.held = Some(drag::Held::new(row, column, keep));
        }
        if clicks == 2 {
            cx.emit(TableEvent::Activate {
                row,
                column: Some(column),
            });
        }
    }

    fn press_head(&mut self, column: usize, cx: &mut Context<Self>) {
        if self.columns.get(column).is_some_and(|c| c.sortable) {
            self.commit_edit(cx);
            cx.emit(TableEvent::SortBy(column));
        }
    }

    /// The rows a Page Up or Down goes by.
    fn page(&self) -> isize {
        let state = self.list.0.borrow();
        let row = state.last_item_size.map(|s| s.contents.height);
        let view = state.base_handle.bounds().size.height;
        drop(state);
        match row {
            Some(contents) if self.count > 0 && contents > gpui::Pixels::ZERO => {
                let height = contents / self.count as f32;
                ((view / height) as isize - 1).max(1)
            }
            _ => 1,
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The keys of a field in a cell are the field's.
        if !self.focus.is_focused(window) {
            return;
        }
        let key = &event.keystroke;
        let mods = key.modifiers;
        let before = self.selection.clone();
        let extend = mods.shift && !self.single;
        let all = isize::try_from(self.count).unwrap_or(isize::MAX);
        let by = match key.key.as_str() {
            "up" => Some(-1),
            "down" => Some(1),
            "pageup" => Some(-self.page()),
            "pagedown" => Some(self.page()),
            "home" => Some(-all),
            "end" => Some(all),
            _ => None,
        };
        let plain = !mods.control && !mods.alt && !mods.platform;
        match (by, key.key.as_str()) {
            (Some(by), _) if plain => {
                self.selection.step(by, extend, self.count);
                if let Some(row) = self.selection.cursor() {
                    self.list.scroll_to_item(row, ScrollStrategy::Nearest);
                }
            }
            (None, "a") if mods.secondary(cx) && !mods.shift && !self.single => {
                self.selection.all(self.count);
            }
            (None, "enter") if plain => {
                if let Some(row) = self.selection.cursor() {
                    cx.emit(TableEvent::Activate { row, column: None });
                }
            }
            (None, "backspace" | "delete") if plain && !self.selection.is_empty() => {
                cx.emit(TableEvent::Delete);
            }
            _ => return,
        }
        cx.stop_propagation();
        self.selection_changed(&before, cx);
    }
}

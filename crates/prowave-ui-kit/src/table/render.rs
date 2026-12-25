//! Draws a table.

use std::ops::Range;

use gpui::{
    div, prelude::FluentBuilder, AnyElement, App, Context, CursorStyle, Entity, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Window,
};

use super::{drag, Table, TableEvent, MAX_COLUMN};
use crate::list::list_scroll;
use crate::words::word;
use crate::{
    dp, icon, scrollbar, DpStyled, Edit, Grow, Icon, Metrics, ScrollAxis, Splitter, Theme,
};

impl Table {
    /// The room of `column` in a row.
    fn cell_box(&self, column: usize) -> gpui::Div {
        let c = &self.columns[column];
        let mut cell = div()
            .flex()
            .items_center()
            .h_full()
            .overflow_hidden()
            .whitespace_nowrap();
        cell = if c.stretch {
            cell.flex_1().min_w(dp(c.width))
        } else {
            cell.flex_shrink_0().w(dp(c.width))
        };
        if c.end {
            cell = cell.justify_end();
        }
        cell
    }

    fn header(&self, table: &Entity<Self>, theme: Theme, m: Metrics) -> impl IntoElement {
        let name = self.name;
        let cells = self.columns.iter().enumerate().map(|(column, c)| {
            let sorted = self.sort.filter(|&(by, _)| by == column);
            let chevron = sorted.map(|(_, rising)| {
                let way = if rising {
                    Icon::ChevronUp
                } else {
                    Icon::ChevronDown
                };
                icon(way, 8.0, theme.label).ml(dp(3.0))
            });
            let grip = (!c.stretch).then(|| {
                let resized = table.clone();
                let splitter = Splitter::new(
                    (name, column),
                    c.width,
                    c.min_width,
                    MAX_COLUMN,
                    Grow::Right,
                )
                .label(word(&c.title))
                .on_edit(move |edit, _, cx: &mut App| {
                    if let Edit::Change(width) = *edit {
                        resized.update(cx, |table, cx| {
                            table.columns[column].width = width;
                            cx.notify();
                        });
                    }
                });
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right_0()
                    .child(splitter)
            });
            let pressed = table.clone();
            let title = word(&c.title);
            self.cell_box(column)
                .id((name, column + 1))
                .debug_selector(move || format!("{name}:head:{column}"))
                .relative()
                .px(dp(5.0))
                .role(Role::ColumnHeader)
                .aria_label(title.clone())
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    pressed.update(cx, |table, cx| table.press_head(column, cx));
                })
                .child(title)
                .children(chevron)
                .children(grip)
        });
        div()
            .flex()
            .flex_shrink_0()
            .h(dp(m.table_head_h))
            .bg(theme.toolbar)
            .border_b_dp(1.0)
            .border_color(theme.split)
            .text_size(dp(10.5))
            .text_color(theme.label)
            .children(cells)
    }

    fn row_elements(
        &self,
        table: &Entity<Self>,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let (theme, m) = (*cx.global::<Theme>(), *cx.global::<Metrics>());
        let name = self.name;
        range
            .map(|row| {
                let selected = self.selection.contains(row);
                let back = match (selected, row % 2) {
                    (true, _) => theme.row_selected,
                    (false, 0) => theme.row,
                    _ => theme.row_alt,
                };
                let cells = (0..self.columns.len()).map(|column| {
                    let edit = self
                        .editing
                        .as_ref()
                        .filter(|e| (e.row, e.column) == (row, column));
                    let cell = self.cell_box(column).id(("cell", column));
                    let cell = cell
                        .debug_selector(move || format!("{name}:{row}:{column}"))
                        .role(Role::Cell);
                    if let Some(edit) = edit {
                        return cell.child(edit.field.clone()).into_any_element();
                    }
                    let pressed = table.clone();
                    let (asked, held) = (table.clone(), self.held.is_some());
                    cell.px(dp(5.0))
                        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            let at = event.position;
                            asked.update(cx, |_, cx| cx.emit(TableEvent::Menu { row, at }));
                        })
                        .when(held, |cell| cell.cursor(CursorStyle::ResizeUpDown))
                        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            let held = (event.modifiers.secondary(cx), event.modifiers.shift);
                            let at = event.position.y;
                            pressed.update(cx, |table, cx| {
                                table.press((row, column), event.click_count, held, window, cx);
                                table.held_at(at);
                            });
                        })
                        .child((self.cell)(row, column, window, cx))
                        .into_any_element()
                });
                let under = row + 1 == self.count;
                let line = self.line.and_then(|(at, color)| {
                    let edge = div().absolute().left_0().right_0().h(dp(1.5)).bg(color);
                    if at == row {
                        Some(edge.top_0())
                    } else {
                        (under && at == self.count).then(|| edge.bottom_0())
                    }
                });
                div()
                    .id((name, row))
                    .debug_selector(move || format!("{name}:{row}"))
                    .relative()
                    .flex()
                    .w_full()
                    .h(dp(m.row_h))
                    .bg(back)
                    .role(Role::Row)
                    .aria_selected(selected)
                    .children(cells)
                    .children(line.map(|line| line.debug_selector(move || format!("{name}:line"))))
                    .into_any_element()
            })
            .collect()
    }
}

impl Render for Table {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, m) = (*cx.global::<Theme>(), *cx.global::<Metrics>());
        let name = self.name;
        let table = cx.entity();
        let width: f32 = self.columns.iter().map(|c| c.width).sum();
        let rows = table.clone();
        let mut list = gpui::uniform_list(name, self.count, move |range, window, cx| {
            // The closure runs during layout, when the table is free to be read.
            let table = rows.clone();
            table.update(cx, |this, cx| this.row_elements(&rows, range, window, cx))
        })
        .track_scroll(&self.list)
        .size_full();
        // A sideways wheel is for the columns.
        list.style().restrict_scroll_to_axis = Some(true);
        let content = div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .min_w(dp(width))
            .child(self.header(&table, theme, m))
            .child(div().flex_1().min_h_0().child(list));
        let across = div()
            .id("across")
            .flex()
            .size_full()
            .overflow_x_scroll()
            .overflow_y_hidden()
            .restrict_scroll_to_axis()
            .track_scroll(&self.across)
            .child(content);
        // The rows' scrollbar stays at the right edge however far the columns are scrolled.
        let corner = if self.across.max_offset().x > gpui::Pixels::ZERO {
            m.scrollbar_w
        } else {
            0.0
        };
        let down = div()
            .absolute()
            .top(dp(m.table_head_h))
            .bottom_0()
            .left_0()
            .right_0()
            .child(
                scrollbar(
                    SharedString::from(format!("{name}-v")),
                    &list_scroll(&self.list),
                    ScrollAxis::Vertical,
                )
                .short_by(corner),
            );
        div()
            .id(name)
            .debug_selector(move || name.to_string())
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(theme.row)
            .role(Role::Table)
            .aria_row_count(self.count)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .children(self.held.is_some().then(|| drag::listeners(&table)))
            .child(across)
            .child(down)
            .child(scrollbar(
                SharedString::from(format!("{name}-h")),
                &self.across,
                ScrollAxis::Horizontal,
            ))
    }
}

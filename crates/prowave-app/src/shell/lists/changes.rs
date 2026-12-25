//! The Tempo and Signature tabs: one row per change. The + adds one at the playhead, a
//! double-click types a value, dragging a value changes it, and Delete removes the selected
//! change. The editing is the studio's (`tempo_list`).

use gpui::{
    div, AnyElement, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window,
};
use prowave_studio::tempo_list::{self, Cell, Kind};
use prowave_ui_kit::{dp, Button, ButtonLook, DpStyled, Table, TableEvent};

use super::super::choices::say;
use super::super::{Look, Shell};
use super::{figures, Lists};

/// The Curve column of the Tempo list.
const CURVE: usize = 2;

/// What a column of these lists is a cell of.
fn cell_of(column: usize) -> Option<Cell> {
    match column {
        0 => Some(Cell::Position),
        1 => Some(Cell::Value),
        _ => None,
    }
}

/// What a cell shows; the Curve cell is a button that switches Step and Ramp.
pub(super) fn cell(
    shell: &Shell,
    weak: &WeakEntity<Shell>,
    kind: Kind,
    row: usize,
    column: usize,
) -> AnyElement {
    let p = &shell.session.project;
    if column == CURVE {
        return curve(shell, weak.clone(), row);
    }
    let text = cell_of(column)
        .and_then(|cell| tempo_list::text(p, kind, row, cell))
        .unwrap_or_default();
    if column == 0 {
        figures(&text).into_any_element()
    } else {
        SharedString::from(text).into_any_element()
    }
}

/// The last point has nothing to curve towards.
fn curve(shell: &Shell, weak: WeakEntity<Shell>, row: usize) -> AnyElement {
    let p = &shell.session.project;
    let points = p.tempo_points();
    let Some(point) = points.get(row).filter(|_| row + 1 < points.len()) else {
        return div().into_any_element();
    };
    let ramp = point.ramp;
    let text = say(if ramp { "Ramp" } else { "Step" });
    Button::new(("list-curve", row))
        .look(ButtonLook::Plain)
        .text(text)
        .height(16.0)
        .width(52.0)
        .on_click(move |window, cx| {
            // The shell may be gone by then.
            let _ = weak.update(cx, |shell, cx| {
                let p = &mut shell.session.project;
                p.set_tempo_ramp(row, !ramp);
                p.song_rev += 1;
                shell.acted(window, cx);
            });
        })
        .into_any_element()
}

impl Shell {
    fn list_of(&mut self, kind: Kind) -> &mut tempo_list::ChangeList {
        let lists = &mut self.session.ui.lists;
        match kind {
            Kind::Tempo => &mut lists.tempo,
            Kind::Signature => &mut lists.signature,
        }
    }

    pub(super) fn change_list_event(
        &mut self,
        kind: Kind,
        table: &Entity<Table>,
        event: &TableEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TableEvent::Selected => {
                let row = table.read(cx).selection().rows().next();
                self.list_of(kind).selected = row;
                cx.notify();
            }
            &TableEvent::Activate {
                row,
                column: Some(column),
            } => {
                let text = cell_of(column)
                    .and_then(|cell| tempo_list::text(&self.session.project, kind, row, cell));
                if let Some(text) = text {
                    table.update(cx, |table, cx| table.edit(row, column, &text, window, cx));
                }
            }
            TableEvent::Edited { row, column, text } => {
                let Some(cell) = cell_of(*column) else {
                    return;
                };
                let p = &mut self.session.project;
                if let Some(at) = tempo_list::commit(p, kind, *row, cell, text) {
                    self.list_of(kind).selected = Some(at);
                }
                self.acted(window, cx);
            }
            &TableEvent::Drag { row, column, steps } => {
                if cell_of(column) != Some(Cell::Value) {
                    return;
                }
                self.driver.dragging = true;
                tempo_list::nudge(&mut self.session.project, kind, row, steps);
                self.tick(window, cx);
            }
            TableEvent::DragEnd => {
                self.driver.dragging = false;
                self.acted(window, cx);
            }
            TableEvent::Delete => self.delete_change(kind, window, cx),
            _ => {}
        }
    }

    /// Delete: the selected change, unless it is the song's first.
    pub(super) fn delete_change(
        &mut self,
        kind: Kind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.list_of(kind).selected else {
            return;
        };
        if tempo_list::delete(&mut self.session.project, kind, row) {
            self.list_of(kind).selected = None;
            self.acted(window, cx);
        }
    }

    fn add_change(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let at = tempo_list::add(&mut self.session.project, kind);
        self.list_of(kind).selected = at;
        self.acted(window, cx);
    }
}

/// The Tempo or the Signature tab.
pub(super) fn tab(look: &Look, lists: &Lists, kind: Kind) -> Div {
    let t = look.theme;
    let add = Button::new("list-change-add")
        .text("+")
        .label(say("Add a change at the playhead"))
        .width(22.0)
        .height(18.0)
        .on_click(look.on_shell(move |shell, window, cx| shell.add_change(kind, window, cx)));
    let add = div()
        .id("list-change-add-tip")
        .tooltip(prowave_ui_kit::tooltip(say("Add a change at the playhead")))
        .child(add);
    let header = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .px(dp(6.0))
        .h(dp(28.0))
        .bg(t.toolbar)
        .border_b_dp(1.0)
        .border_color(t.split)
        .child(add);
    let table = match kind {
        Kind::Tempo => lists.tempo.clone(),
        Kind::Signature => lists.signature.clone(),
    };
    let area = div().flex_1().min_h_0().child(table);
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(header)
        .child(area)
}

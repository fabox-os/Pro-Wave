//! The List Editors: the events of the selected region, or of its track, and the markers, in
//! tables that read and write the project.

use gpui::{
    div, AnyElement, AppContext, Context, Div, Entity, InteractiveElement, IntoElement,
    ParentElement, SharedString, Styled, Subscription, WeakEntity, Window,
};
use prowave_document::event_edit::{At, Column as Field};
use prowave_studio::event_list::{shown_events, Event, ListTab};
use prowave_studio::event_menus::{self, Command};
use prowave_studio::event_type::{self, Typing};
use prowave_studio::list_text::{event_cells, marker_cells, typed_text};
use prowave_ui_kit::{dp, Button, ButtonLook, Column, Table, TableEvent};

use super::choices::say;
use super::{panes, Look, Shell};

/// The tables of the Event and Marker tabs.
pub(super) struct Lists {
    pub events: Entity<Table>,
    pub markers: Entity<Table>,
    /// The events the table shows, as of the last tick.
    rows: Vec<Event>,
    _events: [Subscription; 2],
}

/// What each column of the Event table edits.
fn field(column: usize) -> Option<Field> {
    match column {
        0 => Some(Field::Position),
        2 => Some(Field::Channel),
        3 => Some(Field::Num),
        4 => Some(Field::Val),
        5 => Some(Field::Length),
        _ => None,
    }
}

/// What a cell of the Event list shows.
fn event_cell(shell: &Shell, row: usize, column: usize) -> String {
    let Some(event) = shell.lists.as_ref().and_then(|l| l.rows.get(row)) else {
        return String::new();
    };
    let list = &shell.session.ui.lists;
    let mut cells = event_cells(
        &shell.session.project,
        event,
        list.time_positions,
        list.end_positions,
    );
    cells
        .get_mut(column)
        .map(std::mem::take)
        .unwrap_or_default()
}

fn marker_cell(shell: &Shell, row: usize, column: usize) -> String {
    let mut cells = marker_cells(&shell.session.project, row);
    cells
        .get_mut(column)
        .map(std::mem::take)
        .unwrap_or_default()
}

/// A cell of a list, read from the shell when the table draws it.
fn cell(
    shell: WeakEntity<Shell>,
    text: fn(&Shell, usize, usize) -> String,
) -> impl Fn(usize, usize, &mut Window, &mut gpui::App) -> AnyElement {
    move |row, column, _, cx| {
        let text = shell
            .upgrade()
            .map(|shell| text(shell.read(cx), row, column))
            .unwrap_or_default();
        SharedString::from(text).into_any_element()
    }
}

impl Shell {
    pub(crate) fn make_lists(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.lists.is_some() {
            return;
        }
        let shell = cx.weak_entity();
        let events = cx.new(|cx| {
            let columns = vec![
                Column::new("Position", 92.0),
                Column::new("Status", 50.0),
                Column::new("Ch", 26.0).end(),
                Column::new("Num", 38.0).end(),
                Column::new("Val", 34.0).end(),
                Column::new("Length/Info", 80.0).stretch().end(),
            ];
            Table::new("events", columns, cell(shell.clone(), event_cell), cx)
        });
        let markers = cx.new(|cx| {
            let columns = vec![
                Column::new("Position", 100.0),
                Column::new("Name", 130.0).stretch(),
                Column::new("Length", 80.0).end(),
            ];
            Table::new("markers", columns, cell(shell, marker_cell), cx)
        });
        let subscriptions = [
            cx.subscribe_in(&events, window, Self::event_list),
            cx.subscribe_in(&markers, window, Self::marker_list),
        ];
        self.lists = Some(Lists {
            events,
            markers,
            rows: Vec::new(),
            _events: subscriptions,
        });
        self.follow_lists(cx);
    }

    /// Reads the rows again, keeping the selected events selected.
    pub(super) fn follow_lists(&mut self, cx: &mut Context<Self>) {
        let Some(lists) = &mut self.lists else {
            return;
        };
        if !self.session.ui.show_lists {
            return;
        }
        let (p, s) = (&self.session.project, &self.session.ui);
        lists.rows = shown_events(p, s);
        let count = lists.rows.len();
        let selected: Vec<usize> = (0..count)
            .filter(|&i| s.lists.selected.contains(&lists.rows[i].at))
            .collect();
        lists.events.update(cx, |table, cx| {
            table.set_rows(count, cx);
            table.select(selected, cx);
        });
        let count = p.markers.len();
        lists
            .markers
            .update(cx, |table, cx| table.set_rows(count, cx));
    }

    /// The table of the Event tab, once shown.
    pub fn event_table(&self) -> Option<&Entity<Table>> {
        self.lists.as_ref().map(|lists| &lists.events)
    }

    pub fn marker_table(&self) -> Option<&Entity<Table>> {
        self.lists.as_ref().map(|lists| &lists.markers)
    }

    /// The events of the rows of the Event table.
    fn events_of(&self, rows: impl Iterator<Item = usize>) -> Vec<At> {
        let shown = self.lists.as_ref().map_or(&[][..], |l| &l.rows);
        rows.filter_map(|row| shown.get(row).map(|e| e.at))
            .collect()
    }

    fn event_list(
        &mut self,
        table: &Entity<Table>,
        event: &TableEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TableEvent::Selected => {
                let rows = table.read(cx).selection().rows().collect::<Vec<_>>();
                self.session.ui.lists.selected = self.events_of(rows.into_iter());
                cx.notify();
            }
            &TableEvent::Activate {
                row,
                column: Some(column),
            } => {
                let text = self
                    .lists
                    .as_ref()
                    .and_then(|l| l.rows.get(row))
                    .zip(field(column))
                    .and_then(|(e, field)| {
                        let ends = self.session.ui.lists.end_positions;
                        typed_text(&self.session.project, e, field, ends)
                    });
                if let Some(text) = text {
                    table.update(cx, |table, cx| table.edit(row, column, &text, window, cx));
                }
            }
            TableEvent::Edited { row, column, text } => {
                let at = self.events_of(std::iter::once(*row)).first().copied();
                if let (Some(at), Some(field)) = (at, field(*column)) {
                    let typing = Typing::new(at, field, text.to_string());
                    let (p, list) = (&mut self.session.project, &self.session.ui.lists);
                    if event_type::commit(p, &typing, &list.selected, list.end_positions) {
                        p.song_rev += 1;
                    }
                    self.acted(window, cx);
                }
            }
            TableEvent::Delete => {
                let count = self.lists.as_ref().map_or(0, |l| l.rows.len());
                let rows: Vec<At> = self
                    .lists
                    .iter()
                    .flat_map(|l| l.rows.iter())
                    .filter(|e| !e.dim)
                    .map(|e| e.at)
                    .take(count)
                    .collect();
                let (p, s) = (&mut self.session.project, &mut self.session.ui);
                event_menus::run(p, s, Command::Delete, &rows);
                self.acted(window, cx);
            }
            _ => {}
        }
    }

    fn marker_list(
        &mut self,
        table: &Entity<Table>,
        event: &TableEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TableEvent::Selected => {
                let row = table.read(cx).selection().rows().next();
                let beat = row.and_then(|row| self.session.project.markers.get(row));
                if let Some(beat) = beat.map(|m| m.beat) {
                    self.session.project.position_beats = beat;
                    self.acted(window, cx);
                }
            }
            &TableEvent::Activate { row, column } if column.is_none_or(|c| c == 1) => {
                let text = marker_cell(self, row, 1);
                table.update(cx, |table, cx| table.edit(row, 1, &text, window, cx));
            }
            TableEvent::Edited { row, text, .. } => {
                // As the egui list: trimmed, and never emptied.
                let name = text.trim();
                if let Some(marker) = self.session.project.markers.get_mut(*row) {
                    if !name.is_empty() {
                        marker.name = name.to_string();
                    }
                }
                self.acted(window, cx);
                table.update(cx, |_, cx| cx.notify());
            }
            TableEvent::Delete => {
                let gone: Vec<usize> = table.read(cx).selection().rows().collect();
                let markers = &mut self.session.project.markers;
                for &row in gone.iter().rev() {
                    if row < markers.len() {
                        markers.remove(row);
                    }
                }
                table.update(cx, |table, cx| table.select([], cx));
                self.acted(window, cx);
            }
            _ => {}
        }
    }
}

/// The List Editors pane: its tabs and the list of the one shown.
pub(super) fn lists(look: &Look, lists: &Lists) -> Div {
    let shown = look.view().lists.tab;
    let tabs = [
        ("Event", "list-events", ListTab::Events),
        ("Marker", "list-markers", ListTab::Markers),
        ("Tempo", "list-tempo", ListTab::Tempo),
        ("Signature", "list-signature", ListTab::Signature),
    ]
    .into_iter()
    .fold(
        div().flex().flex_shrink_0().justify_center().p(dp(4.0)),
        |row, (text, name, tab)| {
            let button = Button::new(name)
                .look(ButtonLook::Plain)
                .text(text)
                .width(70.0);
            row.child(look.toggle(button, shown == tab, move |s, _| s.ui.lists.tab = tab))
        },
    );
    let list = match shown {
        ListTab::Events => div().child(lists.events.clone()),
        ListTab::Markers => div().child(lists.markers.clone()),
        ListTab::Tempo | ListTab::Signature => div()
            .debug_selector(|| "list-hint".to_string())
            .p(dp(8.0))
            .text_color(look.theme.text_dim)
            .child(say("This list is not shown in this version yet")),
    };
    panes::pane(look, panes::LISTS_W)
        .child(tabs)
        .child(list.flex_1().min_h_0())
}

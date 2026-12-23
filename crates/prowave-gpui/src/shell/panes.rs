//! The panes right of the Tracks area: the List Editors with their tables, and the Note Pad.
//! Their fields and tables are made when first shown and kept, so that they keep their scroll
//! and selection.

use gpui::{
    div, AnyElement, AppContext, Context, Div, Entity, IntoElement, ParentElement, SharedString,
    Styled, Subscription, WeakEntity, Window,
};
use prowave_document::project_io::MAX_NOTES;
use prowave_ui_kit::{
    dp, Button, ButtonLook, Column, DpStyled, Table, TableEvent, TextField, TextFieldEvent,
};

use super::list_data::{self, TABS};
use super::{Look, Shell};

/// Widths of the two panes, as in the egui app.
pub(super) const LISTS_W: f32 = 330.0;
pub(super) const NOTES_W: f32 = 260.0;

/// The Note Pad's field.
pub(super) struct Notes {
    pub field: Entity<TextField>,
    _events: Subscription,
}

/// The tables of the Event and Marker tabs.
pub(super) struct Lists {
    pub events: Entity<Table>,
    pub markers: Entity<Table>,
    _events: [Subscription; 2],
}

/// What a cell of the Event list shows.
fn event_cell(shell: &Shell, row: usize, column: usize) -> String {
    let Some(event) = shell.demo.events.get(row) else {
        return String::new();
    };
    match column {
        0 => list_data::position(event.at),
        1 => "Note".into(),
        2 => event.channel.to_string(),
        3 => list_data::note_name(event.pitch),
        4 => event.velocity.to_string(),
        _ => list_data::length(event.length),
    }
}

fn marker_cell(shell: &Shell, row: usize, column: usize) -> String {
    let Some(marker) = shell.demo.markers.get(row) else {
        return String::new();
    };
    match column {
        0 => list_data::position(marker.at),
        1 => marker.name.clone(),
        _ => list_data::length(marker.length),
    }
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
    pub(super) fn make_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.notes.is_some() {
            return;
        }
        let home = self.focus.clone();
        let text = self.demo.notes.clone();
        let field = cx.new(|cx| {
            let mut field = TextField::new("notes", window, cx)
                .multiline()
                .limit(MAX_NOTES)
                .home(home);
            field.set_text(&text, cx);
            field
        });
        let events = cx.subscribe(&field, |shell, _, event, _| {
            if let TextFieldEvent::Changed(text) = event {
                shell.demo.notes = text.to_string();
            }
        });
        self.notes = Some(Notes {
            field,
            _events: events,
        });
    }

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
        let (notes, marks) = (self.demo.events.len(), self.demo.markers.len());
        events.update(cx, |table, cx| table.set_rows(notes, cx));
        markers.update(cx, |table, cx| table.set_rows(marks, cx));
        self.lists = Some(Lists {
            events,
            markers,
            _events: subscriptions,
        });
    }

    /// The table of the Event tab, once shown.
    pub fn event_table(&self) -> Option<&Entity<Table>> {
        self.lists.as_ref().map(|lists| &lists.events)
    }

    pub fn marker_table(&self) -> Option<&Entity<Table>> {
        self.lists.as_ref().map(|lists| &lists.markers)
    }

    /// The Note Pad's field, once shown.
    pub fn notes_field(&self) -> Option<&Entity<TextField>> {
        self.notes.as_ref().map(|notes| &notes.field)
    }

    fn event_list(
        &mut self,
        table: &Entity<Table>,
        event: &TableEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            &TableEvent::Activate {
                row,
                column: Some(column),
            } if column != 1 => {
                // A note's name is typed as its number.
                let text = match self.demo.events.get(row) {
                    Some(note) if column == 3 => note.pitch.to_string(),
                    Some(_) => event_cell(self, row, column),
                    None => return,
                };
                table.update(cx, |table, cx| table.edit(row, column, &text, window, cx));
            }
            TableEvent::Edited { row, column, text } => {
                let moved = self.type_event(*row, *column, text);
                if let Some(to) = moved.filter(|to| to != row) {
                    table.update(cx, |table, cx| table.select([to], cx));
                }
                table.update(cx, |_, cx| cx.notify());
                cx.notify();
            }
            TableEvent::Delete => {
                let gone: Vec<usize> = table.read(cx).selection().rows().collect();
                let mut row = 0;
                self.demo.events.retain(|_| {
                    row += 1;
                    gone.binary_search(&(row - 1)).is_err()
                });
                let count = self.demo.events.len();
                table.update(cx, |table, cx| {
                    table.select([], cx);
                    table.set_rows(count, cx);
                });
                cx.notify();
            }
            _ => {}
        }
    }

    /// Puts what was typed in a cell into its note, if it reads as one of its values. Returns
    /// the row the note is in afterwards: a new position moves it.
    fn type_event(&mut self, row: usize, column: usize, text: &str) -> Option<usize> {
        let note = self.demo.events.get_mut(row)?;
        match column {
            0 => note.at = list_data::parse_position(text)?,
            2 => note.channel = list_data::parse_in(text, 1..=16)?,
            3 => note.pitch = list_data::parse_in(text, 0..=127)?,
            4 => note.velocity = list_data::parse_in(text, 1..=127)?,
            5 => note.length = list_data::parse_length(text)?,
            _ => return None,
        }
        let note = *note;
        self.demo.events.sort_by_key(|e| e.at);
        self.demo.events.iter().position(|e| *e == note)
    }

    fn marker_list(
        &mut self,
        table: &Entity<Table>,
        event: &TableEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            &TableEvent::Activate {
                row,
                column: Some(1),
            } => {
                let text = marker_cell(self, row, 1);
                table.update(cx, |table, cx| table.edit(row, 1, &text, window, cx));
            }
            TableEvent::Edited { row, text, .. } => {
                // As the egui list: trimmed, and never emptied.
                let name = text.trim();
                if let Some(marker) = self.demo.markers.get_mut(*row) {
                    if !name.is_empty() {
                        marker.name = name.to_string();
                    }
                }
                table.update(cx, |_, cx| cx.notify());
                cx.notify();
            }
            TableEvent::Delete => {
                let gone: Vec<usize> = table.read(cx).selection().rows().collect();
                for &row in gone.iter().rev() {
                    if row < self.demo.markers.len() {
                        self.demo.markers.remove(row);
                    }
                }
                let count = self.demo.markers.len();
                table.update(cx, |table, cx| {
                    table.select([], cx);
                    table.set_rows(count, cx);
                });
                cx.notify();
            }
            _ => {}
        }
    }
}

/// The frame of a right pane, `width` points wide.
fn pane(look: &Look, width: f32) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .min_h_0()
        .w(dp(width))
        .bg(look.theme.inspector)
        .border_l_dp(1.0)
        .border_color(look.theme.split)
}

/// The List Editors pane: its tabs and the list of the one shown.
pub(super) fn lists(look: &Look, lists: &Lists) -> Div {
    let tabs = [
        ("Event", TABS[0]),
        ("Marker", TABS[1]),
        ("Tempo", TABS[2]),
        ("Signature", TABS[3]),
    ]
    .into_iter()
    .fold(
        div().flex().flex_shrink_0().justify_center().p(dp(4.0)),
        |row, (text, name)| {
            let button = Button::new(name)
                .look(ButtonLook::Plain)
                .text(text)
                .width(70.0);
            row.child(look.choice(button, &TABS, name))
        },
    );
    let list = if look.demo.is_lit(TABS[0]) {
        div().child(lists.events.clone())
    } else if look.demo.is_lit(TABS[1]) {
        div().child(lists.markers.clone())
    } else {
        // Tempo and signature come with their area.
        div().p(dp(8.0)).text_color(look.theme.text_dim)
    };
    pane(look, LISTS_W)
        .child(tabs)
        .child(list.flex_1().min_h_0())
}

pub(super) fn notes(look: &Look, notes: &Notes) -> Div {
    pane(look, NOTES_W)
        .child(div().flex_shrink_0().p(dp(8.0)).child("Notes"))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .px(dp(6.0))
                .pb(dp(6.0))
                .child(notes.field.clone()),
        )
}

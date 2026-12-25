//! The Marker tab: every marker with its position, name and length. A click on a row moves the
//! playhead to it, a double click renames it, and a right click offers Rename and Delete.

use gpui::{
    div, AnyElement, Context, Div, Entity, IntoElement, ParentElement, Point, SharedString, Styled,
    Window,
};
use prowave_document::i18n::tr;
use prowave_studio::list_text::marker_cells;
use prowave_studio::marker_track;
use prowave_studio::native_popup::Item;
use prowave_ui_kit::{dp, Table, TableEvent};

use super::super::canvas::colour;
use super::super::choices;
use super::super::Shell;
use super::{figures, Lists};

/// The column a marker's name is in.
const NAME: usize = 1;

/// What the right click offers.
#[derive(Clone, Copy, Debug)]
enum Pick {
    Rename,
    Delete,
}

/// What a cell shows: the position has the marker's colour before it.
pub(super) fn cell(shell: &Shell, row: usize, column: usize) -> AnyElement {
    let p = &shell.session.project;
    let mut cells = marker_cells(p, row);
    let text = cells
        .get_mut(column)
        .map(std::mem::take)
        .unwrap_or_default();
    if column == NAME {
        return SharedString::from(text).into_any_element();
    }
    let text = figures(&text);
    let Some(marker) = p.markers.get(row).filter(|_| column == 0) else {
        return text.into_any_element();
    };
    div()
        .flex()
        .items_center()
        .gap(dp(6.0))
        .child(
            div()
                .w(dp(5.0))
                .h(dp(10.0))
                .rounded(dp(1.0))
                .bg(colour(marker.color)),
        )
        .child(text)
        .into_any_element()
}

impl Shell {
    pub(super) fn marker_list_event(
        &mut self,
        table: &Entity<Table>,
        event: &TableEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TableEvent::Selected => {
                let row = table.read(cx).selection().rows().next();
                self.go_to_marker(row, window, cx);
            }
            // As in the egui app, a double click anywhere on the row renames.
            &TableEvent::Activate { row, .. } => self.rename_marker(table, row, window, cx),
            TableEvent::Edited { row, text, .. } => {
                marker_track::rename(&mut self.session.project, *row, text);
                self.acted(window, cx);
                table.update(cx, |_, cx| cx.notify());
            }
            &TableEvent::Menu { row, at } => self.marker_menu(row, at, window, cx),
            TableEvent::Delete => {
                let row = table.read(cx).selection().rows().next();
                if let Some(row) = row {
                    self.delete_marker(row);
                    self.acted(window, cx);
                }
            }
            _ => {}
        }
    }

    /// A click on a row moves the playhead to its marker, as one on the Marker track does.
    fn go_to_marker(&mut self, row: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let beat = row.and_then(|row| self.session.project.markers.get(row));
        if let Some(beat) = beat.map(|m| m.beat) {
            self.session.project.position_beats = beat;
            self.acted(window, cx);
        }
    }

    fn rename_marker(
        &mut self,
        table: &Entity<Table>,
        row: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = self
            .session
            .project
            .markers
            .get(row)
            .map(|m| m.name.clone())
        else {
            return;
        };
        table.update(cx, |table, cx| table.edit(row, NAME, &name, window, cx));
    }

    fn delete_marker(&mut self, row: usize) {
        marker_track::run(&mut self.session.project, marker_track::Action::Delete(row));
    }

    fn marker_menu(
        &mut self,
        row: usize,
        at: Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = vec![
            Item::action(tr("Rename Marker"), Pick::Rename),
            Item::action(tr("Delete Marker"), Pick::Delete),
        ];
        let menu = choices::studio_menu(items);
        self.show_at(
            menu,
            at,
            move |shell, pick, window, cx| match pick {
                Pick::Rename => {
                    let Some(table) = shell.marker_table().cloned() else {
                        return;
                    };
                    // Once the menu is gone and has given the focus back.
                    cx.defer_in(window, move |shell, window, cx| {
                        shell.rename_marker(&table, row, window, cx);
                    });
                }
                Pick::Delete => shell.delete_marker(row),
            },
            window,
            cx,
        );
    }
}

/// The Marker tab.
pub(super) fn tab(lists: &Lists) -> Div {
    let area = div().flex_1().min_h_0().child(lists.markers.clone());
    div().flex().flex_col().flex_1().min_h_0().child(area)
}

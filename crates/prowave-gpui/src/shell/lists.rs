//! The List Editors: the events of the selected region, or of its track, the markers, and the
//! tempo and signature changes, in tables that read and write the project.

mod changes;
mod events;
mod keys;
mod markers;

use std::collections::HashSet;

use gpui::{
    div, AnyElement, AppContext, Context, Div, Entity, InteractiveElement, IntoElement,
    ParentElement, SharedString, Styled, Subscription, WeakEntity, Window,
};
use prowave_document::event_edit::Source;
use prowave_document::i18n::tr;
use prowave_studio::event_list::{followed_scroll, playhead_row, shown_events, Event, ListTab};
use prowave_studio::keys::command::Scope;
use prowave_studio::tempo_list::{self, Kind};
use prowave_ui_kit::{dp, Button, ButtonLook, Column, Metrics, Table};

use super::choices::say;
use super::{panes, Look, Shell};

/// The tables of the four tabs.
pub(super) struct Lists {
    pub events: Entity<Table>,
    pub markers: Entity<Table>,
    pub tempo: Entity<Table>,
    pub signature: Entity<Table>,
    /// The events the table shows, as of the last tick.
    rows: Vec<Event>,
    _events: [Subscription; 4],
}

/// Which events are selected, to look rows up in.
fn key(((t, r), source): &((usize, usize), Source)) -> (usize, usize, bool, usize) {
    match *source {
        Source::Note(i) => (*t, *r, true, i),
        Source::Control(i, _) => (*t, *r, false, i),
    }
}

/// A cell of a list, read from the shell when the table draws it.
fn cell(
    shell: WeakEntity<Shell>,
    draw: fn(&Shell, &WeakEntity<Shell>, usize, usize) -> AnyElement,
) -> impl Fn(usize, usize, &mut Window, &mut gpui::App) -> AnyElement {
    move |row, column, _, cx| match shell.upgrade() {
        Some(owner) => draw(owner.read(cx), &shell, row, column),
        None => div().into_any_element(),
    }
}

/// A position or a length, its bars, beats, divisions and ticks set apart as Logic sets them:
/// the interface's font has a narrow space.
fn figures(text: &str) -> Div {
    let parts = text
        .split(' ')
        .map(|part| SharedString::from(part.to_string()));
    div()
        .flex()
        .gap(dp(5.0))
        .whitespace_nowrap()
        .children(parts)
}

/// The text of a column's header in the interface's language.
fn title(text: &str) -> String {
    tr(text).to_string()
}

fn event_columns() -> Vec<Column> {
    events::COLUMNS
        .iter()
        .enumerate()
        .map(|(i, &(name, width, field))| {
            let mut column = Column::new(title(name), width);
            if field.is_some() {
                column = column.draggable();
            }
            match i {
                4..=6 => column.end(),
                7 => column.stretch(),
                _ => column,
            }
        })
        .collect()
}

impl Shell {
    pub(crate) fn make_lists(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.lists.is_some() {
            return;
        }
        let shell = cx.weak_entity();
        let events = cx.new(|cx| {
            let draw = |s: &Shell, _: &WeakEntity<Shell>, row, column| events::cell(s, row, column);
            Table::new("events", event_columns(), cell(shell.clone(), draw), cx)
        });
        let markers = cx.new(|cx| {
            let columns = vec![
                Column::new(title("Position"), 104.0),
                Column::new(title("Name"), 130.0).stretch(),
                Column::new(title("Length"), 76.0),
            ];
            let draw =
                |s: &Shell, _: &WeakEntity<Shell>, row, column| markers::cell(s, row, column);
            Table::new("markers", columns, cell(shell.clone(), draw), cx).single()
        });
        let tempo = cx.new(|cx| {
            let columns = vec![
                Column::new(title("Position"), 138.0),
                Column::new(title("Tempo"), 100.0).draggable(),
                Column::new(title("Curve"), 64.0).stretch(),
            ];
            let draw = |s: &Shell, weak: &WeakEntity<Shell>, row, column| {
                changes::cell(s, weak, Kind::Tempo, row, column)
            };
            Table::new("tempo", columns, cell(shell.clone(), draw), cx).single()
        });
        let signature = cx.new(|cx| {
            let columns = vec![
                Column::new(title("Position"), 138.0),
                Column::new(title("Signature"), 100.0).draggable().stretch(),
            ];
            let draw = |s: &Shell, weak: &WeakEntity<Shell>, row, column| {
                changes::cell(s, weak, Kind::Signature, row, column)
            };
            Table::new("signature", columns, cell(shell, draw), cx).single()
        });
        let subscriptions = [
            cx.subscribe_in(&events, window, Self::event_list_event),
            cx.subscribe_in(&markers, window, Self::marker_list_event),
            cx.subscribe_in(&tempo, window, |shell, table, event, window, cx| {
                shell.change_list_event(Kind::Tempo, table, event, window, cx);
            }),
            cx.subscribe_in(&signature, window, |shell, table, event, window, cx| {
                shell.change_list_event(Kind::Signature, table, event, window, cx);
            }),
        ];
        self.lists = Some(Lists {
            events,
            markers,
            tempo,
            signature,
            rows: Vec::new(),
            _events: subscriptions,
        });
        self.follow_lists(cx);
    }

    /// Reads the rows again, keeping the selected ones selected, and follows the playhead.
    pub(super) fn follow_lists(&mut self, cx: &mut Context<Self>) {
        if !self.session.ui.show_lists {
            return;
        }
        match self.session.ui.lists.tab {
            ListTab::Events => self.follow_events(cx),
            ListTab::Markers => self.follow_markers(cx),
            ListTab::Tempo => self.follow_changes(Kind::Tempo, cx),
            ListTab::Signature => self.follow_changes(Kind::Signature, cx),
        }
    }

    fn follow_events(&mut self, cx: &mut Context<Self>) {
        let Some(lists) = &mut self.lists else {
            return;
        };
        let (p, s) = (&self.session.project, &self.session.ui);
        lists.rows = shown_events(p, s);
        let count = lists.rows.len();
        let chosen: HashSet<_> = s.lists.selected.iter().map(key).collect();
        let selected = (0..count).filter(|&i| chosen.contains(&key(&lists.rows[i].at)));
        let selected: Vec<usize> = selected.collect();
        let line = playhead_row(&lists.rows, p.position_beats);
        let color = if p.recording {
            cx.global::<prowave_ui_kit::Theme>().record
        } else {
            cx.global::<prowave_ui_kit::Theme>().playhead
        };
        // The list pages along with the line while the song plays.
        let follow = s.lists.follow && p.playing;
        let row_h = cx.global::<Metrics>().row_h * self.tracks.point;
        lists.events.update(cx, |table, cx| {
            table.set_rows(count, cx);
            if !table.selection().rows().eq(selected.iter().copied()) {
                table.select(selected, cx);
            }
            table.set_line((count > 0).then_some((line, color)), cx);
            if follow {
                let scroll = table.scroll();
                let view = f32::from(scroll.bounds().size.height);
                let most = (count as f32 * row_h - view + row_h).max(0.0);
                let at = f32::from(-scroll.offset().y);
                let to = followed_scroll(at, line as f32 * row_h, view, most);
                if view > 0.0 && to != at {
                    scroll.set_offset(gpui::point(scroll.offset().x, gpui::px(-to)));
                    cx.notify();
                }
            }
        });
    }

    fn follow_markers(&mut self, cx: &mut Context<Self>) {
        let Some(lists) = &self.lists else {
            return;
        };
        let p = &self.session.project;
        let count = p.markers.len();
        // The marker at the playhead is the one shown selected, as on the Marker track.
        let here = p.marker_at(p.position_beats);
        lists.markers.update(cx, |table, cx| {
            table.set_rows(count, cx);
            if !table.selection().rows().eq(here) {
                table.select(here, cx);
            }
        });
    }

    fn follow_changes(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let Some(lists) = &self.lists else {
            return;
        };
        let p = &self.session.project;
        let count = tempo_list::count(p, kind);
        let view = &mut self.session.ui.lists;
        let (list, table) = match kind {
            Kind::Tempo => (&mut view.tempo, &lists.tempo),
            Kind::Signature => (&mut view.signature, &lists.signature),
        };
        list.selected = list.selected.filter(|&i| i < count);
        let selected = list.selected;
        table.update(cx, |table, cx| {
            table.set_rows(count, cx);
            if !table.selection().rows().eq(selected) {
                table.select(selected, cx);
            }
        });
    }

    /// A press in the List Editors gives them the keys, as Logic's key focus does.
    fn focus_lists(&mut self) {
        self.session.ui.key_commands.memory.focus = Some(Scope::EventList);
        self.sync_piano_focus();
    }

    /// The table of the Event tab, once shown.
    pub fn event_table(&self) -> Option<&Entity<Table>> {
        self.lists.as_ref().map(|lists| &lists.events)
    }

    pub fn marker_table(&self) -> Option<&Entity<Table>> {
        self.lists.as_ref().map(|lists| &lists.markers)
    }

    pub fn tempo_table(&self) -> Option<&Entity<Table>> {
        self.lists.as_ref().map(|lists| &lists.tempo)
    }

    pub fn signature_table(&self) -> Option<&Entity<Table>> {
        self.lists.as_ref().map(|lists| &lists.signature)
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
                .text(say(text))
                .width(76.0)
                .lit(look.theme.button_on);
            row.child(look.toggle(button, shown == tab, move |s, _| s.ui.lists.tab = tab))
        },
    );
    let body = match shown {
        ListTab::Events => events::tab(look, lists),
        ListTab::Markers => markers::tab(lists),
        ListTab::Tempo => changes::tab(look, lists, Kind::Tempo),
        ListTab::Signature => changes::tab(look, lists, Kind::Signature),
    };
    let shell = look.shell.clone();
    panes::pane(look, panes::LISTS_W)
        .capture_any_mouse_down(move |_, _, cx| {
            shell.update(cx, |shell, _| shell.focus_lists());
        })
        .child(tabs)
        .child(body)
}

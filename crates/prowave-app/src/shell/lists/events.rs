//! The Event tab of the List Editors: its menus, the event type filters, the header with the
//! Quantize box, and the table. The editing is the studio's (`event_menus`, `event_type`).

use gpui::{
    div, AnyElement, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window,
};
use prowave_document::event_edit::{At, Column as Field, Filter};
use prowave_document::i18n::tr;
use prowave_document::note_edit::GRIDS;
use prowave_document::undo::UndoCmd;
use prowave_studio::event_list::{self, Event};
use prowave_studio::event_menus::{self, Command};
use prowave_studio::event_type::{self, Typing};
use prowave_studio::list_text::{event_cells, typed_text};
use prowave_studio::native_popup::Item;
use prowave_ui_kit::{
    dp, Anchoring, Button, ButtonLook, DpStyled, MenuButton, MenuSpec, Table, TableEvent, Target,
};

use super::super::choices::{self, say};
use super::super::{Look, Shell};
use super::{figures, Lists};

/// The columns of the Event table and what each one edits.
pub(super) const COLUMNS: [(&str, f32, Option<Field>); 8] = [
    ("L", 12.0, None),
    ("ID", 18.0, None),
    ("Position", 90.0, Some(Field::Position)),
    ("Status", 52.0, None),
    ("Ch", 24.0, Some(Field::Channel)),
    ("Num", 34.0, Some(Field::Num)),
    ("Val", 32.0, Some(Field::Val)),
    ("Length/Info", 66.0, Some(Field::Length)),
];

/// What each column of the Event table edits.
pub(super) fn field(column: usize) -> Option<Field> {
    COLUMNS.get(column).and_then(|c| c.2)
}

/// A pull-down or pop-up of the Event tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListMenu {
    Edit,
    Functions,
    View,
    Quantize,
}

/// What an entry of those menus asks for.
#[derive(Clone, Copy, Debug)]
enum Pick {
    Run(Command),
    History(UndoCmd),
    Catch,
    TimePositions,
    EndPositions,
    Grid(usize),
}

/// What a cell of the Event list shows.
pub(super) fn cell(shell: &Shell, row: usize, column: usize) -> AnyElement {
    let Some(lists) = shell.lists.as_ref() else {
        return div().into_any_element();
    };
    let Some(event) = lists.rows.get(row) else {
        return div().into_any_element();
    };
    let list = &shell.session.ui.lists;
    let text = match column {
        0 => String::new(),
        1 if event.art != 0 => event.art.to_string(),
        1 => String::new(),
        _ => {
            let mut cells = event_cells(
                &shell.session.project,
                event,
                list.time_positions,
                list.end_positions,
            );
            cells
                .get_mut(column - 2)
                .map(std::mem::take)
                .unwrap_or_default()
        }
    };
    content(event, column, text)
}

/// A cell's text, grey for the events of another region. A controller's name is against the
/// left edge of the last column, a length against the right.
fn content(event: &Event, column: usize, text: String) -> AnyElement {
    let right = matches!(column, 4..=6) || (column == 7 && !event.control);
    let mut cell = div().w_full().flex().whitespace_nowrap();
    if right {
        cell = cell.justify_end();
    }
    if event.dim {
        cell = cell.text_color(gpui::rgb(0x767676));
    }
    let apart = column == 2 || (column == 7 && !event.control);
    let cell = if apart {
        cell.child(figures(&text))
    } else {
        cell.child(SharedString::from(text))
    };
    cell.into_any_element()
}

impl Shell {
    /// The events of the rows of the Event table.
    pub(super) fn events_of(&self, rows: impl Iterator<Item = usize>) -> Vec<At> {
        let shown = self.lists.as_ref().map_or(&[][..], |l| &l.rows);
        rows.filter_map(|row| shown.get(row).map(|e| e.at))
            .collect()
    }

    /// The rows the commands work on: those shown that are not another region's.
    fn event_rows(&self) -> Vec<At> {
        event_list::rows(&self.session.project, &self.session.ui)
    }

    /// Runs a command of the Event list, one undo step.
    pub fn run_event_command(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.event_rows();
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        event_menus::run(p, s, command, &rows);
        self.acted(window, cx);
    }

    pub(super) fn event_list_event(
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
            &TableEvent::Drag { column, steps, .. } => {
                let Some(field) = field(column) else {
                    return;
                };
                self.driver.dragging = true;
                let (p, s) = (&mut self.session.project, &self.session.ui);
                if event_list::nudge_selected(p, s, field, steps) {
                    self.tick(window, cx);
                }
            }
            TableEvent::DragEnd => {
                self.driver.dragging = false;
                self.acted(window, cx);
            }
            TableEvent::Delete => self.run_event_command(Command::Delete, window, cx),
            _ => {}
        }
    }

    /// The + of the list's header.
    fn add_event(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        event_list::add_at_playhead(p, s);
        self.acted(window, cx);
    }

    /// Opens one of the Event tab's menus at its button.
    pub(super) fn open_list_menu(
        &mut self,
        which: ListMenu,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = list_menu(which, &self.session);
        let menu = choices::studio_menu(items);
        let anchoring = match which {
            ListMenu::Quantize => Anchoring::Over(target, self.session.ui.lists.quantize),
            _ => Anchoring::Below(target),
        };
        let spec = MenuSpec::new(menu.entries.clone(), anchoring);
        self.show(
            spec,
            move |shell, id, window, cx| {
                let Some(pick) = menu.action(id) else {
                    return;
                };
                shell.pick_list(pick, window, cx);
            },
            window,
            cx,
        );
    }

    fn pick_list(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        match pick {
            Pick::Run(command) => return self.run_event_command(command, window, cx),
            Pick::Grid(grid) => {
                self.session.ui.lists.quantize = grid;
                return self.run_event_command(Command::Quantize, window, cx);
            }
            Pick::History(command) => self.session.ui.undo_cmd = Some(command),
            Pick::Catch => self.session.ui.lists.follow ^= true,
            Pick::TimePositions => self.session.ui.lists.time_positions ^= true,
            Pick::EndPositions => self.session.ui.lists.end_positions ^= true,
        }
        self.acted(window, cx);
    }
}

/// The entries of the Edit, Functions and View menus and of the Quantize box.
fn list_menu(which: ListMenu, session: &prowave_studio::session::Session) -> Vec<Item<Pick>> {
    let list = &session.ui.lists;
    let entry = |label: &str, on: bool, pick: Pick| Item::Action {
        text: tr(label).to_string(),
        enabled: on,
        checked: false,
        action: pick,
    };
    let check = |label: &str, checked: bool, pick: Pick| Item::Action {
        text: tr(label).to_string(),
        enabled: true,
        checked,
        action: pick,
    };
    match which {
        ListMenu::Edit => {
            let any = !list.selected.is_empty();
            let paste = !list.clipboard.is_empty();
            let mut items = vec![
                entry("Undo", session.ui.can_undo, Pick::History(UndoCmd::Undo)),
                entry("Redo", session.ui.can_redo, Pick::History(UndoCmd::Redo)),
                Item::Separator,
            ];
            items.extend(
                [
                    ("Cut", Command::Cut, any),
                    ("Copy", Command::Copy, any),
                    ("Paste", Command::Paste, paste),
                    ("Delete", Command::Delete, any),
                    ("Select All", Command::SelectAll, true),
                    ("Invert Selection", Command::Invert, true),
                    ("Deselect All", Command::DeselectAll, any),
                ]
                .map(|(label, what, on)| entry(label, on, Pick::Run(what))),
            );
            items
        }
        ListMenu::Functions => [
            ("Quantize", Command::Quantize),
            ("Delete Duplicate Events", Command::DeleteDuplicates),
            ("Remove Overlaps", Command::RemoveOverlaps),
            ("Legato", Command::Legato),
            ("MIDI Transform…", Command::Transform),
        ]
        .map(|(label, what)| entry(label, true, Pick::Run(what)))
        .into_iter()
        .collect(),
        ListMenu::View => vec![
            check("Catch Playhead", list.follow, Pick::Catch),
            check(
                "Show Positions as Time",
                list.time_positions,
                Pick::TimePositions,
            ),
            check(
                "Show Lengths as End Positions",
                list.end_positions,
                Pick::EndPositions,
            ),
        ],
        ListMenu::Quantize => GRIDS
            .iter()
            .enumerate()
            .map(|(i, (label, _))| check(label, list.quantize == i, Pick::Grid(i)))
            .collect(),
    }
}

/// A pull-down button that opens the menu `which`.
fn pull_down(look: &Look, id: &'static str, title: &str, which: ListMenu) -> MenuButton {
    let shell = look.shell.clone();
    MenuButton::pull_down(id, say(title)).on_open(move |target, window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open_list_menu(which, target, window, cx)
        });
    })
}

fn row() -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(4.0))
        .px(dp(6.0))
}

fn toolbar(look: &Look) -> Div {
    let t = look.theme;
    let follow = look.view().lists.follow;
    let back = Button::new("list-back")
        .look(ButtonLook::Plain)
        .text("‹")
        .label(say("Back"))
        .width(22.0)
        .disabled(true);
    let catch = Button::new("list-catch")
        .look(ButtonLook::Face)
        .text(">T<")
        .label(say("Catch Playhead"))
        .width(30.0)
        .lit(t.button_on);
    let catch = look.toggle(catch, follow, |s, on| s.ui.lists.follow = on);
    row()
        .h(dp(28.0))
        .bg(t.toolbar)
        .child(back)
        .child(pull_down(look, "list-edit", "Edit", ListMenu::Edit))
        .child(pull_down(
            look,
            "list-functions",
            "Functions",
            ListMenu::Functions,
        ))
        .child(pull_down(look, "list-view", "View", ListMenu::View))
        .child(div().flex_1())
        .child(catch)
}

/// The event type buttons: a type that is off is hidden.
fn filters(look: &Look) -> Div {
    const LABELS: [&str; 8] = [
        "Notes",
        "Progr. Change",
        "Pitch Bend",
        "Controller",
        "Aftertouch",
        "Poly Aftertouch",
        "Syst. Exclusive",
        "Additional Info",
    ];
    let hidden = look.view().lists.hidden;
    let t = look.theme;
    let mut block = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(4.0))
        .p(dp(5.0))
        .bg(t.row);
    for line in 0..2 {
        let buttons = (0..4).map(|col| {
            let i = line * 4 + col;
            let filter = Filter::ALL[i];
            let on = hidden & filter.bit() == 0;
            let button = Button::new(("list-filter", i))
                .look(ButtonLook::Face)
                .text(say(LABELS[i]))
                .height(18.0)
                .grow()
                .fitted(10.5)
                .lit(t.button_on);
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .child(look.toggle(button, on, move |s, _| s.ui.lists.toggle_filter(filter)))
        });
        block = block.child(div().flex().gap(dp(4.0)).children(buttons));
    }
    block
}

fn header(look: &Look) -> Div {
    let t = look.theme;
    let add = Button::new("list-add")
        .text("+")
        .label(say("Add a note at the playhead"))
        .width(22.0)
        .height(18.0)
        .on_click(look.on_shell(|shell, window, cx| shell.add_event(window, cx)));
    let add = div()
        .id("list-add-tip")
        .tooltip(prowave_ui_kit::tooltip(say("Add a note at the playhead")))
        .child(add);
    let sysex = Button::new("list-sysex")
        .text(say("SysEx…"))
        .width(62.0)
        .height(18.0)
        .on_click(look.on_shell(|shell, window, cx| {
            shell.session.ui.sysex_entry.get_or_insert_with(String::new);
            shell.acted(window, cx);
        }));
    let chosen = look.view().lists.quantize.min(GRIDS.len() - 1);
    let grid = MenuButton::pop_up("list-quantize", say(GRIDS[chosen].0))
        .label(say("Quantize"))
        .width(84.0)
        .on_open({
            let shell = look.shell.clone();
            move |target, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.open_list_menu(ListMenu::Quantize, target, window, cx)
                });
            }
        });
    let quantize = Button::new("list-q")
        .text("Q")
        .label(say("Quantize"))
        .width(22.0)
        .height(18.0)
        .on_click(look.on_shell(|shell, window, cx| {
            shell.run_event_command(Command::Quantize, window, cx);
        }));
    row()
        .h(dp(26.0))
        .bg(t.toolbar)
        .border_b_dp(1.0)
        .border_color(t.split)
        .child(add)
        .child(div().flex_shrink_0().child(say("Notes")))
        .child(div().flex_1())
        .child(sysex)
        .child(
            div()
                .flex_shrink_0()
                .text_color(t.text_dim)
                .child(say("Quantize:")),
        )
        .child(grid)
        .child(quantize)
}

/// The Event tab.
pub(super) fn tab(look: &Look, lists: &Lists) -> Div {
    let area = div().flex_1().min_h_0().child(lists.events.clone());
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(toolbar(look))
        .child(filters(look))
        .child(header(look))
        .child(area)
}

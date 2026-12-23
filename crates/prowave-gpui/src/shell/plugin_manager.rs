//! The Plugin Manager panel: everything installed, with a search, the manufacturers, a table
//! that sorts by any column, and which of the hosted plug-ins may be used.

use std::rc::Rc;

use gpui::{
    div, App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render,
    ScrollHandle, SharedString, Styled, Subscription, WeakEntity, Window,
};
use prowave_document::i18n::{tr, trf};
use prowave_document::{hosted_plugins, plugins};
use prowave_studio::plugin_list::{self, Entry};
use prowave_studio::vamp;
use prowave_ui_kit::{
    dp, scroll_area, Button, ButtonLook, Column, DpStyled, Panels, ScrollAxes, Table, TableEvent,
    TextField, TextFieldEvent, Theme,
};

/// What it is opened as.
pub(super) const ID: &str = "plugin-manager";

/// Where the list of installed plug-ins comes from. A test gives its own.
pub type PluginSource = Rc<dyn Fn() -> Vec<Entry>>;

/// Done was pressed.
pub(super) struct Dismissed;

impl EventEmitter<Dismissed> for PluginManager {}

/// The view in the panel.
pub struct PluginManager {
    source: PluginSource,
    entries: Vec<Entry>,
    /// The plug-ins the project uses that are not here: name and format.
    missing: Vec<(String, String)>,
    /// The entries shown, in the table's order.
    shown: Vec<usize>,
    vendor: Option<String>,
    search: Entity<TextField>,
    table: Entity<Table>,
    vendors: ScrollHandle,
    panels: WeakEntity<Panels>,
    _events: [Subscription; 2],
}

/// The columns: whether it may be used, then what the entry says.
const USE: usize = 0;
const LATENCY: usize = 4;

fn text(entry: &Entry, column: usize) -> String {
    match column {
        USE => entry
            .hosted
            .as_ref()
            .map_or("", |info| {
                if hosted_plugins::blocked(info) {
                    "–"
                } else {
                    "✓"
                }
            })
            .to_string(),
        1 => entry.name.clone(),
        2 => entry.format.clone(),
        3 => entry.vendor.clone(),
        _ => entry.latency.clone(),
    }
}

impl PluginManager {
    pub(super) fn new(
        source: PluginSource,
        panels: WeakEntity<Panels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search =
            cx.new(|cx| TextField::new("plugin-search", window, cx).placeholder(tr("Search")));
        let view = cx.weak_entity();
        let table = cx.new(|cx| {
            let columns = vec![
                Column::new("Use", 36.0),
                Column::new("Name", 180.0)
                    .min_width(80.0)
                    .sortable()
                    .stretch(),
                Column::new("Type", 90.0).sortable(),
                Column::new("Manufacturer", 130.0).sortable(),
                Column::new("Latency", 70.0).sortable().end(),
            ];
            let cell = move |row: usize, column, _: &mut Window, cx: &mut App| {
                let found = view.upgrade().and_then(|view| {
                    let view = view.read(cx);
                    let entry = view.row(row)?;
                    Some(SharedString::from(text(entry, column)))
                });
                found.unwrap_or_default().into_any_element()
            };
            Table::new("plugins", columns, cell, cx)
        });
        let events = [
            cx.subscribe(&search, |view, _, event, cx| {
                if let TextFieldEvent::Changed(_) = event {
                    view.filter(cx);
                }
            }),
            cx.subscribe(&table, |view, _, event, cx| match *event {
                TableEvent::SortBy(column) => view.sort(column, cx),
                TableEvent::Activate { row, column } if column.is_none_or(|c| c == USE) => {
                    view.toggle_use(row, cx);
                }
                _ => {}
            }),
        ];
        let entries = source();
        let mut manager = Self {
            source,
            entries,
            missing: Vec::new(),
            shown: Vec::new(),
            vendor: None,
            search,
            table,
            vendors: ScrollHandle::new(),
            panels,
            _events: events,
        };
        manager.filter(cx);
        manager
    }

    pub fn search(&self) -> &Entity<TextField> {
        &self.search
    }

    pub fn table(&self) -> &Entity<Table> {
        &self.table
    }

    /// The plug-in in the table's row `row`.
    pub fn row(&self, row: usize) -> Option<&Entry> {
        self.entries.get(*self.shown.get(row)?)
    }

    /// Reads the list again: a scan found more.
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        let chosen = self.selected(cx);
        self.entries = (self.source)();
        // The selection stays with its plug-ins, which may have moved.
        let chosen: Vec<usize> = chosen
            .iter()
            .filter_map(|(name, format)| {
                self.entries
                    .iter()
                    .position(|e| &e.name == name && &e.format == format)
            })
            .collect();
        self.narrow(cx);
        self.lay_out(&chosen, cx);
    }

    pub(super) fn set_missing(&mut self, missing: Vec<(String, String)>, cx: &mut Context<Self>) {
        if self.missing != missing {
            self.missing = missing;
            cx.notify();
        }
    }

    /// The Use column: blocks a hosted plug-in, or lets it be used again.
    fn toggle_use(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(info) = self.row(row).and_then(|e| e.hosted.clone()) {
            hosted_plugins::set_blocked(&info, !hosted_plugins::blocked(&info));
            self.table.update(cx, |_, cx| cx.notify());
        }
    }

    /// Name and format of the selected rows.
    fn selected(&self, cx: &App) -> Vec<(String, String)> {
        let table = self.table.read(cx);
        table
            .selection()
            .rows()
            .filter_map(|row| self.row(row))
            .map(|e| (e.name.clone(), e.format.clone()))
            .collect()
    }

    fn selected_entries(&self, cx: &App) -> Vec<usize> {
        let table = self.table.read(cx);
        table
            .selection()
            .rows()
            .filter_map(|row| self.shown.get(row).copied())
            .collect()
    }

    /// Rows again after the search, the manufacturer or the order changed, `chosen` entries
    /// staying selected.
    fn lay_out(&mut self, chosen: &[usize], cx: &mut Context<Self>) {
        let rows: Vec<usize> = self
            .shown
            .iter()
            .enumerate()
            .filter(|(_, entry)| chosen.contains(entry))
            .map(|(row, _)| row)
            .collect();
        let count = self.shown.len();
        self.table.update(cx, |table, cx| {
            table.set_rows(count, cx);
            table.select(rows, cx);
        });
        cx.notify();
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        let chosen = self.selected_entries(cx);
        self.narrow(cx);
        self.lay_out(&chosen, cx);
    }

    fn narrow(&mut self, cx: &App) {
        let query = self.search.read(cx).text().to_string();
        let vendor = self.vendor.as_deref();
        self.shown = (0..self.entries.len())
            .filter(|&i| self.entries[i].matches(vendor, &query))
            .collect();
        self.order(cx);
    }

    fn order(&mut self, cx: &App) {
        let Some((column, rising)) = self.table.read(cx).sort() else {
            return;
        };
        let entries = &self.entries;
        self.shown.sort_by(|&a, &b| {
            let (a, b) = (&entries[a], &entries[b]);
            let by = match column {
                LATENCY => {
                    let number = |e: &Entry| e.latency.parse::<u64>().ok();
                    number(a).cmp(&number(b))
                }
                _ => text(a, column).cmp(&text(b, column)),
            };
            if rising {
                by
            } else {
                by.reverse()
            }
        });
    }

    fn sort(&mut self, column: usize, cx: &mut Context<Self>) {
        let chosen = self.selected_entries(cx);
        self.table.update(cx, |table, cx| {
            let rising = table.sort() != Some((column, true));
            table.set_sort(Some((column, rising)), cx);
        });
        self.order(cx);
        self.lay_out(&chosen, cx);
    }

    fn manufacturers(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let names = plugin_list::vendors(&self.entries);
        let all = std::iter::once(None).chain(names.into_iter().map(|v| Some(v.to_string())));
        let buttons = all.map(move |vendor| {
            let view = view.clone();
            let name = SharedString::from(match &vendor {
                Some(name) => name.clone(),
                None => tr("Show All").to_string(),
            });
            let on = self.vendor == vendor;
            Button::new(name.clone())
                .look(ButtonLook::Plain)
                .text(name)
                .width(130.0)
                .on(on)
                .on_toggle(move |_, _, cx| {
                    view.update(cx, |view, cx| {
                        view.vendor = vendor.clone();
                        view.filter(cx);
                    });
                })
        });
        let column = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .items_center()
            .gap(dp(1.0))
            .py(dp(4.0))
            .children(buttons);
        scroll_area("vendors", &self.vendors, ScrollAxes::Vertical, column, cx)
    }

    /// The count, or that a scan is still running.
    fn state(&self) -> String {
        if plugin_list::scanning() {
            tr("Scanning plug-ins…").to_string()
        } else {
            trf("{} plug-ins installed", &[&self.entries.len()])
        }
    }
}

impl Render for PluginManager {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let panels = self.panels.clone();
        let view = cx.weak_entity();
        let done = Button::new("plugin-done")
            .text("Done")
            .width(64.0)
            .on_click(move |window, cx| {
                // The shell hears of it first; the panel may be gone already.
                let _ = view.update(cx, |_, cx| cx.emit(Dismissed));
                let _ = panels.update(cx, |panels, cx| panels.close(ID, window, cx));
            });
        let view = cx.entity();
        let rescan = Button::new("plugin-rescan")
            .text("Rescan")
            .width(64.0)
            .disabled(plugin_list::scanning())
            .on_click(move |_, cx| {
                hosted_plugins::scan(true);
                plugins::rescan(false);
                vamp::rescan(false);
                view.update(cx, |view, cx| view.refresh(cx));
            });
        let head = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .p(dp(6.0))
            .child(div().text_color(theme.text_dim).child(self.state()))
            .child(div().w(dp(180.0)).child(self.search.clone()));
        let middle = div()
            .flex()
            .flex_1()
            .min_h_0()
            .border_t_dp(1.0)
            .border_b_dp(1.0)
            .border_color(theme.split)
            .child(
                div()
                    .flex_shrink_0()
                    .w(dp(150.0))
                    .h_full()
                    .border_r_dp(1.0)
                    .border_color(theme.split)
                    .child(self.manufacturers(cx)),
            )
            .child(div().flex_1().min_w_0().h_full().child(self.table.clone()));
        let missing = self.missing.iter().map(|(name, format)| {
            div()
                .px(dp(6.0))
                .text_color(theme.status)
                .child(format!("{} {name} ({format})", tr("In use, not found:")))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(head)
            .child(middle)
            .children(missing)
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .justify_between()
                    .p(dp(6.0))
                    .child(rescan)
                    .child(done),
            )
    }
}

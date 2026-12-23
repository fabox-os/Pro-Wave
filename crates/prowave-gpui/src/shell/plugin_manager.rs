//! The Plugin Manager panel over a made-up catalog: search, the manufacturers, and a table that
//! sorts by any column.

use gpui::{
    div, App, AppContext, Context, Entity, IntoElement, ParentElement, Render, ScrollHandle,
    SharedString, Styled, Subscription, WeakEntity, Window,
};
use prowave_ui_kit::{
    dp, scroll_area, Button, ButtonLook, Column, DpStyled, Panels, ScrollAxes, Table, TableEvent,
    TextField, TextFieldEvent, Theme,
};

/// What it is opened as.
pub(super) const ID: &str = "plugin-manager";

/// A plug-in of the catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plugin {
    pub name: String,
    pub format: &'static str,
    pub vendor: &'static str,
    /// In samples.
    pub latency: u32,
}

const VENDORS: [&str; 8] = [
    "Aurora Audio",
    "Basalt DSP",
    "Cirrus Labs",
    "Delta Tone",
    "Ember Works",
    "Fathom",
    "Granite",
    "Harbor Sound",
];

fn catalog() -> Vec<Plugin> {
    const KINDS: [&str; 10] = [
        "Compressor",
        "Equalizer",
        "Reverb",
        "Delay",
        "Chorus",
        "Limiter",
        "Gate",
        "Saturator",
        "Phaser",
        "Analyzer",
    ];
    const FORMATS: [&str; 4] = ["CLAP", "VST3", "LV2", "LADSPA"];
    let mut plugins: Vec<Plugin> = (0..2_000_usize)
        .map(|i| Plugin {
            name: format!("{} {}", KINDS[i * 7 % KINDS.len()], i + 1),
            format: FORMATS[i * 3 % FORMATS.len()],
            vendor: VENDORS[i / 9 % VENDORS.len()],
            latency: (i as u32 * 97 % 11) * 64,
        })
        .collect();
    plugins.sort_by(|a, b| (a.vendor, &a.name).cmp(&(b.vendor, &b.name)));
    plugins
}

/// The view in the panel.
pub struct PluginManager {
    plugins: Vec<Plugin>,
    /// The plug-ins shown, in the table's order.
    shown: Vec<usize>,
    vendor: Option<&'static str>,
    search: Entity<TextField>,
    table: Entity<Table>,
    vendors: ScrollHandle,
    panels: WeakEntity<Panels>,
    _events: [Subscription; 2],
}

fn text(plugin: &Plugin, column: usize) -> String {
    match column {
        0 => plugin.name.clone(),
        1 => plugin.format.to_string(),
        2 => plugin.vendor.to_string(),
        _ => plugin.latency.to_string(),
    }
}

impl PluginManager {
    pub(super) fn new(
        panels: WeakEntity<Panels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| TextField::new("plugin-search", window, cx).placeholder("Search"));
        let view = cx.weak_entity();
        let table = cx.new(|cx| {
            let columns = vec![
                Column::new("Name", 180.0)
                    .min_width(80.0)
                    .sortable()
                    .stretch(),
                Column::new("Type", 70.0).sortable(),
                Column::new("Manufacturer", 130.0).sortable(),
                Column::new("Latency", 70.0).sortable().end(),
            ];
            let cell = move |row: usize, column, _: &mut Window, cx: &mut App| {
                let found = view.upgrade().and_then(|view| {
                    let view = view.read(cx);
                    let plugin = &view.plugins[*view.shown.get(row)?];
                    Some(SharedString::from(text(plugin, column)))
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
            cx.subscribe(&table, |view, _, event, cx| {
                if let TableEvent::SortBy(column) = *event {
                    view.sort(column, cx);
                }
            }),
        ];
        let mut manager = Self {
            plugins: catalog(),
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
    pub fn row(&self, row: usize) -> Option<&Plugin> {
        self.plugins.get(*self.shown.get(row)?)
    }

    /// Which plug-ins the selected rows are.
    fn selected(&self, cx: &App) -> Vec<usize> {
        let table = self.table.read(cx);
        table
            .selection()
            .rows()
            .filter_map(|row| self.shown.get(row).copied())
            .collect()
    }

    /// Rows again after the search, the manufacturer or the order changed, the selection
    /// staying with its plug-ins.
    fn lay_out(&mut self, chosen: &[usize], cx: &mut Context<Self>) {
        let rows: Vec<usize> = self
            .shown
            .iter()
            .enumerate()
            .filter(|(_, plugin)| chosen.contains(plugin))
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
        let chosen = self.selected(cx);
        let query = self.search.read(cx).text().trim().to_lowercase();
        self.shown = (0..self.plugins.len())
            .filter(|&i| {
                let p = &self.plugins[i];
                self.vendor.is_none_or(|v| v == p.vendor)
                    && (query.is_empty()
                        || p.name.to_lowercase().contains(&query)
                        || p.vendor.to_lowercase().contains(&query))
            })
            .collect();
        self.order(cx);
        self.lay_out(&chosen, cx);
    }

    fn order(&mut self, cx: &App) {
        let Some((column, rising)) = self.table.read(cx).sort() else {
            return;
        };
        let plugins = &self.plugins;
        self.shown.sort_by(|&a, &b| {
            let (a, b) = (&plugins[a], &plugins[b]);
            let by = match column {
                3 => a.latency.cmp(&b.latency),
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
        let chosen = self.selected(cx);
        self.table.update(cx, |table, cx| {
            let rising = table.sort() != Some((column, true));
            table.set_sort(Some((column, rising)), cx);
        });
        self.order(cx);
        self.lay_out(&chosen, cx);
    }

    fn manufacturers(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let all = std::iter::once(None).chain(VENDORS.into_iter().map(Some));
        let buttons = all.map(move |vendor| {
            let view = view.clone();
            let name = vendor.unwrap_or("Show All");
            Button::new(name)
                .look(ButtonLook::Plain)
                .text(name)
                .width(130.0)
                .on(self.vendor == vendor)
                .on_toggle(move |_, _, cx| {
                    view.update(cx, |view, cx| {
                        view.vendor = vendor;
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
}

impl Render for PluginManager {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let count = self.plugins.len();
        let panels = self.panels.clone();
        let done = Button::new("plugin-done")
            .text("Done")
            .width(64.0)
            .on_click(move |window, cx| {
                // The panel may be gone already.
                let _ = panels.update(cx, |panels, cx| panels.close(ID, window, cx));
            });
        let head = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .p(dp(6.0))
            .child(
                div()
                    .text_color(theme.text_dim)
                    .child(format!("{count} plug-ins installed")),
            )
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
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(head)
            .child(middle)
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .justify_end()
                    .p(dp(6.0))
                    .child(done),
            )
    }
}

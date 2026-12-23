//! The menus of the toolbars, the pop-up buttons and the strip slots, with the egui app's
//! entries and texts, and its tooltips. Each menu comes with the actions its ids stand for.

use gpui::SharedString;
use prowave_document::i18n::{tr, trf};
use prowave_document::note_edit::GRIDS;
use prowave_document::scales::Scale;
use prowave_engine::FxKind;
use prowave_studio::keys;
use prowave_studio::native_popup::Item;
use prowave_studio::plugin_picker::{category, CATEGORIES};
use prowave_studio::send_menu::send_menu_items;
pub(super) use prowave_studio::send_menu::SendAct;
use prowave_studio::tracks_area::{DragMode, Snap, TrackTool};
use prowave_ui_kit::{Icon, MenuEntry};

use super::demo::Demo;
use super::menubar::shortcut_text;

/// A menu and what each of its entries stands for.
pub(super) struct Menu<A> {
    pub entries: Vec<MenuEntry>,
    actions: Vec<A>,
}

impl<A: Clone> Menu<A> {
    pub fn action(&self, id: &str) -> Option<A> {
        self.actions.get(id.parse::<usize>().ok()?).cloned()
    }
}

/// Numbers the entries as they are made.
struct Ids<A>(Vec<A>);

impl<A> Ids<A> {
    fn item(&mut self, title: impl Into<SharedString>, action: A) -> MenuEntry {
        self.0.push(action);
        MenuEntry::item((self.0.len() - 1).to_string(), title)
    }

    fn menu(self, entries: Vec<MenuEntry>) -> Menu<A> {
        Menu {
            entries,
            actions: self.0,
        }
    }

    /// The studio's pop-up menu lines as entries. A list with a check mark keeps the column on
    /// all its lines.
    fn studio<B>(&mut self, items: Vec<Item<B>>, wrap: &impl Fn(B) -> A) -> Vec<MenuEntry> {
        let checks = items
            .iter()
            .any(|i| matches!(i, Item::Action { checked: true, .. }));
        items
            .into_iter()
            .map(|item| match item {
                Item::Action {
                    text,
                    enabled,
                    checked,
                    action,
                } => {
                    let entry = self.item(text, wrap(action)).enabled(enabled);
                    if checks {
                        entry.checked(checked)
                    } else {
                        entry
                    }
                }
                Item::Label(text) => MenuEntry::label(text),
                Item::Separator => MenuEntry::separator(),
                Item::Sub {
                    text,
                    enabled,
                    items,
                } => MenuEntry::submenu(text, self.studio(items, wrap)).enabled(enabled),
            })
            .collect()
    }
}

/// The pop-up buttons of the toolbars and the Piano Roll's inspector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Snap,
    Drag,
    SendsOnFaders,
    EditorSnap,
    Quantize,
    Scale,
    /// The tool of the pointer, and the one while Command is held.
    Tool,
    CommandTool,
}

impl Choice {
    pub const ALL: [Choice; 8] = [
        Choice::Snap,
        Choice::Drag,
        Choice::SendsOnFaders,
        Choice::EditorSnap,
        Choice::Quantize,
        Choice::Scale,
        Choice::Tool,
        Choice::CommandTool,
    ];

    /// What the choices read, in the order of the menu.
    fn texts(self) -> Vec<String> {
        match self {
            Choice::Snap | Choice::EditorSnap => {
                Snap::ALL.iter().map(|s| s.label().to_string()).collect()
            }
            Choice::Drag => DragMode::ALL
                .iter()
                .map(|d| d.label().to_string())
                .collect(),
            Choice::SendsOnFaders => std::iter::once(tr("Off").to_string())
                .chain((1..=8u16).map(|b| trf("Bus {}", &[&b])))
                .collect(),
            Choice::Quantize => GRIDS.iter().map(|(name, _)| tr(name).to_string()).collect(),
            Choice::Tool | Choice::CommandTool => TrackTool::MENU
                .iter()
                .map(|t| tr(t.name()).to_string())
                .collect(),
            Choice::Scale => std::iter::once(tr("Off").to_string())
                .chain(Scale::ALL.iter().map(|s| s.label().to_string()))
                .collect(),
        }
    }

    /// The choice a new project starts with, as in the egui app.
    pub(super) fn default_index(self) -> usize {
        match self {
            // No Overlap.
            Choice::Drag => 1,
            // 1/16 Note.
            Choice::Quantize => 3,
            _ => 0,
        }
    }

    /// The text the button shows.
    pub(super) fn value(self, demo: &Demo) -> SharedString {
        let texts = self.texts();
        texts
            .get(demo.chosen(self))
            .cloned()
            .unwrap_or_default()
            .into()
    }
}

/// What picking in a pop-up does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Set {
    Index(usize),
    /// Snap to Grid, on or off.
    Grid,
    Division(u16),
    Relative(bool),
}

/// The icon of the tool chosen, where we have drawn one.
pub(super) fn tool_icon(chosen: usize, fallback: Icon) -> Icon {
    match TrackTool::MENU.get(chosen) {
        Some(TrackTool::Pointer) => Icon::Pointer,
        Some(TrackTool::Pencil) => Icon::Pencil,
        _ => fallback,
    }
}

/// The menu of a pop-up button.
pub(super) fn pop_up(choice: Choice, demo: &Demo) -> Menu<Set> {
    let mut ids = Ids(Vec::new());
    let mut entries: Vec<MenuEntry> = choice
        .texts()
        .into_iter()
        .enumerate()
        .map(|(i, text)| {
            ids.item(text, Set::Index(i))
                .checked(i == demo.chosen(choice))
        })
        .collect();
    // Logic's Snap menu goes on with the grid.
    if choice == Choice::Snap {
        let grid = demo.is_lit("snap to grid");
        entries.push(MenuEntry::separator());
        entries.push(ids.item(tr("Snap to Grid"), Set::Grid).checked(grid));
        let divisions = prowave_studio::mooring::DIVISIONS
            .iter()
            .map(|&n| {
                ids.item(prowave_studio::mooring::division_label(n), Set::Division(n))
                    .checked(n == demo.division)
            })
            .collect();
        entries.push(MenuEntry::submenu(tr("Division").to_string(), divisions));
        entries.push(MenuEntry::separator());
        let relative = demo.is_lit("snap relative");
        for (text, value) in [
            ("Snap Regions to Relative Value", true),
            ("Snap Regions to Absolute Value", false),
        ] {
            let item = ids.item(tr(text).to_string(), Set::Relative(value));
            entries.push(item.checked(relative == value));
        }
    }
    ids.menu(entries)
}

/// A pull-down menu of a toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toolbar {
    TracksEdit,
    TracksFunctions,
    TracksView,
    MixerEdit,
    MixerOptions,
    MixerView,
    EditorEdit,
    EditorFunctions,
    EditorView,
}

impl Toolbar {
    pub const ALL: [Toolbar; 9] = [
        Toolbar::TracksEdit,
        Toolbar::TracksFunctions,
        Toolbar::TracksView,
        Toolbar::MixerEdit,
        Toolbar::MixerOptions,
        Toolbar::MixerView,
        Toolbar::EditorEdit,
        Toolbar::EditorFunctions,
        Toolbar::EditorView,
    ];
}

/// A line of a toolbar menu, which only reports its English label.
fn line(label: &'static str, on: bool) -> MenuEntry {
    let mut entry = MenuEntry::item(label, tr(label).to_string()).enabled(on);
    let key = match label {
        "Undo" | "Redo" => keys::shortcut_of(label),
        "Delete" => keys::shortcut_of("Delete"),
        "Repeat Regions" => keys::shortcut_of("region.repeat"),
        "Quantize" => keys::shortcut_of("piano.quantize"),
        _ => None,
    };
    if let Some(key) = key {
        entry = entry.shortcut(shortcut_text(key, cfg!(target_os = "macos")));
    }
    entry
}

/// The entries of a toolbar menu, for the new project: nothing is selected or done yet.
pub(super) fn toolbar_menu(menu: Toolbar, demo: &Demo) -> Vec<MenuEntry> {
    let done = !demo.history.is_empty();
    let undo = || [line("Undo", done), line("Redo", false)];
    let sep = MenuEntry::separator;
    let check = |label, on| line(label, true).checked(on);
    match menu {
        Toolbar::TracksEdit => undo()
            .into_iter()
            .chain([
                sep(),
                line("Cut", false),
                line("Copy", false),
                line("Paste", false),
                line("Delete", false),
                sep(),
                line("Select All", false),
                line("Split Regions at Playhead", false),
                line("Join Regions", false),
                line("Repeat Regions", false),
            ])
            .collect(),
        Toolbar::TracksFunctions => vec![
            line("Set Locators by Regions", false),
            sep(),
            line("Quantize", false),
            line("Bounce in Place…", false),
            line("Convert to New Sampler Track…", false),
            line("Move to Playhead", false),
        ],
        Toolbar::TracksView => vec![
            line("Zoom to Fit", true),
            line("Zoom In", true),
            line("Zoom Out", true),
            sep(),
            check("Catch Playhead", demo.is_lit("catch")),
            check("Show Global Tracks", demo.is_lit("global tracks")),
            line("Configure Track Header…", true),
        ],
        Toolbar::MixerEdit => undo()
            .into_iter()
            .chain([
                line("Copy Channel Strip", true),
                line("Paste Channel Strip", false),
                line("Select Audio Channel Strips", true),
            ])
            .collect(),
        Toolbar::MixerOptions => vec![
            line("Create New Auxiliary Channel Strip", true),
            line("Create New Output Channel Strip", false),
            line("Create New VCA", true),
            line("Create Group…", true),
        ],
        Toolbar::MixerView => {
            let mut parts: Vec<MenuEntry> = prowave_studio::mixer::components::Part::ALL
                .iter()
                .map(|part| check(part.name(), true))
                .collect();
            parts.push(sep());
            parts.push(line("Show All", true));
            vec![
                check("Wide Channel Strips", false),
                check("Show Signal Flow Channel Strips", false),
                MenuEntry::submenu(tr("Channel Strip Components").to_string(), parts),
            ]
        }
        Toolbar::EditorEdit => undo()
            .into_iter()
            .chain([
                sep(),
                line("Cut", false),
                line("Copy", false),
                line("Paste", false),
                line("Delete", false),
                line("Select All", true),
                sep(),
                line("Quantize", false),
            ])
            .collect(),
        Toolbar::EditorFunctions => vec![
            line("Scale Quantize", false),
            sep(),
            line("MIDI Transform…", true),
            line("Transpose…", false),
            line("Legato", false),
            line("Humanize…", false),
            line("Fixed Velocity…", false),
            line("Velocity Limiter…", false),
        ],
        Toolbar::EditorView => vec![
            line("Zoom In", true),
            line("Zoom Out", true),
            sep(),
            line("Zoom to Fit", true),
            sep(),
            check("Time Handles", false),
            check("Show MIDI FX Changes", false),
        ],
    }
}

/// What the plug-in menu of an Audio FX slot does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PluginAct {
    NoPlugin,
    Effect(FxKind),
}

/// Logic's Audio FX plug-in menu, as `plugin_picker::items` lays it out: the categories as
/// submenus, each plug-in a submenu of its one entry. The plug-ins found on the computer come
/// with the session.
pub(super) fn plugins(filled: bool) -> Menu<PluginAct> {
    let mut ids = Ids(Vec::new());
    let mut entries = vec![
        ids.item(tr("No Plug-in").to_string(), PluginAct::NoPlugin)
            .checked(!filled),
        MenuEntry::separator(),
    ];
    for name in CATEGORIES {
        let effects = FxKind::ALL
            .iter()
            .filter(|&&kind| category(kind) == name)
            .map(|&kind| {
                let stereo = ids.item(tr("Stereo").to_string(), PluginAct::Effect(kind));
                MenuEntry::submenu(kind.name(), vec![stereo])
            })
            .collect();
        entries.push(MenuEntry::submenu(tr(name).to_string(), effects));
    }
    ids.menu(entries)
}

/// What the right-click menu of a filled Audio FX slot does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SlotAct {
    Open,
    Bypass,
    Up,
    Down,
    Remove,
}

pub(super) fn effect_slot(bypass: bool, index: usize, count: usize) -> Menu<SlotAct> {
    let mut ids = Ids(Vec::new());
    let entries = vec![
        ids.item(tr("Open").to_string(), SlotAct::Open),
        ids.item(tr("Bypass").to_string(), SlotAct::Bypass)
            .checked(bypass),
        ids.item(tr("Move Up").to_string(), SlotAct::Up)
            .enabled(index > 0),
        ids.item(tr("Move Down").to_string(), SlotAct::Down)
            .enabled(index + 1 < count),
        MenuEntry::separator(),
        ids.item(tr("Remove").to_string(), SlotAct::Remove),
    ];
    ids.menu(entries)
}

/// The menu of a send slot: the Mixer's own.
pub(super) fn send(bus: Option<u16>, on_faders: Option<u16>) -> Menu<SendAct> {
    let slot = bus.map(|bus| prowave_document::model::SendSlot {
        bus: Some(bus),
        level: 0.5,
        pre: false,
        tap: Default::default(),
    });
    let mut ids = Ids(Vec::new());
    let entries = ids.studio(send_menu_items(slot, &[], on_faders), &|act| act);
    ids.menu(entries)
}

/// The menu of an output slot: Stereo Out (0) or a bus.
pub(super) fn output(current: u16) -> Menu<u16> {
    let mut items = vec![Item::checked(tr("Stereo Out"), current == 0, 0u16)];
    items.extend(prowave_studio::mixer::bus_pages(|b| {
        Item::checked(trf("Bus {}", &[&b]), current == b, b)
    }));
    let mut ids = Ids(Vec::new());
    let entries = ids.studio(items, &|bus| bus);
    ids.menu(entries)
}

/// The menu of an input slot: No Input (0) or a device input.
pub(super) fn input(current: u8) -> Menu<u8> {
    let mut ids = Ids(Vec::new());
    let mut entries = vec![
        ids.item(tr("No Input").to_string(), 0)
            .checked(current == 0),
        MenuEntry::separator(),
    ];
    entries.extend((1..=4u8).map(|i| ids.item(trf("Input {}", &[&i]), i).checked(current == i)));
    ids.menu(entries)
}

/// The tooltip of the control bar button the egui app calls `key`.
pub(super) fn bar_tip(key: &str) -> SharedString {
    prowave_studio::tooltips::bar_tip(key)
        .map(|text| tr(text).to_string())
        .unwrap_or_default()
        .into()
}

/// The tooltip of a track header or strip button with this letter.
pub(super) fn button_tip(letter: &str) -> Option<SharedString> {
    let text = prowave_studio::tooltips::button_tip(letter)?;
    Some(tr(text).to_string().into())
}

/// A translated text of the egui app.
pub(super) fn say(text: &str) -> SharedString {
    tr(text).to_string().into()
}

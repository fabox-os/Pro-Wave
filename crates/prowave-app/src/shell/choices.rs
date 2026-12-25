use gpui::{Rgba, SharedString};
use prowave_document::i18n::{tr, trf};
use prowave_document::note_edit::{MODES, ROOTS};
use prowave_studio::keys;
use prowave_studio::mooring::{division_label, DIVISIONS};
use prowave_studio::native_popup::Item;
use prowave_studio::session::Session;
use prowave_studio::tracks_area::{DragMode, Snap, TrackTool};
use prowave_ui_kit::{Icon, MenuEntry};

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
    /// The root of the scale the Piano Roll holds notes to.
    Scale,
    Mode,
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
        Choice::Scale,
        Choice::Mode,
        Choice::Tool,
        Choice::CommandTool,
    ];

    /// What the choices read, in the order of the menu.
    fn texts(self) -> Vec<String> {
        let off = || std::iter::once(tr("Off").to_string());
        match self {
            Choice::Snap | Choice::EditorSnap => {
                Snap::ALL.iter().map(|s| s.label().to_string()).collect()
            }
            Choice::Drag => DragMode::ALL
                .iter()
                .map(|d| d.label().to_string())
                .collect(),
            Choice::SendsOnFaders => off()
                .chain((1..=8u16).map(|b| trf("Bus {}", &[&b])))
                .collect(),
            Choice::Tool | Choice::CommandTool => TrackTool::MENU
                .iter()
                .map(|t| tr(t.name()).to_string())
                .collect(),
            Choice::Scale => off().chain(ROOTS.iter().map(|r| r.to_string())).collect(),
            Choice::Mode => MODES.iter().map(|(name, _)| tr(name).to_string()).collect(),
        }
    }

    /// The place of the current choice in the menu.
    pub(super) fn index(self, session: &Session) -> usize {
        let s = &session.ui;
        let place = |tool: TrackTool| TrackTool::MENU.iter().position(|&t| t == tool);
        match self {
            // The Piano Roll snaps as the Tracks area does.
            Choice::Snap | Choice::EditorSnap => Snap::ALL.iter().position(|&m| m == s.tracks.snap),
            Choice::Drag => DragMode::ALL.iter().position(|&m| m == s.tracks.drag_mode),
            Choice::SendsOnFaders => Some(usize::from(s.mixer.sends_on_faders.unwrap_or(0))),
            Choice::Scale => Some(s.piano.scale_root.map_or(0, |r| usize::from(r) + 1)),
            Choice::Mode => Some(s.piano.scale_mode),
            Choice::Tool => place(s.tracks.tool),
            Choice::CommandTool => place(s.tracks.tools.command_tool.unwrap_or(TrackTool::Pointer)),
        }
        .unwrap_or(0)
    }

    /// The text the button shows.
    pub(super) fn value(self, session: &Session) -> SharedString {
        let texts = self.texts();
        texts
            .get(self.index(session))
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

/// Puts into the session what was picked in the pop-up of `choice`.
pub(super) fn set(choice: Choice, session: &mut Session, set: Set) {
    let s = &mut session.ui;
    let index = match set {
        Set::Grid => {
            s.tracks.mooring.on = !s.tracks.mooring.on;
            return;
        }
        Set::Division(n) => {
            s.tracks.mooring.division = n;
            return;
        }
        Set::Relative(relative) => {
            s.tracks.mooring.relative = relative;
            return;
        }
        Set::Index(index) => index,
    };
    let tool = || TrackTool::MENU.get(index).copied();
    match choice {
        Choice::Snap | Choice::EditorSnap => {
            if let Some(&snap) = Snap::ALL.get(index) {
                s.tracks.snap = snap;
            }
        }
        Choice::Drag => {
            if let Some(&mode) = DragMode::ALL.get(index) {
                s.tracks.drag_mode = mode;
            }
        }
        Choice::SendsOnFaders => {
            s.mixer.sends_on_faders = u16::try_from(index).ok().filter(|&bus| bus > 0);
        }
        Choice::Scale => {
            s.piano.scale_root = index.checked_sub(1).and_then(|r| u8::try_from(r).ok());
        }
        Choice::Mode => s.piano.scale_mode = index.min(MODES.len() - 1),
        Choice::Tool => {
            if let Some(tool) = tool() {
                s.tracks.tool = tool;
            }
        }
        // The Pointer means Command changes nothing.
        Choice::CommandTool => {
            s.tracks.tools.command_tool = tool().filter(|&t| t != TrackTool::Pointer);
        }
    }
}

/// The icon of a tool.
fn icon_of(tool: TrackTool) -> Icon {
    match tool {
        TrackTool::Pointer => Icon::Pointer,
        TrackTool::Pencil => Icon::Pencil,
        TrackTool::Eraser => Icon::Eraser,
        TrackTool::Text => Icon::TextCursor,
        TrackTool::Scissors => Icon::Scissors,
        TrackTool::Glue => Icon::Glue,
        TrackTool::Solo => Icon::Solo,
        TrackTool::Mute => Icon::Mute,
        TrackTool::Zoom => Icon::Zoom,
        TrackTool::Fade => Icon::Fade,
        TrackTool::AutomationSelect => Icon::AutomationSelect,
        TrackTool::AutomationCurve => Icon::AutomationCurve,
        TrackTool::Marquee => Icon::Marquee,
        TrackTool::Flex => Icon::Flex,
        TrackTool::Gain => Icon::Gain,
        TrackTool::Slide => Icon::Slide,
        TrackTool::Rotate => Icon::Rotate,
    }
}

/// The icon of the tool chosen.
pub(super) fn tool_icon(choice: Choice, session: &Session, fallback: Icon) -> Icon {
    TrackTool::MENU
        .get(choice.index(session))
        .map_or(fallback, |&tool| icon_of(tool))
}

/// The menu of a pop-up button.
pub(super) fn pop_up(choice: Choice, session: &Session) -> Menu<Set> {
    let mut ids = Ids(Vec::new());
    let chosen = choice.index(session);
    let mut entries: Vec<MenuEntry> = choice
        .texts()
        .into_iter()
        .enumerate()
        .map(|(i, text)| {
            let entry = ids.item(text, Set::Index(i)).checked(i == chosen);
            match TrackTool::MENU.get(i) {
                Some(&tool) if matches!(choice, Choice::Tool | Choice::CommandTool) => {
                    entry.icon(icon_of(tool))
                }
                _ => entry,
            }
        })
        .collect();
    // Logic's Snap menu goes on with the grid.
    if choice == Choice::Snap {
        let mooring = &session.ui.tracks.mooring;
        entries.push(MenuEntry::separator());
        entries.push(ids.item(tr("Snap to Grid"), Set::Grid).checked(mooring.on));
        let divisions = DIVISIONS
            .iter()
            .map(|&n| {
                ids.item(division_label(n), Set::Division(n))
                    .checked(n == mooring.division)
            })
            .collect();
        entries.push(MenuEntry::submenu(tr("Division").to_string(), divisions));
        entries.push(MenuEntry::separator());
        for (text, value) in [
            ("Snap Regions to Relative Value", true),
            ("Snap Regions to Absolute Value", false),
        ] {
            let item = ids.item(tr(text).to_string(), Set::Relative(value));
            entries.push(item.checked(mooring.relative == value));
        }
    }
    ids.menu(entries)
}

/// A line of a toolbar menu; its id is the English label.
pub(super) fn line(label: &'static str, on: bool) -> MenuEntry {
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

/// [`studio_menu`] with the key of each entry that has one: `key` names the command.
pub(super) fn studio_menu_keyed<A: Clone>(
    items: Vec<Item<A>>,
    key: impl Fn(&A) -> Option<&'static str>,
) -> Menu<A> {
    let mut menu = studio_menu(items);
    let mac = cfg!(target_os = "macos");
    let actions = menu.actions.clone();
    add_keys(&mut menu.entries, &|id| {
        let action = actions.get(id.parse::<usize>().ok()?)?;
        let shortcut = keys::shortcut_of(key(action)?)?;
        Some(shortcut_text(shortcut, mac).into())
    });
    menu
}

fn add_keys(entries: &mut [MenuEntry], key: &impl Fn(&str) -> Option<SharedString>) {
    for entry in entries {
        match entry {
            MenuEntry::Item(item) => item.shortcut = key(&item.id),
            MenuEntry::Submenu(menu) => {
                let mut inner = menu.entries.to_vec();
                add_keys(&mut inner, key);
                menu.entries = inner.into();
            }
            MenuEntry::Separator | MenuEntry::Label(_) => {}
        }
    }
}

/// Gives the entries of `menu` the patches of colour `colour` names for their actions.
pub(super) fn swatches<A: Clone>(menu: &mut Menu<A>, colour: impl Fn(&A) -> Option<Rgba>) {
    let actions = menu.actions.clone();
    add_swatches(&mut menu.entries, &|id| {
        colour(actions.get(id.parse::<usize>().ok()?)?)
    });
}

fn add_swatches(entries: &mut [MenuEntry], colour: &impl Fn(&str) -> Option<Rgba>) {
    for entry in entries {
        match entry {
            MenuEntry::Item(item) => item.swatch = colour(&item.id),
            MenuEntry::Submenu(menu) => {
                let mut inner = menu.entries.to_vec();
                add_swatches(&mut inner, colour);
                menu.entries = inner.into();
            }
            MenuEntry::Separator | MenuEntry::Label(_) => {}
        }
    }
}

/// A menu the studio lays out, its lines as entries.
pub(super) fn studio_menu<A: Clone>(items: Vec<Item<A>>) -> Menu<A> {
    let mut ids = Ids(Vec::new());
    let entries = ids.studio(items, &|action| action);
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

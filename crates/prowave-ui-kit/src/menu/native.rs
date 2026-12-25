//! The same menus in the system's menu bar (macOS). Choosing an entry dispatches
//! [`MenuCommand`] with its id.

use std::rc::Rc;

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, Menu, MenuItem, SharedString};

use super::MenuEntry;

/// The action of a system menu entry.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = prowave, no_json)]
pub struct MenuCommand {
    pub id: SharedString,
}

/// The action of an entry that cannot be chosen. Nothing handles it, which is how the system
/// menu bar knows to grey the entry out.
#[derive(Clone, Debug, Default, PartialEq, Action)]
#[action(namespace = prowave, no_json)]
pub struct MenuUnavailable;

/// A key context no view has: the bindings are there for the system menu to show and run, and
/// never fire from the window.
const MENU_ONLY: &str = "ProWaveSystemMenu";

fn item(entry: &MenuEntry) -> MenuItem {
    match entry {
        MenuEntry::Separator => MenuItem::separator(),
        MenuEntry::Label(text) => MenuItem::action(text.clone(), MenuUnavailable).disabled(true),
        MenuEntry::Item(entry) if entry.enabled => {
            let id = entry.id.clone();
            MenuItem::action(entry.title.clone(), MenuCommand { id })
                .checked(entry.checked == Some(true))
        }
        MenuEntry::Item(entry) => MenuItem::action(entry.title.clone(), MenuUnavailable)
            .checked(entry.checked == Some(true))
            .disabled(true),
        MenuEntry::Submenu(menu) => MenuItem::submenu(
            Menu::new(menu.title.clone())
                .items(menu.entries.iter().map(item))
                .disabled(!menu.enabled),
        ),
    }
}

/// The menus for `App::set_menus`, one of each title and its entries.
pub fn system_menus(menus: &[(SharedString, Vec<MenuEntry>)]) -> Vec<Menu> {
    menus
        .iter()
        .map(|(title, entries)| Menu::new(title.clone()).items(entries.iter().map(item)))
        .collect()
}

fn accelerators(entries: &[MenuEntry], into: &mut Vec<(SharedString, SharedString)>) {
    for entry in entries {
        match entry {
            MenuEntry::Item(item) => {
                if let Some(keys) = &item.accelerator {
                    into.push((keys.clone(), item.id.clone()));
                }
            }
            MenuEntry::Submenu(menu) => accelerators(&menu.entries, into),
            MenuEntry::Separator | MenuEntry::Label(_) => {}
        }
    }
}

/// Binds the accelerators of these menus, so that the system menu bar shows them. Call it before
/// `App::set_menus`. Keys GPUI cannot read are left out.
pub fn bind_menu_keys(menus: &[(SharedString, Vec<MenuEntry>)], cx: &mut App) {
    let mut keys = Vec::new();
    for (_, entries) in menus {
        accelerators(entries, &mut keys);
    }
    let only = KeyBindingContextPredicate::parse(MENU_ONLY)
        .ok()
        .map(Rc::new);
    let bindings: Vec<KeyBinding> = keys
        .into_iter()
        .filter_map(|(keys, id)| {
            let action = Box::new(MenuCommand { id });
            KeyBinding::load(&keys, action, only.clone(), false, None, cx).ok()
        })
        .collect();
    cx.bind_keys(bindings);
}

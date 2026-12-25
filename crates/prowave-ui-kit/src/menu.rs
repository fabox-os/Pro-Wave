//! Menus as data, drawn the way macOS draws them: pop-up and context menus, pop-up and pull-down
//! buttons, the menu bar, and the same tree handed to the system's menu bar on macOS.
//!
//! A menu is a list of [`MenuEntry`]. Its owner builds it when it is asked for, with the check
//! marks and the greyed entries of that moment, and is told which [`MenuItem::id`] was chosen.
//! The menu itself changes nothing.

pub(crate) mod bar;
pub(crate) mod button;
pub(crate) mod host;
pub(crate) mod native;
mod panel;
pub(crate) mod place;
pub(crate) mod popup;
pub(crate) mod system;

use std::rc::Rc;

use gpui::{Rgba, SharedString};

use crate::Icon;

/// One line of a menu.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuEntry {
    Item(MenuItem),
    Submenu(Submenu),
    Separator,
    /// A heading that cannot be chosen.
    Label(SharedString),
}

/// A line that runs something.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    /// What the owner is told when it is chosen.
    pub id: SharedString,
    pub title: SharedString,
    /// A picture before the title: its menu then has a column for them.
    pub icon: Option<Icon>,
    /// A patch of colour where the picture would be. The system menu bar shows none.
    pub swatch: Option<Rgba>,
    /// The key command as the menu prints it.
    pub shortcut: Option<SharedString>,
    /// The key command the system menu bar shows and runs, in GPUI's spelling ("cmd-z").
    pub accelerator: Option<SharedString>,
    pub enabled: bool,
    /// `Some` for an entry that can carry a check mark: its menu then has a column for them.
    pub checked: Option<bool>,
}

/// A line that opens another menu.
#[derive(Clone, Debug, PartialEq)]
pub struct Submenu {
    pub title: SharedString,
    pub enabled: bool,
    pub entries: Rc<[MenuEntry]>,
}

impl MenuEntry {
    pub fn item(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self::Item(MenuItem {
            id: id.into(),
            title: title.into(),
            icon: None,
            swatch: None,
            shortcut: None,
            accelerator: None,
            enabled: true,
            checked: None,
        })
    }

    /// A submenu, greyed out when nothing in it can be chosen.
    pub fn submenu(title: impl Into<SharedString>, entries: Vec<MenuEntry>) -> Self {
        Self::Submenu(Submenu {
            title: title.into(),
            enabled: entries.iter().any(MenuEntry::selectable),
            entries: entries.into(),
        })
    }

    pub fn separator() -> Self {
        Self::Separator
    }

    pub fn label(text: impl Into<SharedString>) -> Self {
        Self::Label(text.into())
    }

    /// Gives an item a check mark, on or off.
    pub fn checked(mut self, on: bool) -> Self {
        if let Self::Item(item) = &mut self {
            item.checked = Some(on);
        }
        self
    }

    pub fn enabled(mut self, on: bool) -> Self {
        match &mut self {
            Self::Item(item) => item.enabled = on,
            Self::Submenu(menu) => menu.enabled = on,
            Self::Separator | Self::Label(_) => {}
        }
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        if let Self::Item(item) = &mut self {
            item.icon = Some(icon);
        }
        self
    }

    pub fn swatch(mut self, colour: Rgba) -> Self {
        if let Self::Item(item) = &mut self {
            item.swatch = Some(colour);
        }
        self
    }

    pub fn shortcut(mut self, text: impl Into<SharedString>) -> Self {
        if let Self::Item(item) = &mut self {
            item.shortcut = Some(text.into());
        }
        self
    }

    pub fn accelerator(mut self, keys: impl Into<SharedString>) -> Self {
        if let Self::Item(item) = &mut self {
            item.accelerator = Some(keys.into());
        }
        self
    }

    /// Its text, unless it is a separator.
    pub fn title(&self) -> Option<&SharedString> {
        match self {
            Self::Item(item) => Some(&item.title),
            Self::Submenu(menu) => Some(&menu.title),
            Self::Label(text) => Some(text),
            Self::Separator => None,
        }
    }

    /// Whether the pointer and the keys can rest on it.
    pub fn selectable(&self) -> bool {
        match self {
            Self::Item(item) => item.enabled,
            Self::Submenu(menu) => menu.enabled,
            Self::Separator | Self::Label(_) => false,
        }
    }
}

/// The selectable entry `step` places after `from` (before it, if negative), without going round
/// the ends. From nowhere, the first or the last one.
pub(crate) fn step(entries: &[MenuEntry], from: Option<usize>, step: isize) -> Option<usize> {
    let selectable: Vec<usize> = (0..entries.len())
        .filter(|&i| entries[i].selectable())
        .collect();
    let last = selectable.len().checked_sub(1)?;
    let at = match from {
        None if step >= 0 => 0,
        None => last,
        Some(from) => {
            let after = selectable.partition_point(|&i| i < from);
            let here = selectable.get(after) == Some(&from);
            // Between two entries, one step forward reaches the one after.
            let base = after as isize - isize::from(!here && step > 0);
            (base + step).clamp(0, last as isize) as usize
        }
    };
    Some(selectable[at])
}

/// Type-ahead: the entry whose title starts with `typed`, whatever the case. A key typed again
/// and again goes round the titles that start with it.
pub(crate) fn typed_match(
    entries: &[MenuEntry],
    from: Option<usize>,
    typed: &str,
) -> Option<usize> {
    let wanted = typed.to_lowercase();
    let starts = |i: &usize, prefix: &str| {
        entries[*i].selectable()
            && entries[*i]
                .title()
                .is_some_and(|t| t.to_lowercase().starts_with(prefix))
    };
    if let Some(i) = (0..entries.len()).find(|i| starts(i, &wanted)) {
        return Some(i);
    }
    let first = wanted.chars().next()?;
    if wanted.chars().any(|c| c != first) {
        return None;
    }
    let key = first.to_string();
    let after = from.map_or(0, |i| i + 1);
    (after..entries.len())
        .chain(0..after.min(entries.len()))
        .find(|i| starts(i, &key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> Vec<MenuEntry> {
        vec![
            MenuEntry::item("a", "Save"),
            MenuEntry::separator(),
            MenuEntry::item("b", "Save As…").enabled(false),
            MenuEntry::item("c", "Share"),
            MenuEntry::label("Recent"),
            MenuEntry::submenu("Show", vec![MenuEntry::item("d", "Grid")]),
            MenuEntry::submenu("Empty", vec![MenuEntry::item("e", "No").enabled(false)]),
        ]
    }

    #[test]
    fn steps_skip_what_cannot_be_chosen_and_stop_at_the_ends() {
        let m = menu();
        assert_eq!(step(&m, None, 1), Some(0));
        assert_eq!(step(&m, None, -1), Some(5));
        assert_eq!(step(&m, Some(0), 1), Some(3));
        assert_eq!(step(&m, Some(3), 1), Some(5));
        assert_eq!(step(&m, Some(5), 1), Some(5));
        assert_eq!(step(&m, Some(0), -1), Some(0));
        assert_eq!(step(&m, Some(5), -1), Some(3));
        // From a row the pointer left on a greyed entry.
        assert_eq!(step(&m, Some(2), 1), Some(3));
        assert_eq!(step(&m, Some(2), -1), Some(0));
        assert_eq!(step(&m, Some(0), 100), Some(5));
        assert_eq!(step(&[MenuEntry::separator()], None, 1), None);
    }

    #[test]
    fn a_submenu_with_nothing_to_choose_is_greyed() {
        assert!(menu()[5].selectable());
        assert!(!menu()[6].selectable());
    }

    #[test]
    fn typing_goes_to_the_title_that_starts_so() {
        let m = menu();
        assert_eq!(typed_match(&m, None, "s"), Some(0));
        assert_eq!(typed_match(&m, Some(0), "sh"), Some(3));
        assert_eq!(typed_match(&m, Some(3), "sho"), Some(5));
        assert_eq!(typed_match(&m, None, "save a"), None, "greyed");
        assert_eq!(typed_match(&m, Some(0), "ss"), Some(3));
        assert_eq!(typed_match(&m, Some(5), "ss"), Some(0));
        assert_eq!(typed_match(&m, None, "zz"), None);
    }
}

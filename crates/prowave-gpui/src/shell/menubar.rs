//! The program's menus, built from `prowave-studio`'s menu tables and read from the session:
//! the same titles, order, key commands, check marks, greyed entries and translations as the
//! egui app.

use gpui::SharedString;
use prowave_document::i18n::tr;
use prowave_studio::keys::{self, Key, Shortcut};
use prowave_studio::menus::{checked, enabled, is_checkable, submenu, MENUS};
use prowave_studio::session::Session;
use prowave_ui_kit::MenuEntry;

/// The id of the entry that ends the program: Quit in the macOS application menu, and the
/// close button the menu bar draws.
pub const QUIT: &str = "app:quit";
/// The other entries of the macOS application menu.
pub(super) const ABOUT_APPLICATION: &str = "app:about";
pub(super) const HIDE: &str = "app:hide";
pub(super) const HIDE_OTHERS: &str = "app:hide-others";
pub(super) const SHOW_ALL: &str = "app:show-all";
/// On macOS this entry is in the application menu, not in Help.
const ABOUT: &str = "About Pro Wave";

/// A menu of the bar: its title and its entries.
pub type Menu = (SharedString, Vec<MenuEntry>);

/// The titles of the menu bar, translated.
pub(super) fn titles() -> Vec<SharedString> {
    MENUS.iter().map(|(title, _)| text(title)).collect()
}

/// The entries of the menu at `index` of the bar.
pub(super) fn entries(session: &Session, index: usize) -> Vec<MenuEntry> {
    let labels = MENUS.get(index).map_or(&[][..], |(_, labels)| labels);
    labels.iter().map(|label| entry(session, label)).collect()
}

/// Every menu with its title.
pub(super) fn tree(session: &Session) -> Vec<Menu> {
    titles()
        .into_iter()
        .enumerate()
        .map(|(i, title)| (title, entries(session, i)))
        .collect()
}

/// The menus of the system menu bar on macOS: the application menu first, which holds About,
/// Hide and Quit there.
pub(super) fn system_tree(session: &Session) -> Vec<Menu> {
    let application = vec![
        MenuEntry::item(ABOUT_APPLICATION, text(ABOUT)),
        MenuEntry::separator(),
        MenuEntry::item(HIDE, text("Hide Pro Wave")).accelerator("cmd-h"),
        MenuEntry::item(HIDE_OTHERS, text("Hide Others")).accelerator("cmd-alt-h"),
        MenuEntry::item(SHOW_ALL, text("Show All")),
        MenuEntry::separator(),
        MenuEntry::item(QUIT, text("Quit Pro Wave")).accelerator("cmd-q"),
    ];
    let mut menus = vec![("Pro Wave".into(), application)];
    menus.extend(tree(session).into_iter().map(|(title, mut entries)| {
        entries.retain(|e| !matches!(e, MenuEntry::Item(item) if item.id == ABOUT));
        while entries.last() == Some(&MenuEntry::Separator) {
            entries.pop();
        }
        (title, entries)
    }));
    let learning = session.ui.key_commands.is_learning();
    for (_, entries) in &mut menus {
        system_keys(entries, learning);
    }
    menus
}

/// The keys of the entries macOS has of its own, and none at all while Key Commands waits for
/// a key: the menu bar must not take it.
fn system_keys(entries: &mut [MenuEntry], learning: bool) {
    for entry in entries {
        match entry {
            MenuEntry::Item(item) => {
                if item.id == "Minimize" {
                    item.accelerator = Some("cmd-m".into());
                } else if item.id == "Enter Full Screen" {
                    item.accelerator = Some("cmd-ctrl-f".into());
                }
                if learning {
                    item.accelerator = None;
                }
            }
            MenuEntry::Submenu(menu) => {
                let mut below = menu.entries.to_vec();
                system_keys(&mut below, learning);
                menu.entries = below.into();
            }
            MenuEntry::Separator | MenuEntry::Label(_) => {}
        }
    }
}

fn entry(session: &Session, label: &'static str) -> MenuEntry {
    let (p, s) = (&session.project, &session.ui);
    if label == "-" {
        return MenuEntry::separator();
    }
    if label == "Open Recent" {
        return recent(session);
    }
    if let Some(labels) = submenu(label) {
        let mut entries: Vec<MenuEntry> = labels.iter().map(|l| entry(session, l)).collect();
        // As in Logic, the Alternatives submenu ends with the alternatives themselves.
        let any = entries.iter().any(MenuEntry::selectable);
        if labels.contains(&"New Alternative…") {
            alternatives(session, &mut entries);
        }
        return MenuEntry::submenu(text(label), entries).enabled(any);
    }
    let mut entry = MenuEntry::item(label, text(label)).enabled(enabled(label, p, s));
    if is_checkable(label) {
        entry = entry.checked(checked(label, p, s));
    }
    if let Some(shortcut) = keys::shortcut_of(label) {
        entry = entry.shortcut(shortcut_text(shortcut, cfg!(target_os = "macos")));
        if let Some(keys) = accelerator(shortcut) {
            entry = entry.accelerator(keys);
        }
    }
    entry
}

fn alternatives(session: &Session, entries: &mut Vec<MenuEntry>) {
    let alternatives = &session.project.alternatives;
    let names = alternatives.names();
    if names.is_empty() {
        return;
    }
    let current = alternatives.current();
    let can_switch = prowave_studio::alternatives_ui::can_switch(&session.project, &session.ui);
    entries.push(MenuEntry::separator());
    entries.extend(names.into_iter().enumerate().map(|(i, name)| {
        MenuEntry::item(format!("alternative:{i}"), name)
            .enabled(can_switch)
            .checked(i == current)
    }));
}

/// The remembered projects, then Clear Menu.
fn recent(session: &Session) -> MenuEntry {
    let paths = session.ui.recent.paths();
    let mut entries: Vec<MenuEntry> = paths
        .iter()
        .enumerate()
        .map(|(i, path)| {
            let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("?");
            let folder = path.parent().and_then(|d| d.file_name()?.to_str());
            // So that equal names in different folders can be told apart.
            let title = folder.map_or_else(|| name.into(), |f| format!("{name}  ({f})"));
            MenuEntry::item(format!("recent:{i}"), title)
        })
        .collect();
    if !entries.is_empty() {
        entries.push(MenuEntry::separator());
    }
    entries.push(MenuEntry::item("recent:clear", text("Clear Menu")).enabled(!paths.is_empty()));
    MenuEntry::submenu(text("Open Recent"), entries).enabled(true)
}

fn text(label: &str) -> SharedString {
    SharedString::from(tr(label).to_string())
}

/// A key command as the menus print it, spelled as egui spells it in the current app.
pub(super) fn shortcut_text(shortcut: Shortcut, mac: bool) -> String {
    let Shortcut { modifiers: m, key } = shortcut;
    let command = m.command || m.mac_cmd;
    let held = if mac {
        [(m.ctrl, "⌃"), (m.shift, "⇧"), (m.alt, "⌥"), (command, "⌘")]
    } else {
        [
            (m.ctrl || m.command, "Ctrl+"),
            (m.alt, "Alt+"),
            (m.shift, "Shift+"),
            (false, ""),
        ]
    };
    let mut text: String = held.iter().filter(|(on, _)| *on).map(|(_, s)| *s).collect();
    text.push_str(match key {
        Key::ArrowDown => "↓",
        Key::ArrowLeft => "←",
        Key::ArrowRight => "→",
        Key::ArrowUp => "↑",
        Key::Colon => ":",
        Key::Comma => ",",
        Key::Minus => "−",
        Key::Period => ".",
        Key::Plus => "+",
        Key::Equals => "=",
        Key::Semicolon => ";",
        Key::Backslash => "\\",
        Key::Slash => "/",
        Key::Pipe => "|",
        Key::Questionmark => "?",
        Key::Exclamationmark => "!",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::OpenCurlyBracket => "{",
        Key::CloseCurlyBracket => "}",
        Key::Backtick => "`",
        Key::Quote => "'",
        other => other.name(),
    });
    text
}

/// The key the macOS menu bar runs, in GPUI's spelling. Only keys held with Command: a bare
/// letter would take what is typed into a text field.
pub(super) fn accelerator(shortcut: Shortcut) -> Option<String> {
    let Shortcut { modifiers: m, key } = shortcut;
    if !(m.command || m.mac_cmd) {
        return None;
    }
    let name = match key {
        Key::ArrowDown => "down",
        Key::ArrowLeft => "left",
        Key::ArrowRight => "right",
        Key::ArrowUp => "up",
        Key::Minus => "-",
        Key::Equals => "=",
        Key::Plus => "+",
        Key::Comma => ",",
        Key::Period => ".",
        Key::Semicolon => ";",
        Key::Slash => "/",
        Key::Backslash => "\\",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::Backtick => "`",
        Key::Quote => "'",
        Key::Delete => "delete",
        Key::Backspace => "backspace",
        Key::Enter => "enter",
        Key::Escape => "escape",
        Key::Space => "space",
        Key::Tab => "tab",
        Key::Home => "home",
        Key::End => "end",
        Key::PageUp => "pageup",
        Key::PageDown => "pagedown",
        // Letters, digits and F keys are their names.
        other => {
            return Some(format!(
                "{}{}",
                held(m.ctrl, m.alt, m.shift),
                other.name().to_lowercase()
            ))
        }
    };
    Some(held(m.ctrl, m.alt, m.shift) + name)
}

fn held(ctrl: bool, alt: bool, shift: bool) -> String {
    let mut held = String::from("cmd-");
    for (on, name) in [(ctrl, "ctrl-"), (alt, "alt-"), (shift, "shift-")] {
        if on {
            held.push_str(name);
        }
    }
    held
}

#[cfg(test)]
mod tests {
    use super::*;
    use prowave_studio::keys::Modifiers;

    #[test]
    fn key_commands_read_as_in_the_egui_app() {
        let redo = Shortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        assert_eq!(shortcut_text(redo, false), "Ctrl+Shift+Z");
        assert_eq!(shortcut_text(redo, true), "⇧⌘Z");
        let bare = Shortcut::new(Modifiers::NONE, Key::X);
        assert_eq!(shortcut_text(bare, false), "X");
        let smaller = Shortcut::new(Modifiers::COMMAND, Key::Minus);
        assert_eq!(shortcut_text(smaller, false), "Ctrl+−");
    }

    #[test]
    fn only_command_keys_are_given_to_the_system_menu_bar_and_gpui_reads_them() {
        let redo = Shortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        assert_eq!(accelerator(redo).as_deref(), Some("cmd-shift-z"));
        assert_eq!(accelerator(Shortcut::new(Modifiers::NONE, Key::X)), None);
        for key in Key::ALL {
            let Some(keys) = accelerator(Shortcut::new(Modifiers::COMMAND, *key)) else {
                continue;
            };
            let parsed = gpui::Keystroke::parse_with_os(&keys, gpui::OperatingSystem::Mac);
            assert!(parsed.is_ok(), "{keys}");
        }
    }
}

//! The program's menus, built from `prowave-studio`'s menu tables: the same titles, order, key
//! commands, check marks, greyed entries and translations as the egui app. Choosing an entry
//! only reports it until lot S runs the commands on the session.
//!
//! In the shell, only this file and `choices.rs` read `prowave-studio`.

use gpui::SharedString;
use prowave_document::i18n::tr;
use prowave_document::model::{Project, TrackKind};
use prowave_studio::keys::{self, Key, Shortcut};
use prowave_studio::menus::{checked, enabled, is_checkable, submenu, MENUS};
use prowave_studio::{Bottom, ViewState};
use prowave_ui_kit::MenuEntry;

use super::demo::Demo;
use super::Pane;

/// The id of the entry of the macOS application menu that ends the program.
pub(super) const QUIT: &str = "app:quit";
/// On macOS this entry is in the application menu, not in Help.
const ABOUT: &str = "About Pro Wave";

/// What the menus are read from: a new project and the windows' state, standing in for the
/// session.
pub struct MenuModel {
    project: Project,
    view: ViewState,
}

impl MenuModel {
    pub(super) fn new() -> Self {
        // The shell's one track is an audio track.
        let mut project = Project::empty();
        if let Some(track) = project.tracks.first_mut() {
            track.name = "Audio 1".into();
            track.kind = TrackKind::Audio;
        }
        Self {
            project,
            view: ViewState::new(),
        }
    }

    /// Takes over what the shell shows, so that the check marks follow it.
    pub(super) fn follow(&mut self, demo: &Demo) {
        let view = &mut self.view;
        view.show_mixer = demo.pane == Pane::Mixer;
        view.bottom = match demo.pane {
            Pane::Mixer => Bottom::Mixer,
            Pane::Editor => Bottom::PianoRoll,
        };
        view.show_inspector = demo.inspector;
        view.show_library = demo.is_lit("library");
        view.show_quick_help = demo.is_lit("quick help");
        view.show_toolbar = demo.is_lit("toolbar");
        view.show_notes = demo.is_lit("note-pad");
        view.show_lists = demo.is_lit("lists");
    }

    /// The titles of the menu bar, translated.
    pub fn titles(&self) -> Vec<SharedString> {
        MENUS.iter().map(|(title, _)| text(title)).collect()
    }

    /// The entries of the menu at `index` of the bar.
    pub fn entries(&self, index: usize) -> Vec<MenuEntry> {
        let labels = MENUS.get(index).map_or(&[][..], |(_, labels)| labels);
        labels.iter().map(|label| self.entry(label)).collect()
    }

    /// Every menu with its title.
    pub fn tree(&self) -> Vec<(SharedString, Vec<MenuEntry>)> {
        self.titles()
            .into_iter()
            .enumerate()
            .map(|(i, title)| (title, self.entries(i)))
            .collect()
    }

    /// The menus of the system menu bar on macOS: the application menu first, which holds
    /// About and Quit there.
    pub(super) fn system_tree(&self) -> Vec<(SharedString, Vec<MenuEntry>)> {
        let application = vec![
            MenuEntry::item(ABOUT, text(ABOUT)),
            MenuEntry::separator(),
            MenuEntry::item(QUIT, text("Quit Pro Wave")).accelerator("cmd-q"),
        ];
        let mut tree = vec![("Pro Wave".into(), application)];
        tree.extend(self.tree().into_iter().map(|(title, mut entries)| {
            entries.retain(|e| !matches!(e, MenuEntry::Item(item) if item.id == ABOUT));
            while entries.last() == Some(&MenuEntry::Separator) {
                entries.pop();
            }
            (title, entries)
        }));
        tree
    }

    fn entry(&self, label: &'static str) -> MenuEntry {
        if label == "-" {
            return MenuEntry::separator();
        }
        if label == "Open Recent" {
            return self.recent();
        }
        if let Some(labels) = submenu(label) {
            let mut entries: Vec<MenuEntry> = labels.iter().map(|l| self.entry(l)).collect();
            // As in Logic, the Alternatives submenu ends with the alternatives themselves.
            let any = entries.iter().any(MenuEntry::selectable);
            if labels.contains(&"New Alternative…") {
                self.alternatives(&mut entries);
            }
            return MenuEntry::submenu(text(label), entries).enabled(any);
        }
        let mut entry =
            MenuEntry::item(label, text(label)).enabled(enabled(label, &self.project, &self.view));
        if is_checkable(label) {
            entry = entry.checked(checked(label, &self.project, &self.view));
        }
        if let Some(shortcut) = keys::shortcut_of(label) {
            entry = entry.shortcut(shortcut_text(shortcut, cfg!(target_os = "macos")));
            if let Some(keys) = accelerator(shortcut) {
                entry = entry.accelerator(keys);
            }
        }
        entry
    }

    fn alternatives(&self, entries: &mut Vec<MenuEntry>) {
        let names = self.project.alternatives.names();
        if names.is_empty() {
            return;
        }
        let current = self.project.alternatives.current();
        let can_switch = prowave_studio::alternatives_ui::can_switch(&self.project, &self.view);
        entries.push(MenuEntry::separator());
        entries.extend(names.into_iter().enumerate().map(|(i, name)| {
            MenuEntry::item(format!("alternative:{i}"), name)
                .enabled(can_switch)
                .checked(i == current)
        }));
    }

    /// The remembered projects, then Clear Menu.
    fn recent(&self) -> MenuEntry {
        let paths = self.view.recent.paths();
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
        entries
            .push(MenuEntry::item("recent:clear", text("Clear Menu")).enabled(!paths.is_empty()));
        MenuEntry::submenu(text("Open Recent"), entries).enabled(true)
    }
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

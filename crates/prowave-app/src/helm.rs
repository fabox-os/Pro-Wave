//! Helm, key commands (Help > Logic-style Key Commands…).
//!
//! A table of Logic's default key commands for the menu entries this app has. Each key runs a
//! menu entry (`menus::apply`), so a key and the menu do the same thing, and the menus print the
//! key beside the entry. **Help > Logic-style Key Commands…** opens a window that lists every
//! menu entry that has a key, searchable.
//!
//! A key is matched with exactly its modifiers: Shift-D (Deselect All) is not D (Show List
//! Editors). No key runs while a text field has the keyboard, while a dialog is open or while
//! Musical Typing is open (its keys are notes). The region keys wait while the Piano Roll has
//! the keyboard, which has keys of its own for notes.
use crate::i18n::tr;
use crate::model::Project;
use crate::UiState;
use egui::{Key, KeyboardShortcut, Modifiers};

/// Where a key command works.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Scope {
    /// Wherever the keyboard is not taken by a text field.
    Anywhere,
    /// The Tracks area's regions: not while the Piano Roll has the keyboard.
    Regions,
}

const fn plain() -> Modifiers {
    Modifiers::NONE
}

const fn shift() -> Modifiers {
    Modifiers::SHIFT
}

const fn alt() -> Modifiers {
    Modifiers::ALT
}

const fn command() -> Modifiers {
    Modifiers::COMMAND
}

/// Every key command: the menu entry it runs, its key and where it works.
const COMMANDS: &[(&str, Modifiers, Key, Scope)] = &[
    ("Go to Beginning", plain(), Key::Enter, Scope::Anywhere),
    ("Go to Position…", plain(), Key::Slash, Scope::Anywhere),
    ("Create Marker", alt(), Key::Quote, Scope::Anywhere),
    ("Go to Next Marker", alt(), Key::Period, Scope::Anywhere),
    ("Go to Previous Marker", alt(), Key::Comma, Scope::Anywhere),
    ("Deselect All", shift(), Key::D, Scope::Regions),
    ("Split at Playhead", command(), Key::T, Scope::Regions),
    ("Join", command(), Key::J, Scope::Regions),
    ("Delete Track", command(), Key::Backspace, Scope::Regions),
    ("Show Colors", alt(), Key::C, Scope::Regions),
];

/// The key of a menu entry, if it has one here.
pub(crate) fn shortcut_of(label: &str) -> Option<KeyboardShortcut> {
    COMMANDS
        .iter()
        .find(|(l, ..)| *l == label)
        .map(|&(_, m, k, _)| KeyboardShortcut::new(m, k))
}

/// How many modifier keys a command holds: the commands with more are looked at first, so a
/// key with Shift is not taken for the same key without it.
fn weight(m: Modifiers) -> u8 {
    u8::from(m.shift) + u8::from(m.alt) + u8::from(m.ctrl) + u8::from(m.command)
}

/// Takes this frame's key commands out of the input and runs them. Called after the panels.
pub fn handle(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if ctx.egui_wants_keyboard_input()
        || s.typing.open
        || s.chooser.is_some()
        || s.track_dialog.is_some()
        || s.settings_tab.is_some()
    {
        return;
    }
    let mut order: Vec<usize> = (0..COMMANDS.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(weight(COMMANDS[i].1)));
    for i in order {
        let (label, modifiers, key, scope) = COMMANDS[i];
        if scope == Scope::Regions && s.piano_focus {
            continue;
        }
        if ctx.input_mut(|input| input.consume_shortcut(&KeyboardShortcut::new(modifiers, key)))
            && crate::menus::enabled(label, p, s)
        {
            crate::menus::apply(label, p, s);
        }
    }
}

/// Help > Logic-style Key Commands…
pub fn toggle(s: &mut UiState) {
    s.show_key_commands = !s.show_key_commands;
}

/// Once per frame: draws the window while it is open.
pub fn show(ctx: &egui::Context, s: &mut UiState) {
    if !s.show_key_commands {
        return;
    }
    let mut open = true;
    let mut search = ctx
        .data(|d| d.get_temp::<String>(search_id()))
        .unwrap_or_default();
    egui::Window::new(tr("Logic-style Key Commands…"))
        .id(egui::Id::unique("helm_window"))
        .open(&mut open)
        .default_width(420.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Search"));
                ui.text_edit_singleline(&mut search);
            });
            ui.separator();
            let needle = search.trim().to_lowercase();
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    egui::Grid::new("helm-keys")
                        .num_columns(2)
                        .spacing([24.0, 4.0])
                        .striped(true)
                        .show(ui, |ui| {
                            for (label, key) in listed(ctx) {
                                let name = tr(label);
                                if !needle.is_empty()
                                    && !name.to_lowercase().contains(&needle)
                                    && !key.to_lowercase().contains(&needle)
                                {
                                    continue;
                                }
                                ui.label(name);
                                ui.monospace(key);
                                ui.end_row();
                            }
                        });
                });
        });
    ctx.data_mut(|d| d.insert_temp(search_id(), search));
    if !open {
        s.show_key_commands = false;
    }
}

fn search_id() -> egui::Id {
    egui::Id::unique("helm_search")
}

/// Every menu entry that has a key, with the key as the menus print it.
fn listed(ctx: &egui::Context) -> Vec<(&'static str, String)> {
    crate::menus::all_entries()
        .into_iter()
        .filter_map(|label| {
            crate::menus::shortcut_of(label).map(|k| (label, ctx.format_shortcut(&k)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_runs_an_entry_the_menus_have_and_no_two_share_a_key() {
        let entries = crate::menus::all_entries();
        for (i, (label, m, k, _)) in COMMANDS.iter().enumerate() {
            assert!(entries.contains(label), "{label} is not a menu entry");
            for (other, om, ok, _) in &COMMANDS[i + 1..] {
                assert!(
                    !(k == ok && m == om),
                    "{label} and {other} have the same key"
                );
            }
        }
    }

    #[test]
    fn the_menus_print_the_keys_and_keep_the_ones_they_had() {
        // A command of the table has its key in the menus; an older one is unchanged.
        let split = crate::menus::shortcut_of("Split at Playhead").unwrap();
        assert_eq!(split, KeyboardShortcut::new(Modifiers::COMMAND, Key::T));
        let undo = crate::menus::shortcut_of("Undo").unwrap();
        assert_eq!(undo, KeyboardShortcut::new(Modifiers::COMMAND, Key::Z));
        assert!(crate::menus::shortcut_of("Bounce and Join").is_none());
    }

    #[test]
    fn the_table_does_not_take_a_key_the_menus_already_use() {
        // Every key the menus had before the table: none of the commands' keys is one of them.
        for label in crate::menus::all_entries() {
            if COMMANDS.iter().any(|(l, ..)| *l == label) {
                continue;
            }
            if let Some(k) = crate::menus::shortcut_of(label) {
                assert!(
                    !COMMANDS
                        .iter()
                        .any(|&(_, m, key, _)| m == k.modifiers && key == k.logical_key),
                    "{label} already has the key of a command"
                );
            }
        }
    }

    #[test]
    fn the_more_modified_key_is_looked_at_first() {
        assert!(weight(Modifiers::SHIFT | Modifiers::COMMAND) > weight(Modifiers::COMMAND));
        assert_eq!(weight(Modifiers::NONE), 0);
    }

    #[test]
    fn the_listing_holds_every_entry_with_a_key() {
        let ctx = egui::Context::default();
        // format_shortcut draws the macOS Command symbol from a font set, which only
        // exists after the first frame (it panics before that on macOS).
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.label("prime fonts");
        });
        out.textures_delta.clear();
        let listed = listed(&ctx);
        assert!(listed.iter().any(|(l, _)| *l == "Join"));
        assert!(listed.iter().any(|(l, _)| *l == "Undo"));
        assert!(listed.iter().all(|(_, k)| !k.is_empty()));
    }
}

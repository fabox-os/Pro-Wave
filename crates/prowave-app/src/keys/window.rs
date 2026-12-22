//! The Key Commands window: search the commands, give them keys (press to learn), clear and
//! reset them, resolve conflicts, and save, load, import and export presets.
use super::cmds::memory::Memory;
use super::command::{commands, find, Command};
use super::dispatch::key_of;
use super::keymap::{self, Keymap, DEFAULT_PRESET, NO_SINGLE_KEYS};
use super::layouts::{AZERTY, QWERTZ};
use crate::i18n::{tr, trf};
use crate::UiState;
use egui::{Context, Event, Key, KeyboardShortcut, Modifiers};
use std::path::PathBuf;

const BUILTINS: [&str; 4] = [DEFAULT_PRESET, NO_SINGLE_KEYS, AZERTY, QWERTZ];

#[derive(Default)]
pub struct WindowState {
    pub open: bool,
    search: String,
    /// The command waiting for a key, and whether the key is added to those it has.
    learning: Option<(&'static str, bool)>,
    /// A key other commands have: the command, the key, and whether to add it.
    pending: Option<(&'static str, KeyboardShortcut, bool)>,
    preset_name: String,
    message: Option<String>,
    /// Where settings and presets are kept, instead of the config folder (tests).
    pub dir: Option<PathBuf>,
    pub(crate) memory: Memory,
}

impl WindowState {
    pub fn is_learning(&self) -> bool {
        self.learning.is_some()
    }

    /// Waits for the next key for command `id`, as its Learn button does.
    #[cfg(test)]
    pub fn learn_next(&mut self, id: &str) {
        self.learning = find(id).map(|c| (c.id, false));
    }

    fn dir(&self) -> Option<PathBuf> {
        self.dir.clone().or_else(keymap::default_dir)
    }

    /// Puts `map` in use and saves it.
    fn apply(&mut self, map: Keymap) {
        if let Some(dir) = self.dir() {
            if let Err(e) = map.write(&keymap::settings_file(&dir)) {
                self.message = Some(trf("Cannot save the key commands: {}", &[&e]));
            }
        }
        keymap::set_current(map);
    }

    fn edit(&mut self, change: impl FnOnce(&mut Keymap)) {
        let mut map = keymap::with(Keymap::clone);
        change(&mut map);
        self.apply(map);
    }

    /// Gives the command the key pressed, asking first when another command has it.
    fn learn(&mut self, id: &'static str, key: KeyboardShortcut, add: bool) {
        let Some(c) = find(id) else { return };
        if keymap::with(|m| m.users(&key, c)).is_empty() {
            self.edit(|m| m.assign(c, key, add));
        } else {
            self.pending = Some((id, key, add));
        }
    }
}

/// While a command waits for its key: takes the keys of this frame before anything else sees
/// them. Called before the panels.
pub fn capture(ctx: &Context, s: &mut UiState) {
    let Some((id, add)) = s.key_commands.learning else {
        return;
    };
    if !s.key_commands.open {
        s.key_commands.learning = None;
        return;
    }
    let pressed = ctx.input_mut(|i| {
        let held = i.modifiers;
        let pressed = i
            .events
            .iter()
            .filter_map(|e| key_of(e, held))
            .find(|(_, _, repeat)| !repeat);
        i.events.retain(|e| {
            !matches!(e, Event::Text(_) | Event::Key { .. }) && key_of(e, held).is_none()
        });
        pressed
    });
    let Some((key, modifiers, _)) = pressed else {
        return;
    };
    s.key_commands.learning = None;
    let modifiers = keymap::pressed(modifiers);
    if key == Key::Escape && modifiers == Modifiers::NONE {
        return;
    }
    s.key_commands
        .learn(id, KeyboardShortcut::new(modifiers, key), add);
}

/// The name a command is listed under, with the submenu a menu entry is in.
fn name_of(c: &Command) -> String {
    match c.submenu {
        Some(parent) => format!("{} › {}", tr(parent), c.name()),
        None => c.name(),
    }
}

fn keys_text(ctx: &Context, map: &Keymap, c: &Command) -> String {
    map.keys(c)
        .iter()
        .map(|k| ctx.format_shortcut(k))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The sections and, in each, the commands whose name, section or key holds `needle`.
fn listed(ctx: &Context, map: &Keymap, needle: &str) -> Vec<(&'static str, Vec<&'static Command>)> {
    // The menus, then the other sections in the order their commands are made.
    let groups = crate::menus::MENUS
        .iter()
        .map(|(title, _)| *title)
        .chain(commands().iter().map(|c| c.group));
    let needle = needle.trim().to_lowercase();
    let mut out: Vec<(&'static str, Vec<&'static Command>)> = Vec::new();
    for group in groups {
        if out.iter().any(|(g, _)| *g == group) {
            continue;
        }
        let found: Vec<&'static Command> = commands()
            .iter()
            .filter(|c| c.group == group)
            .filter(|c| {
                needle.is_empty()
                    || name_of(c).to_lowercase().contains(&needle)
                    || tr(group).to_lowercase().contains(&needle)
                    || keys_text(ctx, map, c).to_lowercase().contains(&needle)
                    || map
                        .keys(c)
                        .iter()
                        .any(|k| keymap::to_text(k).to_lowercase() == needle)
            })
            .collect();
        if !found.is_empty() {
            out.push((group, found));
        }
    }
    out
}

fn preset_label(name: &str) -> String {
    if BUILTINS.contains(&name) {
        match name {
            DEFAULT_PRESET => tr("Default"),
            NO_SINGLE_KEYS => tr("No Single-Letter Keys"),
            AZERTY => tr("French (AZERTY)"),
            _ => tr("German (QWERTZ)"),
        }
        .to_string()
    } else if name.is_empty() {
        tr("Default").to_string()
    } else {
        name.to_string()
    }
}

fn presets_row(ui: &mut egui::Ui, st: &mut WindowState, map: &Keymap) {
    let dir = st.dir();
    let user = dir.as_deref().map(keymap::user_presets).unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Preset"));
        let mut chosen = None;
        egui::ComboBox::from_id_salt("key-preset")
            .selected_text(preset_label(&map.preset))
            .show_ui(ui, |ui| {
                for name in BUILTINS
                    .iter()
                    .copied()
                    .chain(user.iter().map(String::as_str))
                {
                    if ui
                        .selectable_label(map.preset == name, preset_label(name))
                        .clicked()
                    {
                        chosen = Some(name.to_string());
                    }
                }
            });
        if let Some(name) = chosen {
            let loaded = Keymap::builtin(&name).map(Ok).or_else(|| {
                dir.as_deref()
                    .map(|d| Keymap::read(&keymap::preset_file(d, &name)))
            });
            match loaded {
                Some(Ok(mut loaded)) => {
                    loaded.preset = name;
                    st.apply(loaded);
                }
                Some(Err(e)) => st.message = Some(trf("Cannot open the preset: {}", &[&e])),
                None => {}
            }
        }
        ui.add(
            egui::TextEdit::singleline(&mut st.preset_name)
                .hint_text(tr("Name"))
                .desired_width(130.0),
        );
        let name =
            crate::prompts::valid_name(&st.preset_name).filter(|n| !BUILTINS.contains(&n.as_str()));
        if ui
            .add_enabled(name.is_some(), egui::Button::new(tr("Save as Preset")))
            .clicked()
        {
            if let (Some(name), Some(dir)) = (name, dir.as_deref()) {
                let mut saved = map.clone();
                saved.preset.clone_from(&name);
                match saved.write(&keymap::preset_file(dir, &name)) {
                    Ok(()) => st.apply(saved),
                    Err(e) => st.message = Some(trf("Cannot save the key commands: {}", &[&e])),
                }
            }
        }
        let own = user.contains(&map.preset);
        if ui
            .add_enabled(own, egui::Button::new(tr("Delete Preset")))
            .clicked()
        {
            if let Some(dir) = dir.as_deref() {
                let file = keymap::preset_file(dir, &map.preset);
                if let Err(e) = std::fs::remove_file(file) {
                    st.message = Some(trf("Cannot delete the preset: {}", &[&e.to_string()]));
                } else {
                    let mut kept = map.clone();
                    kept.preset = String::new();
                    st.apply(kept);
                }
            }
        }
        if ui.button(tr("Import…")).clicked() {
            import(st);
        }
        if ui.button(tr("Export…")).clicked() {
            export(st, map);
        }
        if ui.button(tr("Reset All")).clicked() {
            st.apply(Keymap::default());
        }
    });
}

fn file_dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter(tr("Key Commands"), &["json"])
}

fn import(st: &mut WindowState) {
    let Some(path) = file_dialog().pick_file() else {
        return;
    };
    match Keymap::read(&path) {
        Ok(map) => st.apply(map),
        Err(e) => st.message = Some(trf("Cannot open the preset: {}", &[&e])),
    }
}

fn export(st: &mut WindowState, map: &Keymap) {
    let Some(path) = file_dialog().set_file_name("key-commands.json").save_file() else {
        return;
    };
    if let Err(e) = map.write(&path) {
        st.message = Some(trf("Cannot save the key commands: {}", &[&e]));
    }
}

/// The question of a key other commands have, and the list of the conflicts there are.
fn conflicts(ui: &mut egui::Ui, st: &mut WindowState, map: &Keymap) {
    let warn = ui.visuals().warn_fg_color;
    if let Some((id, key, add)) = st.pending {
        if let Some(c) = find(id) {
            let others: Vec<String> = map.users(&key, c).iter().map(|o| name_of(o)).collect();
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    warn,
                    trf(
                        "{} is used by {}.",
                        &[&ui.ctx().format_shortcut(&key), &others.join(", ")],
                    ),
                );
                if ui.button(tr("Replace")).clicked() {
                    st.pending = None;
                    st.edit(|m| m.assign(c, key, add));
                }
                if ui.button(tr("Cancel")).clicked() {
                    st.pending = None;
                }
            });
        }
    }
    let found = map.conflicts();
    if !found.is_empty() {
        ui.colored_label(warn, trf("Conflicts: {}", &[&found.len()]));
        for (a, b, key) in found.iter().take(8) {
            let shown = keymap::from_text(key)
                .map_or_else(|| key.clone(), |k| ui.ctx().format_shortcut(&k));
            ui.colored_label(warn, format!("{shown}: {} / {}", name_of(a), name_of(b)));
        }
    }
}

fn row(ui: &mut egui::Ui, st: &mut WindowState, map: &Keymap, c: &'static Command) {
    ui.label(name_of(c));
    ui.monospace(keys_text(ui.ctx(), map, c));
    ui.horizontal(|ui| {
        let waiting = st.learning.is_some_and(|(id, _)| id == c.id);
        let learn = if waiting {
            tr("Press a key…")
        } else {
            tr("Learn")
        };
        if ui.selectable_label(waiting, learn).clicked() {
            st.learning = (!waiting).then_some((c.id, false));
            st.pending = None;
        }
        let keys = map.keys(c).len();
        if ui
            .add_enabled(
                keys > 0 && keys < keymap::MAX_KEYS,
                egui::Button::new("+").small(),
            )
            .on_hover_text(tr("Add another key"))
            .clicked()
        {
            st.learning = Some((c.id, true));
            st.pending = None;
        }
        if ui
            .add_enabled(keys > 0, egui::Button::new(tr("Clear")).small())
            .clicked()
        {
            st.edit(|m| m.set(c, &[]));
        }
        if ui
            .add_enabled(map.is_changed(c), egui::Button::new(tr("Reset")).small())
            .clicked()
        {
            st.edit(|m| m.reset(c));
        }
    });
    ui.end_row();
}

/// Once per frame: draws the window while it is open.
pub fn show(ctx: &Context, s: &mut UiState) {
    let st = &mut s.key_commands;
    if !st.open {
        st.learning = None;
        st.pending = None;
        return;
    }
    let map = keymap::with(Keymap::clone);
    let mut open = true;
    egui::Window::new(tr("Logic-style Key Commands…"))
        .id(egui::Id::unique("key_commands_window"))
        .open(&mut open)
        .default_width(720.0)
        .default_height(560.0)
        .show(ctx, |ui| {
            presets_row(ui, st, &map);
            ui.horizontal(|ui| {
                ui.label(tr("Search"));
                ui.add(egui::TextEdit::singleline(&mut st.search).desired_width(240.0));
                let with_key = commands()
                    .iter()
                    .filter(|c| !map.keys(c).is_empty())
                    .count();
                ui.label(trf(
                    "{} commands, {} with a key",
                    &[&commands().len(), &with_key],
                ));
            });
            if let Some(message) = &st.message {
                ui.colored_label(ui.visuals().error_fg_color, message);
            }
            conflicts(ui, st, &map);
            ui.separator();
            let shown = listed(ui.ctx(), &map, &st.search);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (group, list) in shown {
                        ui.strong(tr(group));
                        egui::Grid::new(("key-commands", group))
                            .num_columns(3)
                            .min_col_width(150.0)
                            .spacing([16.0, 3.0])
                            .striped(true)
                            .show(ui, |ui| {
                                for c in list {
                                    row(ui, st, &map, c);
                                }
                            });
                        ui.add_space(6.0);
                    }
                });
        });
    if !open {
        st.open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_finds_by_name_section_and_key() {
        let ctx = Context::default();
        // Key names need the fonts on macOS, which exist after a first frame.
        ctx.run_ui(Default::default(), |_| {})
            .textures_delta
            .clear();
        let map = Keymap::default();
        let ids = |needle: &str| -> Vec<&str> {
            listed(&ctx, &map, needle)
                .iter()
                .flat_map(|(_, list)| list.iter().map(|c| c.id))
                .collect()
        };
        assert!(ids("split at").contains(&"Split at Playhead"));
        assert!(ids("cmd+t").contains(&"Split at Playhead"));
        assert!(ids("transport").contains(&"transport.cycle"));
        assert!(ids("zzzz").is_empty());
        assert_eq!(ids("").len(), commands().len(), "every command is listed");
    }
}

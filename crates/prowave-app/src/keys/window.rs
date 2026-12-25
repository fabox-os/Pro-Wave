//! The Key Commands window: search the commands, give them keys (press to learn), clear and
//! reset them, resolve conflicts, and save, load, import and export presets.
pub(crate) use prowave_studio::keys::window::*;

use super::command::{find, Command};
use super::keymap::{self, Keymap};
use crate::egui_edge::KeyText;
use crate::i18n::tr;
use crate::UiState;
use egui::Context;

/// [`prowave_studio::keys::window::listed`], with the keys as egui prints them.
fn listed(ctx: &Context, map: &Keymap, needle: &str) -> Vec<(&'static str, Vec<&'static Command>)> {
    prowave_studio::keys::window::listed(map, needle, &|k| ctx.key_text(k))
}

fn presets_row(ui: &mut egui::Ui, st: &mut WindowState, map: &Keymap) {
    let user = st.user_presets();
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
            st.choose_preset(&name);
        }
        ui.add(
            egui::TextEdit::singleline(&mut st.preset_name)
                .hint_text(tr("Name"))
                .desired_width(130.0),
        );
        let named = st.savable_name().is_some();
        if ui
            .add_enabled(named, egui::Button::new(tr("Save as Preset")))
            .clicked()
        {
            st.save_preset();
        }
        let own = user.contains(&map.preset);
        if ui
            .add_enabled(own, egui::Button::new(tr("Delete Preset")))
            .clicked()
        {
            st.delete_preset();
        }
        if ui.button(tr("Import…")).clicked() {
            import(st);
        }
        if ui.button(tr("Export…")).clicked() {
            export(st);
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
    if let Some(path) = file_dialog().pick_file() {
        st.import(&path);
    }
}

fn export(st: &mut WindowState) {
    if let Some(path) = file_dialog().set_file_name("key-commands.json").save_file() {
        st.export(&path);
    }
}

/// The question of a key other commands have, and the list of the conflicts there are.
fn conflicts(ui: &mut egui::Ui, st: &mut WindowState, map: &Keymap) {
    let warn = ui.visuals().warn_fg_color;
    let ctx = ui.ctx().clone();
    let key_text = |k| ctx.key_text(k);
    if let Some((id, key, _)) = st.pending {
        if let Some(c) = find(id) {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(warn, used_by_text(map, c, &key, &key_text));
                if ui.button(tr("Replace")).clicked() {
                    st.replace_pending();
                }
                if ui.button(tr("Cancel")).clicked() {
                    st.pending = None;
                }
            });
        }
    }
    for line in conflict_lines(map, &key_text) {
        ui.colored_label(warn, line);
    }
}

fn row(ui: &mut egui::Ui, st: &mut WindowState, map: &Keymap, c: &'static Command) {
    ui.label(name_of(c));
    ui.monospace(keys_text(map, c, &|k| ui.ctx().key_text(k)));
    ui.horizontal(|ui| {
        let waiting = st.learning.is_some_and(|(id, _)| id == c.id);
        let learn = if waiting {
            tr("Press a key…")
        } else {
            tr("Learn")
        };
        if ui.selectable_label(waiting, learn).clicked() {
            st.toggle_learn(c.id);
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
            st.learn_another(c.id);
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
                ui.label(count_text(&map));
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
    use crate::keys::command::commands;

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

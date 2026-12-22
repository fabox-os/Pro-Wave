//! The settings row of a hosted plug-in's window (Logic: the header's Settings menu, its
//! arrows and Save As): the plug-in's saved settings, to pick, step through, keep and delete.

use crate::hosted_plugins::{settings, Instance, PluginInfo};
use crate::i18n::{tr, trf};
use egui::{Id, Ui};
use std::path::Path;

/// How long a folder's listing is used before it is read again, in seconds.
const RELIST: f64 = 2.0;

/// What the row remembers for one plug-in between frames.
#[derive(Clone, Default)]
struct Row {
    /// The setting last picked or saved.
    current: Option<String>,
    /// The name being typed, while Save As is open.
    naming: Option<String>,
    error: Option<String>,
    names: Vec<String>,
    /// When `names` were read (`None`: read them now).
    listed: Option<f64>,
}

/// What a frame of the row asks for.
enum Ask {
    Load(String),
    Save(String),
    Delete(String),
    Reset,
}

/// The row for plug-in number `plugin`, with the settings kept under `config`.
pub(crate) fn row(
    ui: &mut Ui,
    plugin: u32,
    instance: &Instance,
    info: &PluginInfo,
    config: Option<&Path>,
) {
    let Some(config) = config else {
        return;
    };
    let folder = settings::folder(config, info);
    let id = Id::unique(("plugin_settings", plugin));
    let mut row: Row = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let now = ui.input(|i| i.time);
    if row.listed.is_none_or(|at| now - at > RELIST) {
        row.names = settings::list(&folder);
        row.listed = Some(now);
    }
    let mut ask = None;
    ui.horizontal(|ui| {
        let at = row
            .current
            .as_ref()
            .and_then(|c| row.names.iter().position(|n| n == c));
        let count = row.names.len();
        // Logic's arrows: the setting before and after, going round.
        let step = |ui: &mut Ui, arrow: &str, hint: &str, to: usize| {
            let button = ui.add_enabled(count > 0, egui::Button::new(arrow));
            button.on_hover_text(hint).clicked().then_some(to)
        };
        let before = at.map_or(count, |i| i).checked_sub(1);
        let before = before.unwrap_or(count.saturating_sub(1));
        let after = at.map_or(0, |i| (i + 1) % count.max(1));
        let stepped = step(ui, "◀", tr("Previous Setting"), before).or(step(
            ui,
            "▶",
            tr("Next Setting"),
            after,
        ));
        if let Some(name) = stepped.and_then(|i| row.names.get(i)) {
            ask = Some(Ask::Load(name.clone()));
        }
        egui::ComboBox::from_id_salt("plugin_setting")
            .width(170.0)
            .selected_text(row.current.as_deref().unwrap_or(tr("Settings")))
            .show_ui(ui, |ui| {
                if ui.button(tr("Reset Parameters")).clicked() {
                    ask = Some(Ask::Reset);
                }
                ui.separator();
                for name in &row.names {
                    let picked = row.current.as_ref() == Some(name);
                    if ui.selectable_label(picked, name.as_str()).clicked() {
                        ask = Some(Ask::Load(name.clone()));
                    }
                }
            });
        if ui.button(tr("Save As…")).clicked() {
            row.naming = match row.naming {
                None => Some(row.current.clone().unwrap_or_default()),
                Some(_) => None,
            };
        }
        if let Some(current) = row.current.clone() {
            if ui.button(tr("Delete")).clicked() {
                ask = Some(Ask::Delete(current));
            }
        }
    });
    if let Some(mut name) = row.naming.take() {
        let mut save = false;
        ui.horizontal(|ui| {
            let typed = ui.add(
                egui::TextEdit::singleline(&mut name)
                    .hint_text(tr("Setting name"))
                    .desired_width(230.0),
            );
            let entered = typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let valid = settings::file_name(&name).is_some();
            let clicked = ui.add_enabled(valid, egui::Button::new(tr("Save")));
            save = valid && (entered || clicked.clicked());
        });
        if save {
            ask = Some(Ask::Save(name.clone()));
        }
        row.naming = Some(name);
    }
    if let Some(ask) = ask {
        carry_out(&mut row, ask, &folder, instance, info);
    }
    if let Some(error) = &row.error {
        ui.colored_label(ui.visuals().error_fg_color, error.as_str());
    }
    ui.data_mut(|d| d.insert_temp(id, row));
}

fn carry_out(row: &mut Row, ask: Ask, folder: &Path, instance: &Instance, info: &PluginInfo) {
    row.error = None;
    match ask {
        Ask::Load(name) => {
            let loaded = settings::load(folder, &name, info)
                .is_some_and(|state| instance.load_state(&state));
            if loaded {
                row.current = Some(name);
            } else {
                row.error = Some(trf("Could not load the setting “{}”.", &[&name]));
                row.listed = None;
            }
        }
        Ask::Save(name) => {
            let saved = match instance.save_state() {
                Some(state) => settings::save(folder, &name, info, &state).map_err(|e| {
                    tracing::warn!("plug-in setting {name}: {e}");
                }),
                None => Err(()),
            };
            match saved {
                Ok(name) => {
                    row.current = Some(name);
                    row.naming = None;
                }
                Err(()) => row.error = Some(trf("Could not save the setting “{}”.", &[&name])),
            }
            row.listed = None;
        }
        Ask::Delete(name) => {
            if let Err(e) = settings::delete(folder, &name) {
                tracing::warn!("plug-in setting {name}: {e}");
            }
            row.current = None;
            row.listed = None;
        }
        Ask::Reset => {
            for (i, param) in instance.params().iter().enumerate() {
                instance.set_param(i, param.default);
            }
            row.current = None;
        }
    }
}

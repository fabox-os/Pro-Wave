//! The settings row of a hosted plug-in's window (Logic: the header's Settings menu, its
//! arrows and Save As): the plug-in's saved settings, to pick, step through, keep and delete.

use crate::hosted_plugins::{settings, Instance, PluginInfo};
use crate::i18n::tr;
use egui::Ui;
use prowave_studio::plugin_settings::{Ask, SettingsRow};
use std::path::Path;

/// The row of a plug-in's window, with the settings kept under `config`; `row` is what it
/// remembers between frames.
pub(crate) fn row(
    ui: &mut Ui,
    row: &mut SettingsRow,
    instance: &Instance,
    info: &PluginInfo,
    config: Option<&Path>,
) {
    let Some(config) = config else {
        return;
    };
    let folder = settings::folder(config, info);
    let now = ui.input(|i| i.time);
    row.refresh(&folder, now);
    let mut ask = None;
    ui.horizontal(|ui| {
        let count = row.names.len();
        // Logic's arrows: the setting before and after, going round.
        let step = |ui: &mut Ui, arrow: &str, hint: &str, to: usize| {
            let button = ui.add_enabled(count > 0, egui::Button::new(arrow));
            button.on_hover_text(hint).clicked().then_some(to)
        };
        let (before, after) = row.neighbours();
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
        row.carry_out(ask, &folder, instance, info);
    }
    if let Some(error) = &row.error {
        ui.colored_label(ui.visuals().error_fg_color, error.as_str());
    }
}

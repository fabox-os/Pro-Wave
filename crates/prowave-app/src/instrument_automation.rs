//! Automation of a hosted instrument's parameters (Logic: the instrument's parameters in the
//! track's automation menu): their lanes, their names, and which lane a slider of a plug-in's
//! parameter list writes.
use crate::i18n::tr;
use crate::model::AutoTarget;
use egui::Ui;
pub(crate) use prowave_document::instrument_automation::*;

/// The instrument's submenu in a lane's list of what it can show: its name and parameters.
pub(crate) fn menu(
    ui: &mut Ui,
    instrument: Option<&(String, Vec<(String, AutoTarget)>)>,
    pick: &mut Option<AutoTarget>,
) {
    let Some((name, params)) = instrument else {
        return;
    };
    ui.menu_button(name, |ui| {
        ui.weak(tr("Controls"));
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical().max_height(320.0).show_rows(
            ui,
            height,
            params.len(),
            |ui, rows| {
                for (name, target) in params.get(rows).unwrap_or_default() {
                    if ui.button(name).clicked() {
                        *pick = Some(*target);
                        ui.close();
                    }
                }
            },
        );
    });
}

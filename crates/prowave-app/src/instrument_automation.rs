//! Automation of a hosted instrument's parameters (Logic: the instrument's parameters in the
//! track's automation menu): their lanes, their names, and which lane a slider of a plug-in's
//! parameter list writes.
pub(crate) use prowave_document::instrument_automation::*;
use crate::hosted_plugins as plugins;
use crate::i18n::tr;
use crate::model::{AutoTarget, Track};
use egui::Ui;

/// The instrument's submenu in a lane's list of what it can show: its parameters.
pub(crate) fn menu(ui: &mut Ui, t: &Track, pick: &mut Option<AutoTarget>) {
    let Some(info) = plugins::info(t.hosted_instrument) else {
        return;
    };
    let all: Vec<AutoTarget> = targets(t).collect();
    if all.is_empty() {
        return;
    }
    ui.menu_button(info.name, |ui| {
        ui.weak(tr("Controls"));
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical().max_height(320.0).show_rows(
            ui,
            height,
            all.len(),
            |ui, rows| {
                for &target in all.get(rows).unwrap_or_default() {
                    let AutoTarget::Instrument { param } = target else {
                        continue;
                    };
                    let name = plugins::param_name(t.hosted_instrument, usize::from(param));
                    if ui.button(name).clicked() {
                        *pick = Some(target);
                        ui.close();
                    }
                }
            },
        );
    });
}

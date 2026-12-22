//! The Side Chain menu of a hosted plug-in's window (Logic: the menu in a plug-in window's
//! header): which bus feeds the plug-in's side input.

use crate::i18n::{tr, trf};
use egui::Ui;

/// The wording of a choice.
fn name(bus: u16) -> String {
    match bus {
        0 => tr("Off").to_string(),
        n => trf("Bus {}", &[&n]),
    }
}

/// The menu, on a row of its own: Off, then every bus.
pub(crate) fn row(ui: &mut Ui, bus: &mut u16) {
    ui.horizontal(|ui| {
        ui.label(tr("Side Chain"));
        egui::ComboBox::from_id_salt("plugin_side_chain")
            .width(120.0)
            .selected_text(name(*bus))
            .show_ui(ui, |ui| {
                for n in 0..=prowave_engine::MAX_BUSES as u16 {
                    if ui.selectable_label(*bus == n, name(n)).clicked() {
                        *bus = n;
                    }
                }
            });
    });
}

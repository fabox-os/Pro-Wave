//! The window of a hosted instrument plug-in: the parameters as sliders (Logic's Controls
//! view), a button for the plug-in's own window, and Reload when it stopped working.
pub(crate) use prowave_studio::synth_window::hosted::*;

use crate::automation;
use crate::hosted_plugins as plugins;
use crate::i18n::tr;
use crate::instrument_automation::Lanes;
use crate::model::{AutoTarget, Track};
use egui::{Id, Ui};
use prowave_studio::plugin_settings::SettingsRow;
use std::time::Duration;

fn search_id() -> Id {
    Id::unique("hosted-instrument-search")
}

/// `beat` is the playhead while the song plays.
pub(super) fn content(ui: &mut Ui, t: &mut Track, plugin: u32, beat: Option<f64>) {
    let Some(info) = plugins::info(plugin) else {
        return;
    };
    ui.weak(format!("{} · {}", info.vendor, info.format.name()));
    if plugins::crashed(plugin) {
        ui.label(tr("The plug-in stopped working. The track is silent."));
        if ui.button(tr("Reload")).clicked() {
            if let Some(fresh) = plugins::again(plugin) {
                t.hosted_instrument = fresh;
            }
        }
        return;
    }
    let Some(instance) = plugins::instance(plugin) else {
        // Loaded by the engine's next sync, or not at all: say which.
        let text = plugins::error(plugin).unwrap_or_else(|| tr("Loading…").to_string());
        ui.weak(text);
        return;
    };
    // The window has no power button here, so a click on the plug-in's own is dropped.
    instance.take_power_click();
    if instance.has_editor() {
        let open = instance.editor_open();
        if ui.selectable_label(open, tr("Editor")).clicked() {
            if open {
                instance.close_editor();
            } else {
                instance.open_editor(&t.name, false);
            }
        }
        // The plug-in's window is in another process: look again soon for its close.
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }
    let config = crate::recent_files::config_dir();
    let id = Id::unique(("plugin_settings", plugin));
    let mut row: SettingsRow = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    crate::plugin_settings_ui::row(ui, &mut row, &instance, &info, config.as_deref());
    ui.data_mut(|d| d.insert_temp(id, row));
    let pairs = instance.extra_outputs();
    crate::plugin_outputs_ui::section(ui, &mut t.hosted_outputs, pairs);
    let mut search: String = ui.data(|d| d.get_temp(search_id())).unwrap_or_default();
    ui.add(
        egui::TextEdit::singleline(&mut search)
            .hint_text(tr("Search"))
            .desired_width(f32::INFINITY),
    );
    ui.data_mut(|d| d.insert_temp(search_id(), search.clone()));
    let mut edits = Vec::new();
    let lanes = Lanes::Instrument(t);
    let shown = beat.unwrap_or(0.0);
    crate::fx_ui::plugin_controls(ui, &instance, &search, lanes, shown, &mut edits);
    // A slider move goes through the track's automation, as an effect's does: it sets the
    // plug-in, and in Touch, Latch and Write it is written to the lane.
    for e in edits {
        let Ok(param) = u8::try_from(e.param) else {
            instance.set_param(e.param, e.value);
            continue;
        };
        let target = AutoTarget::Instrument { param };
        automation::moved(t, target, e.value);
        if e.ended {
            automation::released(t, target, shown, beat.is_some());
        }
    }
}

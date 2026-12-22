//! The window of a hosted instrument plug-in: the parameters as sliders (Logic's Controls
//! view), a button for the plug-in's own window, and Reload when it stopped working.

use crate::hosted_plugins as plugins;
use crate::i18n::tr;
use crate::model::Track;
use egui::{Id, Ui};
use std::time::Duration;

fn search_id() -> Id {
    Id::unique("hosted-instrument-search")
}

pub(super) fn content(ui: &mut Ui, t: &mut Track, plugin: u32) {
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
    let mut search: String = ui.data(|d| d.get_temp(search_id())).unwrap_or_default();
    ui.add(
        egui::TextEdit::singleline(&mut search)
            .hint_text(tr("Search"))
            .desired_width(f32::INFINITY),
    );
    ui.data_mut(|d| d.insert_temp(search_id(), search.clone()));
    // No automation lanes for an instrument's parameters: the sliders set the plug-in.
    let mut edits = Vec::new();
    crate::fx_ui::plugin_controls(ui, &instance, &search, None, 0, 0.0, &mut edits);
}

/// Closes the plug-in's own window of `plugin`, if it has one open.
pub(crate) fn close_editor(plugin: u32) {
    if let Some(instance) = plugins::instance(plugin) {
        instance.close_editor();
    }
}

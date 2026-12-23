//! Window > Plugin Manager (Logic Pro: Settings > Plug-in Manager), laid out as Logic's: the
//! manufacturers in a list on the left ("Show All" first), the plug-ins of the chosen one in a
//! table (Name, Type, Manufacturer), a search field at the top right, and the scan and Done
//! buttons along the bottom. Type is the plug-in's format (Logic has only Audio Units, and
//! shows their kind there). The Latency column is the delay a plug-in in use adds, in samples.
//!
//! Hosted CLAP, VST3 and Audio Unit plug-ins and LADSPA effects are listed together; a LADSPA
//! library that could not be read, or that was left alone after failing three times, is listed
//! at the bottom with the folders the scan looks in.
//!
//! The Use box of a hosted plug-in blocks it (Logic's Use column); the scan's time limit,
//! the blocked list and the files that did not scan are in [`scan_section`].
//!
//! Not done: Logic's Version and Compatibility columns.
mod scan_section;

use crate::hosted_plugins::{self, Scan};
use crate::i18n::{tr, trf};
use crate::mixer::PLUGIN_NOT_FOUND;
use crate::model::Project;
use crate::plugin_ui_prefs::PluginUiMode;
use crate::plugins;
use crate::vamp;
use crate::UiState;
use prowave_studio::plugin_list::{installed, not_found, vendors, Entry};

const ROW: f32 = 18.0;
/// The widths of the Type, Manufacturer and Latency columns; Name takes the rest.
const COLUMNS: [f32; 3] = [118.0, 150.0, 64.0];
/// The width of the Use column.
const USE: f32 = 30.0;
/// The most height the sections on the scans take.
const SCANS: f32 = 220.0;

/// The first cell of a row: the Use box of a hosted plug-in, the column's title, or nothing.
enum Use<'a> {
    Head,
    Box(&'a hosted_plugins::PluginInfo),
    Nothing,
}

/// One row of the table: the Use column, then four cells, the first as wide as what is left.
fn row(ui: &mut egui::Ui, used: Use, cells: [egui::RichText; 4]) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(USE, ROW),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_width(USE);
                match used {
                    Use::Head => {
                        ui.label(egui::RichText::new(tr("Use")).weak());
                    }
                    Use::Box(info) => {
                        let mut on = !hosted_plugins::blocked(info);
                        if ui.checkbox(&mut on, "").changed() {
                            hosted_plugins::set_blocked(info, !on);
                        }
                    }
                    Use::Nothing => {}
                }
            },
        );
        let name = (ui.available_width() - COLUMNS.iter().sum::<f32>() - 24.0).max(80.0);
        let widths = [name, COLUMNS[0], COLUMNS[1], COLUMNS[2]];
        for (cell, width) in cells.into_iter().zip(widths) {
            ui.allocate_ui_with_layout(
                egui::vec2(width, ROW),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(width);
                    ui.add(egui::Label::new(cell).truncate());
                },
            );
        }
    });
}

/// The LADSPA libraries that could not be read, and where they are looked for.
fn ladspa_problems(ui: &mut egui::Ui, ladspa: &plugins::Catalog) {
    if !ladspa.failed.is_empty() {
        ui.strong(tr("Could not be read"));
        for (path, why) in &ladspa.failed {
            ui.label(format!("{} — {why}", path.display()));
        }
    }
    if !ladspa.skipped.is_empty() {
        ui.strong(tr("Left alone after failing three times"));
        for path in &ladspa.skipped {
            ui.label(path.display().to_string());
        }
    }
    ui.strong(tr("Plug-in folders"));
    for dir in plugins::search_paths() {
        ui.weak(dir.display().to_string());
    }
}

/// The Vamp libraries that could not be read, and where analysers are looked for.
fn vamp_problems(ui: &mut egui::Ui, vamp_catalog: &vamp::Catalog) {
    if !vamp_catalog.failed.is_empty() {
        ui.strong(tr("Could not be read"));
        for (path, why) in &vamp_catalog.failed {
            ui.label(format!("{} — {why}", path.display()));
        }
    }
    if !vamp_catalog.skipped.is_empty() {
        ui.strong(tr("Left alone after failing three times"));
        for path in &vamp_catalog.skipped {
            ui.label(path.display().to_string());
        }
    }
    ui.strong(tr("Plug-in folders"));
    for dir in vamp::search_paths() {
        ui.weak(dir.display().to_string());
    }
}

/// The Plugin Manager window, while `UiState::show_plugin_manager` is on.
pub fn show(ctx: &egui::Context, p: &Project, s: &mut UiState) {
    if !s.show_plugin_manager {
        return;
    }
    let catalog = installed();
    let status = hosted_plugins::scan_status();
    let ladspa = plugins::catalog();
    let vamp_catalog = vamp::catalog();
    let in_use = not_found(p);
    let mut open = true;
    let mut done = false;
    egui::Window::new(tr("Plugin Manager"))
        .id(egui::Id::unique("plugin_manager_window"))
        .open(&mut open)
        .default_width(680.0)
        .default_height(440.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                match status {
                    Scan::Running(done, total) => {
                        ui.weak(format!("{} {done} / {total}", tr("Scanning plug-ins…")));
                        // The scan runs on another thread: keep drawing until it is done.
                        ui.ctx().request_repaint();
                    }
                    _ if ladspa.scanning || vamp_catalog.scanning => {
                        ui.weak(tr("Scanning plug-ins…"));
                        ui.ctx().request_repaint();
                    }
                    _ => {
                        ui.weak(trf("{} plug-ins installed", &[&catalog.len()]));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut s.plugin_manager_search)
                            .hint_text(tr("Search"))
                            .desired_width(180.0),
                    );
                });
            });
            ui.separator();
            egui::Panel::bottom("plugin_manager_buttons").show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let scanning = matches!(status, Scan::Running(..))
                        || ladspa.scanning
                        || vamp_catalog.scanning;
                    if ui
                        .add_enabled(!scanning, egui::Button::new(tr("Rescan")))
                        .clicked()
                    {
                        hosted_plugins::scan(true);
                        plugins::rescan(false);
                        vamp::rescan(false);
                    }
                    if ui
                        .add_enabled(
                            !scanning
                                && (!ladspa.skipped.is_empty() || !vamp_catalog.skipped.is_empty()),
                            egui::Button::new(tr("Retry Failed Plug-ins")),
                        )
                        .clicked()
                    {
                        plugins::rescan(true);
                        vamp::rescan(true);
                    }
                    ui.label(tr("Plug-in UI:")).on_hover_text(tr(
                        "Sliders is the portable default. Editor uses the plug-in's own window where supported.",
                    ));
                    // Logic has no Linux editor setting; this is the portable sliders view by
                    // default, with the plug-in's own window available where it can be hosted.
                    let sliders = ui
                        .selectable_label(
                            s.mixer.preferred_plugin_ui == PluginUiMode::Sliders,
                            tr("Sliders"),
                        )
                        .clicked();
                    let editor = ui
                        .selectable_label(
                            s.mixer.preferred_plugin_ui == PluginUiMode::Editor,
                            tr("Editor"),
                        )
                        .clicked();
                    if sliders || editor {
                        let mode = if sliders {
                            PluginUiMode::Sliders
                        } else {
                            PluginUiMode::Editor
                        };
                        s.mixer.preferred_plugin_ui = mode;
                        s.mixer.plugin_view_override = None;
                        crate::plugin_ui_prefs::save(mode);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr("Done")).clicked() {
                            done = true;
                        }
                    });
                });
            });
            let vendors = vendors(&catalog);
            egui::Panel::left("plugin_manager_vendors")
                .resizable(false)
                .exact_size(170.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("plugin_manager_vendor_list")
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            let all = s.plugin_manager_vendor.is_none();
                            if ui.selectable_label(all, tr("Show All")).clicked() {
                                s.plugin_manager_vendor = None;
                            }
                            for vendor in vendors {
                                let chosen = s.plugin_manager_vendor.as_deref() == Some(vendor);
                                let label = if vendor.is_empty() { "—" } else { vendor };
                                if ui.selectable_label(chosen, label).clicked() {
                                    s.plugin_manager_vendor = Some(vendor.to_string());
                                }
                            }
                        });
                });
            // Below the table, which takes all the height it is given.
            egui::Panel::bottom("plugin_manager_scans").show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("plugin_manager_scans_list")
                    .max_height(SCANS)
                    // Without this the panel keeps the height of the closed headers.
                    .min_scrolled_height(SCANS)
                    .show(ui, |ui| {
                        scan_section::show(ui);
                        egui::CollapsingHeader::new(tr("LADSPA scan"))
                            .id_salt("plugin_manager_ladspa")
                            .show(ui, |ui| ladspa_problems(ui, &ladspa));
                        egui::CollapsingHeader::new(tr("Vamp scan"))
                            .id_salt("plugin_manager_vamp")
                            .show(ui, |ui| vamp_problems(ui, &vamp_catalog));
                    });
            });
            egui::CentralPanel::default().show(ui, |ui| {
                // The project's plug-ins that are not installed: they keep their place in the
                // project and pass the sound through, until the plug-in is installed again.
                if !in_use.is_empty() {
                    ui.weak(tr("In Use"));
                    for (name, format) in &in_use {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(name).color(PLUGIN_NOT_FOUND));
                            ui.weak(format);
                            ui.label(egui::RichText::new(tr("Not found")).color(PLUGIN_NOT_FOUND));
                        });
                    }
                    ui.separator();
                }
                let vendor = s.plugin_manager_vendor.as_deref();
                let rows: Vec<&Entry> = catalog
                    .iter()
                    .filter(|info| info.matches(vendor, &s.plugin_manager_search))
                    .collect();
                let head = |text: &str| egui::RichText::new(text).weak();
                row(
                    ui,
                    Use::Head,
                    [
                        head(tr("Name")),
                        head(tr("Type")),
                        head(tr("Manufacturer")),
                        head(tr("Latency")),
                    ],
                );
                ui.separator();
                if rows.is_empty()
                    && status == Scan::Done
                    && !ladspa.scanning
                    && !vamp_catalog.scanning
                {
                    ui.weak(tr("No plug-ins match"));
                }
                egui::ScrollArea::vertical()
                    .id_salt("plugin_manager_table")
                    .auto_shrink(false)
                    .show_rows(ui, ROW, rows.len(), |ui, range| {
                        for info in &rows[range] {
                            row(
                                ui,
                                info.hosted.as_ref().map_or(Use::Nothing, Use::Box),
                                [
                                    egui::RichText::new(&info.name),
                                    egui::RichText::new(&info.format),
                                    egui::RichText::new(&info.vendor),
                                    egui::RichText::new(&info.latency),
                                ],
                            );
                        }
                    });
            });
        });
    if !open || done {
        s.show_plugin_manager = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_opens_from_the_menu_and_closes_again() {
        let mut p = crate::model::Project::demo();
        let mut s = UiState::new();
        assert!(crate::menus::enabled("Plugin Manager", &p, &s));
        crate::menus::apply("Plugin Manager", &mut p, &mut s);
        assert!(s.show_plugin_manager);
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        h.settle(|ui| show(ui.ctx(), &p, &mut s));
        assert!(s.show_plugin_manager, "drawing it does not close it");
        assert_eq!(
            hosted_plugins::scan_status(),
            Scan::Done,
            "the window starts the scan"
        );
    }
}

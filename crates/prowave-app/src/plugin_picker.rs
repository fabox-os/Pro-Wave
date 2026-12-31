//! The Audio FX plug-in picker (Logic: the insert slot's plug-in menu): a search field, the
//! categories as submenus, and a flat result list while a search is typed.
//!
//! The categories are Logic's, in its order, so the menu reads the same as a Logic channel
//! strip's. Categories with no effect yet are shown disabled rather than hidden, which keeps
//! the list stable as effects are added. Installed third-party plug-ins (CLAP, VST3, Audio Units)
//! follow in a submenu for each format, from the catalog in `crate::plugins`.
use crate::hosted_plugins::{Format, PluginInfo, Scan};
use crate::i18n::tr;
use egui::Ui;
use prowave_engine::FxKind;

/// Logic's Audio FX categories, in the order of its menu.
pub const CATEGORIES: [&str; 14] = [
    "Amps and Pedals",
    "Delay",
    "Distortion",
    "Dynamics",
    "EQ",
    "Filter",
    "Imaging",
    "Metering",
    "Modulation",
    "Multi Effects",
    "Pitch",
    "Reverb",
    "Specialized",
    "Utility",
];

/// What the user chose in the picker.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Pick {
    Effect(FxKind),
    /// A LADSPA plug-in found on this computer.
    Plugin(crate::plugins::PluginId),
    /// An installed CLAP, VST3 or Audio Unit plug-in.
    Hosted(crate::hosted_plugins::PluginInfo),
}

/// The formats of hosted plug-ins, in the order of the picker's submenus (Logic has one,
/// "Audio Units").
const FORMATS: [Format; 5] = [
    Format::Bundled,
    Format::AudioUnit,
    Format::Clap,
    Format::Vst3,
    Format::Lv2,
];

/// The category Logic files `kind` under.
pub fn category(kind: FxKind) -> &'static str {
    match kind {
        FxKind::Amp => "Amps and Pedals",
        FxKind::Delay | FxKind::SampleDelay => "Delay",
        FxKind::Overdrive | FxKind::Decimator | FxKind::LoFi | FxKind::SoftClip => "Distortion",
        FxKind::Compressor
        | FxKind::MultiComp
        | FxKind::Gate
        | FxKind::Limiter
        | FxKind::FetComp
        | FxKind::Transient
        | FxKind::VortexPulse
        | FxKind::Expander
        | FxKind::DeEsser => "Dynamics",
        FxKind::ChannelEq | FxKind::MultiEq | FxKind::PultEq | FxKind::KestrelEq => "EQ",
        FxKind::Filter => "Filter",
        FxKind::Chorus | FxKind::Phaser | FxKind::AutoPan | FxKind::Tremolo => "Modulation",
        FxKind::StereoSpread => "Imaging",
        FxKind::Gain => "Utility",
        FxKind::Plumbline | FxKind::FreqShift => "Pitch",
        FxKind::Reverb => "Reverb",
        FxKind::Plugin => "Specialized",
    }
}

/// Localized labels for the native utilities; saved names and third-party names remain stable.
pub(crate) fn effect_label(kind: FxKind) -> &'static str {
    if FxKind::UTILITY.contains(&kind) {
        tr(kind.name())
    } else {
        kind.name()
    }
}

/// The tallest a list in a menu may be: about as tall as the main menu (the categories), and
/// never more than three quarters of the window. A submenu with hundreds of plug-ins (one
/// vendor's whole bundle) scrolls instead of running off the screen, and a small window gets a
/// short list rather than a cut-off one.
const LIST_HEIGHT: f32 = 360.0;

fn list_height(ui: &Ui) -> f32 {
    (ui.ctx().content_rect().height() * 0.75).clamp(120.0, LIST_HEIGHT)
}

/// The least width of the picker: just room for its category names and their arrows. A longer
/// translation widens it.
const MENU_WIDTH: f32 = 122.0;

/// The look of the picker's menus: egui's menu style, but with no space above the first row and
/// below the last. A submenu opens with its top at the top of the row that opened it, so with
/// the usual 6-point margin its first row sat 7 points lower than the name it belongs to.
pub fn popup_style(style: &mut egui::Style) {
    egui::containers::menu::menu_style(style);
    style.spacing.menu_margin = egui::Margin::symmetric(4, 0);
}

/// The popup of a slot's plug-in menu: it closes when the user clicks outside it or chooses
/// something (the caller closes it then), not when the user clicks inside it.
pub fn popup(slot: &egui::Response) -> egui::Popup<'_> {
    egui::Popup::menu(slot)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .style(popup_style)
}

/// Runs `add_rows` inside a vertical scroll area as tall as the window allows. The area
/// shrinks to its content, so a short list is as tall as its rows.
fn scrolled<R>(ui: &mut Ui, add_rows: impl FnOnce(&mut Ui) -> R) -> R {
    let height = list_height(ui);
    egui::ScrollArea::vertical()
        .max_height(height)
        .auto_shrink([true, true])
        .show(ui, add_rows)
        .inner
}

/// Draws the picker into `ui` and returns the choice, if the user made one.
pub fn show(ui: &mut Ui) -> Option<Pick> {
    // The first time a picker opens, the installed plug-ins are listed in the background.
    crate::hosted_plugins::scan(false);
    let catalog = crate::hosted_plugins::catalog();
    ui.set_min_width(MENU_WIDTH);
    let mut picked = None;
    for name in CATEGORIES {
        let kinds: Vec<FxKind> = FxKind::ALL
            .iter()
            .copied()
            .filter(|kind| category(*kind) == name)
            .collect();
        ui.add_enabled_ui(!kinds.is_empty(), |ui| {
            ui.menu_button(tr(name), |ui| {
                scrolled(ui, |ui| {
                    for kind in kinds {
                        if ui.button(effect_label(kind)).clicked() {
                            picked = Some(Pick::Effect(kind));
                        }
                    }
                });
            });
        });
    }
    picked = picked.or(plugin_menu(ui));
    hosted_menus(ui, &catalog, &mut picked);
    picked
}

/// The "LADSPA Plug-ins" submenu: the effects the scan found, by name. The first time it is
/// drawn it starts the scan, which runs in the background.
fn plugin_menu(ui: &mut Ui) -> Option<Pick> {
    crate::plugins::ensure_scanned();
    let mut picked = None;
    ui.menu_button(tr("LADSPA Plug-ins"), |ui| {
        let catalog = crate::plugins::catalog();
        let mut any = false;
        scrolled(ui, |ui| {
            for info in catalog.effects() {
                any = true;
                if ui.button(&info.name).clicked() {
                    picked = Some(Pick::Plugin(crate::plugins::intern(&info.plugin_ref())));
                    ui.close();
                }
            }
        });
        if !any {
            ui.add_enabled(
                false,
                egui::Label::new(if catalog.scanning || !catalog.scanned {
                    tr("Scanning for plug-ins…")
                } else {
                    tr("No LADSPA plug-ins found")
                }),
            );
        }
    });
    picked
}

/// A separator in a shrink-to-content picker: the ordinary separator would consume the
/// available width of a large parent (notably a Replace With submenu on a wide display).
/// Size its own scope to what the category rows already need, without capping later labels.
fn menu_separator(ui: &mut Ui) {
    let width = ui.min_rect().width().max(MENU_WIDTH);
    ui.scope(|ui| {
        ui.set_width(width);
        ui.separator();
    });
}

/// The installed plug-ins below the categories: a submenu for each format, then one for each
/// manufacturer, as Logic's "Audio Units" submenu has.
fn hosted_menus(ui: &mut Ui, catalog: &[PluginInfo], picked: &mut Option<Pick>) {
    if matches!(crate::hosted_plugins::scan_status(), Scan::Running(..)) {
        menu_separator(ui);
        ui.weak(tr("Scanning plug-ins…"));
    }
    if catalog.is_empty() {
        return;
    }
    menu_separator(ui);
    for format in FORMATS {
        let of_format: Vec<&PluginInfo> = catalog.iter().filter(|i| i.format == format).collect();
        if of_format.is_empty() {
            continue;
        }
        ui.menu_button(format.name(), |ui| {
            // The catalog is sorted by manufacturer, so each one's plug-ins are together.
            scrolled(ui, |ui| {
                for group in of_format.chunk_by(|a, b| a.vendor.eq_ignore_ascii_case(&b.vendor)) {
                    let vendor = match group[0].vendor.as_str() {
                        "" => "—",
                        vendor => vendor,
                    };
                    ui.menu_button(vendor, |ui| {
                        // One manufacturer can have hundreds (a whole bundle): scroll them.
                        scrolled(ui, |ui| {
                            // Guitarix's hundred are in groups, as a pedalboard's are.
                            if format == Format::Bundled && group.len() > 1 {
                                grouped(ui, group, picked);
                                return;
                            }
                            for info in group {
                                if ui.button(&info.name).clicked() {
                                    *picked = Some(Pick::Hosted((*info).clone()));
                                }
                            }
                        });
                    });
                }
            });
        });
    }
}

/// Guitarix's effects under a submenu for each kind; the cabinet stands on its own.
fn grouped(ui: &mut Ui, effects: &[&PluginInfo], picked: &mut Option<Pick>) {
    let mut groups = std::collections::BTreeMap::<&str, Vec<&PluginInfo>>::new();
    for info in effects {
        if info.id == "gx:cabinet" {
            if ui.button(&info.name).clicked() {
                *picked = Some(Pick::Hosted((*info).clone()));
            }
        } else {
            let group = prowave_plugin_host::bundled_group(&info.id);
            groups.entry(group).or_default().push(info);
        }
    }
    for (name, list) in groups {
        ui.menu_button(name, |ui| {
            scrolled(ui, |ui| {
                for info in list {
                    if ui.button(&info.name).clicked() {
                        *picked = Some(Pick::Hosted(info.clone()));
                    }
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_is_in_a_category_of_the_menu() {
        for kind in FxKind::ALL {
            assert!(
                CATEGORIES.contains(&category(kind)),
                "{kind:?} is in {:?}, which the menu does not show",
                category(kind)
            );
        }
    }

    #[test]
    fn the_categories_follow_logics_menu() {
        assert_eq!(CATEGORIES[0], "Amps and Pedals");
        assert_eq!(CATEGORIES[1], "Delay");
        assert_eq!(CATEGORIES[4], "EQ");
        assert_eq!(CATEGORIES[11], "Reverb");
    }

    #[test]
    fn the_menu_stays_narrow_in_a_wide_window() {
        use crate::ui_test::Harness;
        let mut h = Harness::new(1366.0, 768.0);
        let mut width = 0.0;
        h.settle(|ui| {
            ui.scope(|ui| {
                popup_style(ui.style_mut());
                show(ui);
                width = ui.min_rect().width();
            });
        });
        assert!(
            width <= MENU_WIDTH + 24.0,
            "the menu is {width} points wide"
        );
    }

    #[test]
    fn a_long_list_scrolls_instead_of_running_off_the_screen() {
        use crate::ui_test::Harness;
        // A bundle with hundreds of plug-ins (issue #163) in a 768-point-tall window.
        let mut h = Harness::new(1366.0, 768.0);
        let mut height = 0.0;
        h.settle(|ui| {
            let before = ui.cursor().top();
            scrolled(ui, |ui| {
                for n in 0..500 {
                    let _ = ui.button(format!("Plug-in {n}"));
                }
            });
            height = ui.cursor().top() - before;
        });
        assert!(
            height <= 768.0 * 0.75 + 8.0,
            "500 rows take {height} points, more than the window allows"
        );
        assert!(
            height > 300.0,
            "the list is still tall enough to use ({height})"
        );
    }

    #[test]
    fn a_short_list_is_only_as_tall_as_its_rows() {
        use crate::ui_test::Harness;
        let mut h = Harness::new(1366.0, 768.0);
        let mut height = 0.0;
        h.settle(|ui| {
            let before = ui.cursor().top();
            scrolled(ui, |ui| {
                for n in 0..3 {
                    let _ = ui.button(format!("Plug-in {n}"));
                }
            });
            height = ui.cursor().top() - before;
        });
        assert!(height < 120.0, "three rows take {height} points");
    }

    #[test]
    #[allow(deprecated)]
    fn clicking_inside_keeps_the_menu_open() {
        use crate::ui_test::Harness;
        let mut h = Harness::new(600.0, 600.0);
        let mut shown = 0;
        let frame = |ui: &mut Ui, shown: &mut u32| {
            let slot = ui.interact(
                egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(120.0, 20.0)),
                egui::Id::new("slot"),
                egui::Sense::click(),
            );
            popup(&slot).show(|ui| {
                *shown += 1;
                ui.label("A row that does nothing");
            });
        };
        h.click(egui::pos2(60.0, 30.0), |ui| frame(ui, &mut shown));
        h.settle(|ui| frame(ui, &mut shown));
        assert!(shown > 0, "the click on the slot opens the menu");
        // The row is the first of the menu, just under the slot.
        for y in [46.0, 52.0, 58.0] {
            h.click(egui::pos2(70.0, y), |ui| frame(ui, &mut shown));
        }
        shown = 0;
        h.settle(|ui| frame(ui, &mut shown));
        assert!(shown > 0, "clicking inside the menu left it open");
    }
}

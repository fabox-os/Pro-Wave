//! Menu entries whose work lives in its own module. Each module declares a [`Feature`]: the
//! menu bar asks it whether its entries can be chosen or are checked and runs them, the key
//! commands run its shortcuts, and its windows are drawn once a frame.
//!
//! `cargo xtask status` counts the entries in the `const LABELS` list of each module.
use crate::model::Project;
use crate::UiState;
use egui::KeyboardShortcut;

/// One module's menu entries. Start from [`Feature::NONE`] and set what the module needs.
pub(crate) struct Feature {
    /// The entries this module runs.
    pub labels: &'static [&'static str],
    /// The ones among them that show a check mark when on.
    pub checkable: &'static [&'static str],
    /// Whether an entry can be chosen now.
    pub enabled: fn(&str, &Project, &UiState) -> bool,
    pub checked: fn(&str, &Project, &UiState) -> bool,
    pub apply: fn(&str, &mut Project, &mut UiState),
    /// Logic's key command of an entry, if it has one here.
    pub shortcut: fn(&str) -> Option<KeyboardShortcut>,
    /// Draws the module's windows and does its per-frame work.
    pub show: fn(&egui::Context, &mut Project, &mut UiState),
}

impl Feature {
    pub const NONE: Feature = Feature {
        labels: &[],
        checkable: &[],
        enabled: |_, _, _| true,
        checked: |_, _, _| false,
        apply: |_, _, _| {},
        shortcut: |_| None,
        show: |_, _, _| {},
    };
}

/// Every module with menu entries of its own.
pub(crate) const FEATURES: &[&Feature] = &[
    &crate::lookalike::FEATURE,
    &crate::automation_lanes::FEATURE,
    &crate::automation_menu::FEATURE,
    &crate::mix_group::FEATURE,
    &crate::pre_fader::FEATURE,
    &crate::take_menu::FEATURE,
    &crate::mastering_assistant::FEATURE,
    &crate::stem_splitter::FEATURE,
    &crate::view_options::FEATURE,
    &crate::global_tracks::FEATURE,
    &crate::chord_track::FEATURE,
    &crate::arrangement_track::FEATURE,
    &crate::customize_toolbar::FEATURE,
    &crate::window_commands::FEATURE,
    &crate::goto_position::FEATURE,
    &crate::about::FEATURE,
    &crate::smart_controls::FEATURE,
    &crate::score_pane::FEATURE,
    &crate::step_pane::FEATURE,
    &crate::step_lanes::FEATURE,
    &crate::session_player::FEATURE,
    &crate::performers::FEATURE,
    &crate::smart_tempo_pane::FEATURE,
    &crate::audio_editor::FEATURE,
    &crate::mixer_window::FEATURE,
    &crate::movie::FEATURE,
    &crate::live::FEATURE,
    &crate::aria_window::FEATURE,
    &crate::close_window::FEATURE,
    &crate::templates::FEATURE,
    &crate::alternatives_ui::FEATURE,
    &crate::clean_up::FEATURE,
    &crate::consolidate::FEATURE,
    &crate::rename_project::FEATURE,
    &crate::sound_library::FEATURE,
    &crate::bounce_dialog::FEATURE,
    &crate::export_tracks::FEATURE,
    &crate::adm_export::FEATURE,
    &crate::atmos::FEATURE,
    &crate::aaf_export::FEATURE,
    // Signing needs real files: greyed out in the browser.
    #[cfg(not(target_arch = "wasm32"))]
    &crate::signing::FEATURE,
    &crate::bounce_tracks::FEATURE,
    &crate::bounce_regions::FEATURE,
    &crate::share_song::FEATURE,
    &crate::page_setup::FEATURE,
    &crate::instruments::FEATURE,
    &crate::print_project::FEATURE,
    &crate::synth_window::FEATURE,
    &crate::mpe_input::FEATURE,
    &crate::quick_access::FEATURE,
    &crate::punch::FEATURE,
    &crate::web_remote::FEATURE,
    &crate::project_audio::FEATURE,
];

/// The module that runs `label`.
pub(crate) fn of(label: &str) -> Option<&'static Feature> {
    FEATURES.iter().copied().find(|f| f.labels.contains(&label))
}

/// Whether `label` is an entry with a check mark of one of the modules.
pub(crate) fn is_checkable(label: &str) -> bool {
    FEATURES.iter().any(|f| f.checkable.contains(&label))
}

/// Draws every module's windows.
pub(crate) fn show_all(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    for f in FEATURES {
        (f.show)(ctx, p, s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_of_a_module_is_in_a_menu_and_runs_in_one_module_only() {
        let entries = crate::menus::all_entries();
        let mut seen: Vec<&str> = Vec::new();
        for f in FEATURES {
            for label in f.labels {
                assert!(entries.contains(label), "{label} is in no menu");
                assert!(!seen.contains(label), "{label} is run twice");
                seen.push(label);
            }
            for label in f.checkable {
                assert!(
                    f.labels.contains(label),
                    "{label} is not one of its entries"
                );
            }
        }
    }
}

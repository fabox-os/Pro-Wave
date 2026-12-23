//! Menu entries whose work lives in its own module. Each module declares a [`Feature`]: the
//! menu bar asks it whether its entries can be chosen or are checked and runs them, the key
//! commands run its shortcuts, and the interface draws the [`WindowId`] it names once a frame.
//!
//! `cargo xtask status` counts the entries in the `const LABELS` list of each module.
use crate::keys::Shortcut;
use crate::model::Project;
use crate::UiState;

/// A module's window and per-frame work, by name: the interface decides how to draw it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WindowId {
    QuickAccess,
    SoundLibrary,
    Mastering,
    StepEditor,
    ChordEditor,
    ExportTracks,
    Templates,
    StemSplitter,
    ShareSong,
    RenameProject,
    PrintProject,
    Signing,
    CustomizeToolbar,
    CleanUp,
    CloseWindow,
    AafExport,
    About,
    Synth,
    GotoPosition,
    BounceRegions,
    WindowCommands,
    ArrangementRename,
    Consolidate,
    Instruments,
    AudioEditor,
    WebRemote,
    BounceTracks,
    StepLanes,
    Alternatives,
    Bounce,
    Movie,
    Atmos,
    LiveLoops,
    PageSetup,
    Score,
    SmartControls,
    ProjectAudio,
    AdmExport,
}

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
    pub shortcut: fn(&str) -> Option<Shortcut>,
    /// The window the module has, if any. The interface draws it, and does the module's
    /// per-frame work with it.
    pub window: Option<WindowId>,
}

impl Feature {
    pub const NONE: Feature = Feature {
        labels: &[],
        checkable: &[],
        enabled: |_, _, _| true,
        checked: |_, _, _| false,
        apply: |_, _, _| {},
        shortcut: |_| None,
        window: None,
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

/// Draws one module's window.
pub(crate) fn draw(window: WindowId, ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    use crate::editor_pane::Pane;
    match window {
        WindowId::QuickAccess => crate::quick_access::show(ctx, p, s),
        WindowId::SoundLibrary => crate::sound_library::show(ctx, p, s),
        WindowId::Mastering => crate::mastering_assistant::show(ctx, p, s),
        WindowId::StepEditor => crate::editor_pane::window(ctx, p, s, Pane::Steps),
        WindowId::ChordEditor => crate::chord_track::editor(ctx, p, s),
        WindowId::ExportTracks => crate::export_tracks::show(ctx, p, s),
        WindowId::Templates => crate::templates::show(ctx, p, s),
        WindowId::StemSplitter => crate::stem_splitter::show(ctx, p, s),
        WindowId::ShareSong => crate::share_song::show(ctx, p, s),
        WindowId::RenameProject => crate::rename_project::show(ctx, p, s),
        WindowId::PrintProject => crate::print_project::show(ctx, p, s),
        WindowId::Signing => crate::signing::show(ctx, p, s),
        WindowId::CustomizeToolbar => crate::customize_toolbar::window(ctx, s),
        WindowId::CleanUp => crate::clean_up::show(ctx, p, s),
        WindowId::CloseWindow => crate::close_window::track(s),
        WindowId::AafExport => crate::aaf_export::show(ctx, p, s),
        WindowId::About => crate::about::window(ctx, s),
        WindowId::Synth => crate::synth_window::show(ctx, p, s),
        WindowId::GotoPosition => crate::goto_position::window(ctx, p, s),
        WindowId::BounceRegions => crate::bounce_regions::show(ctx, p, s),
        WindowId::WindowCommands => crate::window_commands::run(ctx, s),
        WindowId::ArrangementRename => crate::arrangement_track::rename_window(ctx, p, s),
        WindowId::Consolidate => crate::consolidate::show(ctx, p, s),
        WindowId::Instruments => crate::instruments::show(ctx, p, s),
        WindowId::AudioEditor => crate::audio_editor::frame(ctx, p, s),
        #[cfg(not(target_arch = "wasm32"))]
        WindowId::WebRemote => crate::web_remote::window(ctx, &mut s.remote),
        #[cfg(target_arch = "wasm32")]
        WindowId::WebRemote => {}
        WindowId::BounceTracks => crate::bounce_tracks::show(ctx, p, s),
        WindowId::StepLanes => crate::step_lanes::show(ctx, p, s),
        WindowId::Alternatives => crate::alternatives_ui::show(ctx, p, s),
        WindowId::Bounce => crate::bounce_dialog::show(ctx, p, s),
        WindowId::Movie => crate::movie_view::show(ctx, p, s),
        WindowId::Atmos => crate::atmos::window::show(ctx, p, s),
        WindowId::LiveLoops => crate::live::window::show(ctx, p, s),
        WindowId::PageSetup => crate::page_setup::show(ctx, p, s),
        WindowId::Score => crate::score_pane::frame(ctx, p, s),
        WindowId::SmartControls => crate::smart_mapping::poll(p, s),
        WindowId::ProjectAudio => crate::project_audio::window::show(ctx, p, s),
        WindowId::AdmExport => crate::adm_export::show(ctx, p, s),
    }
}

/// Draws every module's windows, in the order of [`FEATURES`].
pub(crate) fn show_all(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    for window in FEATURES.iter().filter_map(|f| f.window) {
        draw(window, ctx, p, s);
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

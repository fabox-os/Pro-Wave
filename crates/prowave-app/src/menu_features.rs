//! The interface of [`prowave_studio::menu_features`].
pub(crate) use prowave_studio::menu_features::*;

use crate::model::Project;
use crate::UiState;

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

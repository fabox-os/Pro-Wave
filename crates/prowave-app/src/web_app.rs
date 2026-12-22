//! The app as the browser runs it. No audio device, MIDI ports, recovery copies or control
//! interface of its own: the audio worklet makes the sound (see `web`). Also built for the
//! tests, so that a new field of [`App`] is noticed on the desktop.
use crate::model::Project;
use crate::{file_commands, undo, App, UiState};

/// The settings this browser kept from before the page was loaded.
#[cfg(target_arch = "wasm32")]
pub(crate) fn restore(app: &mut App) {
    app.ui.ui_scale = crate::ui_scale::load();
    app.ui.toolbar = crate::customize_toolbar::load();
    app.ui.low_latency = crate::low_latency::LowLatency::load();
    app.ui.quick_access = crate::quick_access::QuickAccess::load();
    crate::keys::load_saved();
}

pub(crate) fn app(project: Project) -> App {
    App {
        saved: file_commands::content(&project),
        semaphore: crate::semaphore::Semaphore::default(),
        tidemark: crate::tidemark::Tidemark::off(),
        history: undo::History::new(&project),
        project,
        ui: UiState::new(),
        sync: None,
        bounce: None,
        region_bounce: None,
        path: None,
        native_menu: None,
        bench: None,
        shots: None,
        shot: None,
        shot_exit: Default::default(),
        frames_since_record: 0,
        midi: None,
        midi_out: None,
        mtc_in: None,
        clock_in: crate::clock_in::ClockIn::default(),
        clock_follow: crate::clock_follow::ClockFollower::default(),
        chase: crate::mtc_in::Chase::default(),
        updater: crate::updater::Updater::new(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_browser_app_has_no_devices_and_no_unsaved_changes() {
        let app = super::app(crate::model::Project::empty());
        assert!(app.sync.is_none() && app.midi.is_none() && app.midi_out.is_none());
        assert_eq!(crate::file_commands::content(&app.project), app.saved);
    }
}

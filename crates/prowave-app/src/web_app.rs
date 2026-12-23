//! The app as the browser runs it. No audio device, MIDI ports, recovery copies or control
//! interface of its own: the audio worklet makes the sound (see `web`). Also built for the
//! tests, so that a new field of [`App`] is noticed on the desktop.
use crate::model::Project;
use crate::{App, Session};

/// The settings this browser kept from before the page was loaded.
#[cfg(target_arch = "wasm32")]
pub(crate) fn restore(app: &mut App) {
    let ui = &mut app.session.ui;
    ui.ui_scale = crate::ui_scale::load();
    ui.toolbar = crate::customize_toolbar::load();
    ui.low_latency = crate::low_latency::LowLatency::load();
    ui.quick_access = crate::quick_access::QuickAccess::load();
    crate::keys::load_saved();
}

pub(crate) fn app(project: Project) -> App {
    App {
        session: Session::new(project, env!("CARGO_PKG_VERSION")),
        native_menu: None,
        bench: None,
        shots: None,
        shot: None,
        shot_exit: Default::default(),
        updater: crate::updater::Updater::new(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_browser_app_has_no_devices_and_no_unsaved_changes() {
        let app = super::app(crate::model::Project::empty()).session;
        assert!(app.sync.is_none() && app.midi.is_none() && app.midi_out.is_none());
        assert_eq!(crate::file_commands::content(&app.project), app.saved);
    }
}

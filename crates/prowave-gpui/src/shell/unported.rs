//! The windows and views the egui app has that the shell cannot show yet. A command that opens
//! one says so in the status line, and the window is closed again: nothing is left open unseen,
//! and nothing happens silently.

use prowave_document::i18n::{tr, trf};
use prowave_studio::{global_tracks, Bottom, ViewState};

/// A window or view: whether the view state asks for it, and how to take the request back.
struct Gap {
    name: &'static str,
    open: fn(&ViewState) -> bool,
    close: fn(&mut ViewState),
}

macro_rules! flag {
    ($name:literal, $($field:ident).+) => {
        Gap {
            name: $name,
            open: |s| s.$($field).+,
            close: |s| s.$($field).+ = false,
        }
    };
}

macro_rules! option {
    ($name:literal, $($field:ident).+) => {
        Gap {
            name: $name,
            open: |s| s.$($field).+.is_some(),
            close: |s| s.$($field).+ = None,
        }
    };
}

macro_rules! gap {
    ($name:literal, $open:expr, $close:expr) => {
        Gap {
            name: $name,
            open: $open,
            close: $close,
        }
    };
}

const GAPS: &[Gap] = &[
    option!("Plug-in window", mixer.fx_window),
    option!("Automation editor", mixer.auto_editor.track),
    flag!("Key Commands", key_commands.open),
    flag!("MIDI FX", show_midi_fx),
    option!("Project Settings", settings_tab),
    flag!("Colors", show_colors),
    flag!("Groups", show_groups),
    flag!("Undo History", show_undo_history),
    option!("Drum Machine", show_drum_machine),
    option!("Deepwater", show_deepwater),
    option!("Sampler", instruments.sampler),
    option!("Quick Sampler", instruments.quick),
    option!("Drum Kit Designer", instruments.kit),
    flag!("Lantern", lantern.open),
    flag!("Tidegauge", tidegauge.open),
    flag!("Chartroom", chartroom.open),
    flag!("Skimmer", skimmer.open),
    flag!("Onyx Drum Vault", shelf.open),
    flag!("Capstone", capstone.open),
    flag!("Flex Editor", crest.open),
    gap!("Musical Typing", |s| s.typing.open, |s| {
        s.typing.open = false;
        s.typing.release_all();
    }),
    flag!("Ripplegrid", ripple.open),
    flag!("MIDI Transform", transform.open),
    option!("SysEx", sysex_entry),
    flag!("Quick Help", show_quick_help),
    flag!("Aria", aria.open),
    flag!("Customize Toolbar…", toolbar.customizing),
    flag!("Toolbar", show_toolbar),
    flag!("Library", show_library),
    option!("Browsers", browser.open),
    flag!("Project Audio", browser.project_audio.open),
    option!("Project Audio", browser.project_audio.request),
    gap!(
        "Project Alternatives",
        |s| s.file_menu.alternatives.list_open() || s.file_menu.alternatives.ask.is_some(),
        |s| {
            s.file_menu.alternatives.close_list();
            s.file_menu.alternatives.ask = None;
        }
    ),
    option!("Project Signature…", file_menu.signing.dialog),
    gap!("Spectrogram", |s| s.lookout.is_open(), |s| s
        .lookout
        .close()),
    gap!("Sound Library", |s| s.file_menu.library.is_open(), |s| {
        s.file_menu.library.close()
    }),
    option!("Templates", file_menu.template.window),
    option!("Rename Project…", file_menu.rename.window),
    option!("Share", file_menu.share.dialog),
    option!("Print", file_menu.print.dialog),
    option!("Page Setup", file_menu.page.dialog),
    flag!("Bounce in Place", file_menu.in_regions.asked),
    // It renders in a window of its own: started by a key, it is stopped again.
    gap!(
        "Bounce and Join",
        |s| s.file_menu.in_regions.running.is_some(),
        |s| s.file_menu.in_regions.running = None
    ),
    option!("Bounce in Place", file_menu.in_regions.dialog),
    option!("Bounce in Place", file_menu.in_place.dialog),
    option!("Export", file_menu.export.dialog),
    option!("Consolidate", file_menu.consolidate.choice),
    option!("Clean Up", file_menu.clean_up.window),
    option!("Bounce", file_menu.bounce.window),
    flag!("Dolby Atmos", file_menu.atmos.settings),
    option!("3D Object Panner", file_menu.atmos.panner),
    option!("AAF Export", file_menu.aaf.dialog),
    option!("ADM Export", file_menu.adm.dialog),
    option!("Stem Splitter", stems.target),
    flag!("Mastering", mastering.open),
    flag!("Video", movie.window),
    flag!("Video", movie.pick),
    option!("Video", movie.ask),
    option!("Inkwave", inkwave.dialog),
    flag!("Inkwave", inkwave.pick),
    option!("Go to Position", goto),
    flag!("Web Remote", remote.open),
    option!("Track settings", track_dialog),
    flag!("Track Stack", stack_dialog.open),
    flag!("Automation Quick Access", quick_access.open),
    flag!("Live Loops", live.open),
    flag!("Mixer window", mixer_window.open),
    flag!("Score Editor", editors.score),
    flag!("Step Sequencer", editors.steps),
    flag!("Audio Track Editor", editors.audio),
    flag!("Step Lanes", step_lanes.open),
    option!("Automation lanes", auto_lanes.shown),
    gap!("Global Tracks", global_tracks::any, global_tracks::toggle),
    flag!("Step Input Keyboard", key_commands.memory.step_input.open),
    option!("Rename", key_commands.memory.naming),
    option!("Rename Region", tracks.tools.renaming),
    option!("Piano Roll editing", piano.command),
    option!("Project Chooser", chooser),
];

/// Takes back every request for something the shell cannot show and says in the status line
/// what the first was. The Plugin Manager, the Rename Track window and the New Track dialog have
/// their own stand-ins and must be taken before this.
pub(super) fn report(s: &mut ViewState) {
    let mut named = None;
    for gap in GAPS {
        if (gap.open)(s) {
            (gap.close)(s);
            named.get_or_insert(gap.name);
        }
    }
    // An editor docked in the bottom pane that is not ported.
    if let Bottom::Pane(pane) = s.bottom {
        s.bottom = Bottom::Mixer;
        named.get_or_insert(pane.title());
    }
    if let Some(name) = named {
        s.status = Some(trf("{} is not available in this version yet", &[&tr(name)]));
    }
    // The About window's first line.
    if std::mem::take(&mut s.show_about) {
        s.status = Some(format!("Pro Wave {}", env!("CARGO_PKG_VERSION")));
    }
    // The import itself said what it did; only its report window is missing.
    s.logicx_report = None;
}

/// What a new session has open that the shell cannot show.
pub(super) fn close_at_start(s: &mut ViewState) {
    s.show_library = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_session_asks_for_nothing_the_shell_lacks() {
        let mut s = ViewState::new();
        close_at_start(&mut s);
        for gap in GAPS {
            assert!(!(gap.open)(&s), "{}", gap.name);
        }
        report(&mut s);
        assert_eq!(s.status, None);
    }

    #[test]
    fn a_window_asked_for_is_taken_back_and_named() {
        let mut s = ViewState::new();
        close_at_start(&mut s);
        s.show_colors = true;
        s.bottom = Bottom::Pane(prowave_studio::editor_pane::Pane::SmartControls);
        report(&mut s);
        assert!(!s.show_colors);
        assert_eq!(s.bottom, Bottom::Mixer);
        assert_eq!(
            s.status.as_deref(),
            Some("Colors is not available in this version yet")
        );
    }
}

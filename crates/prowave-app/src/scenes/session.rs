//! The fixed projects the scenes photograph: the same at every run, and nothing of the computer
//! the pictures are taken on.

use std::rc::Rc;

use prowave_document::model::{Project, TrackKind};
use prowave_studio::mixer::MixerView;
use prowave_studio::plugin_list::Entry;
use prowave_studio::plugin_ui_prefs::PluginUiMode;
use prowave_studio::session::Session;
use prowave_studio::Bottom;

use crate::shell::PluginSource;

pub(super) fn over(project: Project) -> Session {
    let mut session = Session::new(project, env!("CARGO_PKG_VERSION"));
    // No server for other programs, and no remembered settings.
    session.ui.control_on = false;
    // The Library is open in a new session; the pictures of the other areas are without it.
    session.ui.show_library = false;
    session.ui.mixer = MixerView::with_plugin_ui(PluginUiMode::Sliders);
    session
}

/// A new project with one audio track.
pub fn session() -> Session {
    let mut project = Project::empty();
    project.tracks.clear();
    project.add_track(TrackKind::Audio);
    project.selected_track = 0;
    over(project)
}

/// The same with the Piano Roll in the bottom pane.
pub(super) fn editor() -> Session {
    let mut session = session();
    session.ui.bottom = Bottom::PianoRoll;
    session
}

/// The demo song with `more` audio tracks, markers and notes, both right panes open.
pub(super) fn song(more: usize) -> Session {
    let mut project = Project::demo();
    for _ in 0..more {
        project.add_track(TrackKind::Audio);
    }
    for (bar, name) in [(0.0, "Intro"), (8.0, "Verse 1"), (16.0, "Chorus")] {
        let at = project.add_marker(project.bar_to_beats(bar));
        project.markers[at].name = name.to_string();
    }
    project.notes = "Verse 2: bring the pad in one bar later.\n\n\
                     Mix notes\n- less low end on the kick\n- automate the send of the lead in \
                     the chorus, and check it against the reference in mono."
        .to_string();
    let played = project
        .tracks
        .iter()
        .position(|t| t.kind != TrackKind::Audio && !t.regions.is_empty());
    let mut session = over(project);
    if let Some(track) = played {
        session.project.selected_track = track;
        session.ui.tracks.selected = Some((track, 0));
    }
    session.ui.show_lists = true;
    session.ui.show_notes = true;
    session
}

/// A made-up catalog for the Plugin Manager.
pub fn plugins() -> PluginSource {
    const KINDS: [&str; 10] = [
        "Compressor",
        "Equalizer",
        "Reverb",
        "Delay",
        "Chorus",
        "Limiter",
        "Gate",
        "Saturator",
        "Phaser",
        "Analyzer",
    ];
    const FORMATS: [&str; 4] = ["CLAP", "VST3", "LV2", "LADSPA"];
    const VENDORS: [&str; 8] = [
        "Aurora Audio",
        "Basalt DSP",
        "Cirrus Labs",
        "Delta Tone",
        "Ember Works",
        "Fathom",
        "Granite",
        "Harbor Sound",
    ];
    let mut entries: Vec<Entry> = (0..2_000_usize)
        .map(|i| Entry {
            name: format!("{} {}", KINDS[i * 7 % KINDS.len()], i + 1),
            format: FORMATS[i * 3 % FORMATS.len()].to_string(),
            vendor: VENDORS[i / 9 % VENDORS.len()].to_string(),
            latency: ((i * 97 % 11) * 64).to_string(),
            hosted: None,
        })
        .collect();
    entries.sort_by(|a, b| (&a.vendor, &a.name).cmp(&(&b.vendor, &b.name)));
    Rc::new(move || entries.clone())
}

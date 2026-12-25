//! Which floating windows the shell has: their names, titles, sizes and how they close.

use gpui::SharedString;
use prowave_document::i18n::{tr, trf};
use prowave_studio::editor_pane::Pane;
use prowave_studio::ViewState;

use super::{instruments, midi_fx, plugins, special, DialogKind, FileWindow};

/// Which floating window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelKind {
    /// A plug-in window, by its key in `MixerView::plugin_windows`. Opened and closed by
    /// `shell::plugins`, not by the other windows' rules, so it is not in [`PanelKind::ALL`].
    Plugin(u32),
    /// An instrument window, opened and closed by `shell::instruments` as the plug-in windows
    /// are by theirs.
    Instrument(instruments::Window),
    Mixer,
    Panner,
    Atmos,
    Groups,
    PianoRoll,
    Score,
    StepSequencer,
    AudioEditor,
    SmartTempo,
    FlexEditor,
    StepEditor,
    StepInput,
    ChordEditor,
    Automation,
    GoToPosition,
    QuickAccess,
    CustomizeToolbar,
    QuickHelp,
    ProjectAudio,
    Skimmer,
    DrumVault,
    SoundLibrary,
    Transform,
    /// The MIDI FX of the selected track.
    MidiFx,
    /// Add SysEx, of the Event list.
    SysEx,
    /// Project Settings, Key Commands and the windows about tracks.
    Dialog(DialogKind),
    /// A special tool window (`shell::special`).
    Tool(special::Tool),
    /// About, Project Alternatives, the update window and the like.
    File(FileWindow),
}

impl PanelKind {
    pub const ALL: [PanelKind; 37] = [
        PanelKind::Mixer,
        PanelKind::Panner,
        PanelKind::Atmos,
        PanelKind::Groups,
        PanelKind::PianoRoll,
        PanelKind::Score,
        PanelKind::StepSequencer,
        PanelKind::AudioEditor,
        PanelKind::SmartTempo,
        PanelKind::FlexEditor,
        PanelKind::StepEditor,
        PanelKind::StepInput,
        PanelKind::ChordEditor,
        PanelKind::Automation,
        PanelKind::GoToPosition,
        PanelKind::QuickAccess,
        PanelKind::CustomizeToolbar,
        PanelKind::QuickHelp,
        PanelKind::ProjectAudio,
        PanelKind::Skimmer,
        PanelKind::DrumVault,
        PanelKind::SoundLibrary,
        PanelKind::Transform,
        PanelKind::MidiFx,
        PanelKind::SysEx,
        PanelKind::Dialog(DialogKind::Settings),
        PanelKind::Dialog(DialogKind::RecordingDelay),
        PanelKind::Dialog(DialogKind::KeyCommands),
        PanelKind::Dialog(DialogKind::RenameTrack),
        PanelKind::Dialog(DialogKind::TrackColor),
        PanelKind::Dialog(DialogKind::TrackIcon),
        PanelKind::Dialog(DialogKind::TrackHeader),
        PanelKind::Dialog(DialogKind::Colors),
        PanelKind::File(FileWindow::About),
        PanelKind::File(FileWindow::Alternatives),
        PanelKind::File(FileWindow::LogicImport),
        PanelKind::File(FileWindow::Update),
    ];

    /// Those of [`PanelKind::ALL`] and the special tool windows.
    pub(super) fn every() -> impl Iterator<Item = PanelKind> {
        let tools = special::Tool::ALL.map(PanelKind::Tool);
        Self::ALL.into_iter().chain(tools)
    }

    /// What the panel is known by.
    pub fn id(self) -> SharedString {
        match self {
            PanelKind::Plugin(key) => plugins::panel_id(key).into(),
            PanelKind::Instrument(window) => window.id().into(),
            PanelKind::Mixer => "mixer".into(),
            PanelKind::Panner => "panner".into(),
            PanelKind::Atmos => "atmos".into(),
            PanelKind::Groups => "groups".into(),
            PanelKind::PianoRoll => "piano-window".into(),
            PanelKind::Score => "score-editor-window".into(),
            PanelKind::StepSequencer => "step-sequencer-window".into(),
            PanelKind::AudioEditor => "audio-editor-window".into(),
            PanelKind::SmartTempo => "smart-tempo-window".into(),
            PanelKind::FlexEditor => "flex-editor".into(),
            PanelKind::StepEditor => "step-editor-window".into(),
            PanelKind::StepInput => "step-input".into(),
            PanelKind::ChordEditor => "chord-editor".into(),
            PanelKind::Automation => "automation-editor".into(),
            PanelKind::GoToPosition => "goto-position".into(),
            PanelKind::QuickAccess => "quick-access".into(),
            PanelKind::CustomizeToolbar => "customize-toolbar".into(),
            PanelKind::QuickHelp => "quick-help".into(),
            PanelKind::ProjectAudio => "project-audio".into(),
            PanelKind::Skimmer => "skimmer".into(),
            PanelKind::DrumVault => "drum-vault".into(),
            PanelKind::SoundLibrary => "sound-library".into(),
            PanelKind::Transform => "midi-transform".into(),
            PanelKind::MidiFx => "midi-fx".into(),
            PanelKind::SysEx => "sysex".into(),
            PanelKind::Dialog(kind) => kind.id().into(),
            PanelKind::Tool(tool) => tool.id().into(),
            PanelKind::File(which) => which.id().into(),
        }
    }

    /// The window's title while the view state asks for it, `None` when it does not.
    pub(super) fn wanted(
        self,
        p: &prowave_document::model::Project,
        s: &ViewState,
    ) -> Option<String> {
        match self {
            PanelKind::Plugin(_) | PanelKind::Instrument(_) => None,
            PanelKind::Mixer => s.mixer_window.open.then(|| trf("{} - Mixer", &[&p.name])),
            PanelKind::Panner => {
                let t = p.tracks.get(s.file_menu.atmos.panner?)?;
                prowave_studio::atmos::placeable(t).then(|| trf("3D Object Panner: {}", &[&t.name]))
            }
            PanelKind::Atmos => s
                .file_menu
                .atmos
                .settings
                .then(|| tr("Dolby Atmos").to_string()),
            PanelKind::Groups => s.show_groups.then(|| tr("Edit Groups…").to_string()),
            PanelKind::PianoRoll => s
                .editors
                .piano
                .then(|| format!("{} - {}", p.name, tr("Piano Roll"))),
            PanelKind::Score => s
                .editors
                .score
                .then(|| format!("{} - {}", p.name, tr("Score Editor"))),
            PanelKind::StepSequencer => s.editors.steps.then(|| Pane::Steps.title().to_string()),
            PanelKind::AudioEditor => s
                .editors
                .audio
                .then(|| Pane::AudioEditor.title().to_string()),
            PanelKind::SmartTempo => {
                let e = &s.tracks.tempo_editor;
                (e.window && e.target.is_some()).then(|| Pane::SmartTempo.title().to_string())
            }
            PanelKind::FlexEditor => s.crest.open.then(|| "Crest".to_string()),
            PanelKind::StepEditor => s.step_lanes.open.then(|| tr("Step Editor").to_string()),
            PanelKind::StepInput => s
                .key_commands
                .memory
                .step_input
                .open
                .then(|| tr("Step Input Keyboard").to_string()),
            PanelKind::ChordEditor => s
                .chords
                .editing
                .filter(|&i| i < p.chords.len())
                .map(|_| tr("Edit Chord").to_string()),
            PanelKind::Automation => {
                let t = p.tracks.get(s.mixer.auto_editor.track?)?;
                Some(trf("Automation: {}", &[&t.name]))
            }
            PanelKind::GoToPosition => s.goto.as_ref().map(|_| tr("Go to Position").to_string()),
            PanelKind::QuickAccess => s
                .quick_access
                .open
                .then(|| tr("Automation Quick Access").to_string()),
            PanelKind::CustomizeToolbar => s
                .toolbar
                .customizing
                .then(|| tr("Customize Toolbar").to_string()),
            PanelKind::QuickHelp => s.show_quick_help.then(|| tr("Quick Help").to_string()),
            PanelKind::ProjectAudio => s
                .browser
                .project_audio
                .open
                .then(|| tr("Project Audio").to_string()),
            PanelKind::Skimmer => s.skimmer.open.then(|| tr("Skimmer").to_string()),
            PanelKind::DrumVault => s.shelf.open.then(|| tr("Onyx Drum Vault").to_string()),
            PanelKind::SoundLibrary => s
                .file_menu
                .library
                .is_open()
                .then(|| tr("Sound Library Manager").to_string()),
            PanelKind::Transform => s.transform.open.then(|| tr("MIDI Transform").to_string()),
            PanelKind::MidiFx => {
                let t = p.tracks.get(p.selected_track)?;
                s.show_midi_fx.then(|| midi_fx::title(&t.name))
            }
            PanelKind::SysEx => s.sysex_entry.as_ref().map(|_| tr("Add SysEx").to_string()),
            PanelKind::Dialog(kind) => kind.wanted(s),
            PanelKind::Tool(tool) => tool.wanted(s),
            PanelKind::File(which) => which.wanted(s),
        }
    }

    /// The window was closed: the view state no longer asks for it.
    pub(super) fn closed(self, s: &mut ViewState) {
        match self {
            PanelKind::Plugin(key) => {
                s.mixer.plugin_windows.close(key, &mut s.mixer.fx_window);
            }
            // Closed by `Shell::instrument_closed`, which needs the whole session.
            PanelKind::Instrument(_) => {}
            PanelKind::Mixer => s.mixer_window.open = false,
            PanelKind::Panner => s.file_menu.atmos.panner = None,
            PanelKind::Atmos => s.file_menu.atmos.settings = false,
            PanelKind::Groups => s.show_groups = false,
            PanelKind::PianoRoll => {
                s.editors.piano = false;
                s.editors.piano_focused = false;
            }
            PanelKind::Score => s.editors.score = false,
            PanelKind::StepSequencer => s.editors.steps = false,
            PanelKind::AudioEditor => s.editors.audio = false,
            PanelKind::SmartTempo => prowave_studio::smart_tempo_editor::actions::close_window(s),
            PanelKind::FlexEditor => {
                s.crest.open = false;
                s.crest.put_drag(None);
            }
            PanelKind::StepEditor => s.step_lanes.open = false,
            PanelKind::StepInput => s.key_commands.memory.step_input.open = false,
            PanelKind::ChordEditor => s.chords.editing = None,
            PanelKind::Automation => s.mixer.auto_editor.close(),
            PanelKind::GoToPosition => s.goto = None,
            PanelKind::QuickAccess => s.quick_access.close(),
            PanelKind::CustomizeToolbar => s.toolbar.customizing = false,
            PanelKind::QuickHelp => s.show_quick_help = false,
            PanelKind::ProjectAudio => s.browser.project_audio.open = false,
            PanelKind::Skimmer => s.skimmer.open = false,
            PanelKind::DrumVault => s.shelf.open = false,
            PanelKind::SoundLibrary => s.file_menu.library.close(),
            PanelKind::Transform => s.transform.open = false,
            PanelKind::MidiFx => s.show_midi_fx = false,
            PanelKind::SysEx => s.sysex_entry = None,
            PanelKind::Dialog(kind) => kind.closed(s),
            PanelKind::Tool(tool) => tool.closed(s),
            PanelKind::File(which) => which.closed(s),
        }
    }

    /// The content size in points, and the least.
    pub(super) fn size(self, mixer_h: f32) -> ((f32, f32), (f32, f32)) {
        match self {
            // Never asked: a plug-in window has the size of what it shows.
            PanelKind::Plugin(_) => ((600.0, 420.0), (320.0, 200.0)),
            // An instrument window is given its size as it opens.
            PanelKind::Instrument(_) => ((600.0, 420.0), (320.0, 130.0)),
            PanelKind::Mixer => ((760.0, mixer_h.max(560.0)), (420.0, mixer_h.min(560.0))),
            PanelKind::Panner => ((300.0, 620.0), (280.0, 300.0)),
            PanelKind::Atmos => ((440.0, 500.0), (380.0, 300.0)),
            PanelKind::Groups => ((680.0, 300.0), (660.0, 160.0)),
            PanelKind::PianoRoll => ((960.0, 560.0), (600.0, 320.0)),
            PanelKind::Score => ((920.0, 420.0), (520.0, 260.0)),
            PanelKind::StepSequencer => ((920.0, 340.0), (640.0, 240.0)),
            PanelKind::AudioEditor => ((920.0, 340.0), (520.0, 260.0)),
            PanelKind::SmartTempo => ((680.0, 340.0), (520.0, 300.0)),
            PanelKind::FlexEditor => ((760.0, 420.0), (480.0, 260.0)),
            PanelKind::StepEditor => ((640.0, 460.0), (460.0, 240.0)),
            PanelKind::StepInput => ((600.0, 150.0), (600.0, 150.0)),
            PanelKind::ChordEditor => ((250.0, 190.0), (250.0, 190.0)),
            PanelKind::Automation => ((680.0, 260.0), (600.0, 260.0)),
            PanelKind::GoToPosition => ((264.0, 112.0), (264.0, 112.0)),
            PanelKind::QuickAccess => ((320.0, 136.0), (320.0, 136.0)),
            PanelKind::CustomizeToolbar => ((260.0, 440.0), (240.0, 200.0)),
            PanelKind::QuickHelp => ((340.0, 250.0), (300.0, 200.0)),
            PanelKind::ProjectAudio => ((460.0, 440.0), (360.0, 240.0)),
            PanelKind::Skimmer => ((360.0, 260.0), (340.0, 250.0)),
            PanelKind::DrumVault => ((760.0, 640.0), (560.0, 420.0)),
            PanelKind::SoundLibrary => ((520.0, 400.0), (420.0, 240.0)),
            PanelKind::Transform => ((652.0, 440.0), (480.0, 260.0)),
            PanelKind::MidiFx => ((470.0, 460.0), (360.0, 160.0)),
            PanelKind::SysEx => ((340.0, 160.0), (300.0, 160.0)),
            PanelKind::Dialog(kind) => kind.size(),
            PanelKind::Tool(tool) => tool.size(),
            PanelKind::File(which) => which.size(),
        }
    }
}

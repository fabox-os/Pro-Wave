//! The shell's floating windows (the Mixer, the 3D Object Panner, Dolby Atmos, Edit Groups, the
//! editors, MIDI Transform, MIDI FX and the small windows):
//! one view that draws its part of the shell's session, with its own menus and keyboard.

use gpui::{
    div, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, UniformListScrollHandle, Window,
};
use prowave_document::i18n::{tr, trf};
use prowave_studio::editor_pane::Pane;
use prowave_studio::ViewState;
use prowave_ui_kit::{dp, MenuHost, Metrics, Target, TextField, Theme, FONT_FAMILY};

use super::choices::Choice;
use super::layout::Layout;
use super::toolbars::Toolbar;
use super::{
    atmos, audio, automation_editor, chord_editor, dialogs, editors, groups, media, midi_fx, mixer,
    piano, plugins, score, special, step_lanes, steps, sysex, tempo, tool_windows, transform,
    DialogKind, Look, PanelWindow, Scrolls, Shell,
};

/// Which floating window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelKind {
    /// A plug-in window, by its key in `MixerView::plugin_windows`. Opened and closed by
    /// `shell::plugins`, not by the other windows' rules, so it is not in [`PanelKind::ALL`].
    Plugin(u32),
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
}

impl PanelKind {
    pub const ALL: [PanelKind; 33] = [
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
        }
    }

    /// The window's title while the view state asks for it, `None` when it does not.
    pub(super) fn wanted(
        self,
        p: &prowave_document::model::Project,
        s: &ViewState,
    ) -> Option<String> {
        match self {
            PanelKind::Plugin(_) => None,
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
        }
    }

    /// The window was closed: the view state no longer asks for it.
    pub(super) fn closed(self, s: &mut ViewState) {
        match self {
            PanelKind::Plugin(key) => {
                s.mixer.plugin_windows.close(key, &mut s.mixer.fx_window);
            }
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
        }
    }

    /// The content size in points, and the least.
    pub(super) fn size(self, mixer_h: f32) -> ((f32, f32), (f32, f32)) {
        match self {
            // Never asked: a plug-in window has the size of what it shows.
            PanelKind::Plugin(_) => ((600.0, 420.0), (320.0, 200.0)),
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
        }
    }
}

/// The content of one of the floating windows.
pub struct ShellPanel {
    shell: Entity<Shell>,
    kind: PanelKind,
    focus: FocusHandle,
    host: Entity<MenuHost>,
    scrolls: Scrolls,
    choice_targets: [Target; Choice::ALL.len()],
    toolbar_targets: [Target; Toolbar::ALL.len()],
    /// The name fields of Edit Groups, or the one of the chord editor, the MIDI Transform
    /// window or Add SysEx.
    pub(super) fields: Vec<(Entity<TextField>, Subscription)>,
    /// The code editors of the MIDI FX window.
    pub(super) scripts: Vec<midi_fx::Script>,
    /// Whether a plug-in window's name field was showing, so that it takes the focus once.
    pub(super) naming: bool,
    /// The figure of a tap that is being typed, so that its field takes the focus once.
    pub(super) typing: Option<prowave_studio::fxp_delay_designer::TapField>,
    /// Where the parameter rows of a hosted plug-in's Controls are scrolled.
    pub(super) rows: UniformListScrollHandle,
}

impl ShellPanel {
    pub fn new(kind: PanelKind, shell: Entity<Shell>, cx: &mut Context<Self>) -> Self {
        cx.observe(&shell, |_, _, cx| cx.notify()).detach();
        Self {
            shell,
            kind,
            focus: cx.focus_handle(),
            host: cx.new(|_| MenuHost::default()),
            scrolls: Scrolls::default(),
            choice_targets: Default::default(),
            toolbar_targets: Default::default(),
            fields: Vec::new(),
            scripts: Vec::new(),
            naming: false,
            typing: None,
            rows: UniformListScrollHandle::new(),
        }
    }

    pub(super) fn shell(&self) -> &Entity<Shell> {
        &self.shell
    }

    /// Where this window's menus open.
    pub fn menu_host(&self) -> &Entity<MenuHost> {
        &self.host
    }

    /// Scrolls the Mixer's strips across, in points from the first.
    pub fn scroll_to(&mut self, across: f32, window: &Window) {
        let point = f32::from(window.rem_size()) / 16.0;
        let x = gpui::px(-across.max(0.0) * point);
        self.scrolls.mixer.set_offset(gpui::point(x, gpui::px(0.0)));
    }
}

impl Render for ShellPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, m) = (*cx.global::<Theme>(), *cx.global::<Metrics>());
        let point = f32::from(window.rem_size()) / 16.0;
        let handle = window.window_handle();
        let panel = PanelWindow {
            window: handle,
            host: self.host.clone(),
            focus: self.focus.clone(),
        };
        // A window of the desktop has its own menus and keys; a box over the main window
        // shares the main window's.
        let own = self.shell.update(cx, |shell, _| shell.set_panel(panel));
        let size = match own {
            true => window.viewport_size(),
            false => self.shell.read(cx).panel_box(self.kind, cx),
        };
        let (width, height) = (
            f32::from(size.width) / point,
            f32::from(size.height) / point,
        );
        match self.kind {
            PanelKind::Plugin(key) => {
                self.follow_plugin_fields(key, window, cx);
                self.follow_tap_field(key, window, cx);
            }
            PanelKind::Groups => self.follow_groups(window, cx),
            PanelKind::ChordEditor => self.follow_chord(window, cx),
            PanelKind::GoToPosition => self.follow_goto(window, cx),
            PanelKind::Transform => self.follow_transform(window, cx),
            PanelKind::MidiFx => self.follow_midi_fx(window, cx),
            PanelKind::SysEx => self.follow_sysex(window, cx),
            PanelKind::Dialog(kind) => self.follow_dialog(kind, window, cx),
            _ => {}
        }
        let shell = self.shell.read(cx);
        let look = Look {
            theme,
            m,
            layout: Layout {
                main_w: width,
                inspector: false,
                pane_h: height,
                height,
                ..Layout::new(width, height, &m)
            },
            session: &shell.session,
            meters: &shell.meters,
            shell: self.shell.clone(),
            window: handle,
            point,
            scrolls: &self.scrolls,
            tracks: &shell.tracks,
            piano: &shell.piano,
            score: &shell.score,
            editors: &shell.editors,
            rename: shell.rename.as_ref(),
            plugins: &shell.plugins,
            editor_h: 0.0,
            targets: (&self.choice_targets, &self.toolbar_targets),
        };
        let content = match self.kind {
            PanelKind::Plugin(key) => plugins::content(&look, key, self, (width, height)),
            PanelKind::Mixer => mixer::content(&look, cx, width, height),
            PanelKind::Panner => atmos::panner(&look),
            PanelKind::Atmos => atmos::settings(&look, cx),
            PanelKind::Groups => groups::content(&look, &self.fields, cx),
            PanelKind::PianoRoll => {
                div().child(piano::editor(&look, piano::Surface::Window, height))
            }
            PanelKind::Score => div().flex().flex_col().h(dp(height)).child(score::editor(
                &look,
                piano::Surface::Window,
                None,
            )),
            PanelKind::StepSequencer => div()
                .flex()
                .flex_col()
                .h(dp(height))
                .child(steps::editor(&look, editors::Surface::Window)),
            PanelKind::AudioEditor => div()
                .flex()
                .flex_col()
                .h(dp(height))
                .child(audio::editor(&look, editors::Surface::Window)),
            PanelKind::SmartTempo => div()
                .flex()
                .flex_col()
                .h(dp(height))
                .child(tempo::window(&look)),
            PanelKind::FlexEditor => div()
                .flex()
                .flex_col()
                .h(dp(height))
                .child(audio::flex(&look)),
            PanelKind::StepEditor => div()
                .flex()
                .flex_col()
                .h(dp(height))
                .child(step_lanes::content(&look)),
            PanelKind::StepInput => piano::step_content(&look),
            PanelKind::ChordEditor => chord_editor::content(&look, self),
            PanelKind::Automation => automation_editor::content(&look),
            PanelKind::GoToPosition => tool_windows::goto(&look, self),
            PanelKind::QuickAccess => tool_windows::quick_access(&look),
            PanelKind::CustomizeToolbar => tool_windows::customize(&look, cx),
            PanelKind::QuickHelp => tool_windows::quick_help(),
            PanelKind::ProjectAudio => media::pool(&look, self),
            PanelKind::Skimmer => media::skimmer(&look),
            PanelKind::DrumVault => media::vault(&look, self),
            PanelKind::SoundLibrary => media::sounds(&look, self),
            PanelKind::Transform => transform::content(&look, self, cx),
            PanelKind::MidiFx => midi_fx::content(&look, self, cx),
            PanelKind::SysEx => sysex::content(&look, self),
            PanelKind::Dialog(kind) => {
                dialogs::content(&look, kind, shell.typing_figure.as_ref(), self)
            }
            PanelKind::Tool(tool) => special::content(&look, tool, self, (width, height), cx),
        };
        let root = div()
            .flex()
            .flex_col()
            .w_full()
            .h(dp(height))
            .font_family(FONT_FAMILY)
            .text_size(dp(m.text))
            .line_height(dp(m.text * 1.3))
            .text_color(theme.text)
            .bg(theme.mixer_bg)
            .child(content);
        if !own {
            return root;
        }
        // The window's root takes the focus as it opens: keys are heard here only while this
        // element or one in it has it.
        // A name field just put over a track's name has the focus before it is drawn.
        let naming = self.shell.read(cx).rename.as_ref().is_some_and(|r| {
            r.window == handle && r.field.read(cx).focus_handle(cx).is_focused(window)
        });
        if !naming && !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let (down, up) = (self.shell.clone(), self.shell.clone());
        root.track_focus(&self.focus)
            .capture_key_down(move |event, window, cx| {
                down.update(cx, |shell, cx| shell.key_going_down(event, window, cx));
            })
            .on_key_down(move |event, window, cx| {
                up.update(cx, |shell, cx| shell.key_coming_up(event, window, cx));
            })
            .child(self.host.clone())
    }
}

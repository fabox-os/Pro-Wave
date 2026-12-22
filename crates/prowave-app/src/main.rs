#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Pro Wave desktop app. Pure Rust (egui/eframe) for Windows, Linux and macOS.
// Debug builds abort if the audio callback allocates (see `prowave-engine` output.rs).
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC_GUARD: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

mod about;
mod alternatives;
mod alternatives_ui;
mod apple_loops;
mod aria_track;
mod aria_voice;
mod aria_window;
mod arrangement;
mod arrangement_ripple;
mod arrangement_track;
mod audio_editor;
mod audio_editor_pitch;
mod audio_editor_wave;
mod audio_prefs;
mod audio_rec;
mod audio_takes;
mod automation;
mod automation_bezier;
mod automation_lanes;
mod automation_menu;
mod automation_select;
mod bench;
mod bounce;
mod bounce_tracks;
mod capstone_ui;
mod channel_eq_graph;
mod channel_eq_ui;
mod chartroom;
mod chord_track;
mod chords;
mod chorus_ui;
mod clean_up;
mod clock_follow;
mod clock_in;
mod close_window;
mod compressor_ui;
mod consolidate;
mod count_in;
mod crest;
mod customize_toolbar;
mod deepwater_ui;
mod drag_feedback;
mod drum_kit;
mod drum_machine_ui;
mod drum_pad_ui;
mod drummers;
mod ebbtide;
mod eddy;
mod editor_pane;
mod engine_sync;
mod event_edit;
mod event_list;
mod export_tracks;
mod file_browser;
mod file_commands;
mod file_menu;
mod flex_doc;
mod flex_edit;
mod fx_banks;
mod fx_tap;
mod fx_ui;
mod fx_upgrade;
mod fxp_chromaverb;
mod fxp_common;
mod fxp_delay_designer;
mod fxp_match_eq;
mod fxp_panel;
mod fxp_pedalboard;
mod garageband;
mod global_tracks;
mod goto_position;
mod graphics;
mod groove;
mod groove_follow;
mod group_editor;
mod groups;
mod hornet_ui;
mod hosted_plugins;
mod hydrogen_archive;
mod i18n;
mod import;
mod inkwave;
mod inspector;
mod instrument_slot;
mod instruments;
mod ir_files;
mod keys;
mod lantern;
mod library;
mod live;
mod logicx;
mod logicx_import;
mod lookalike;
mod lookout_ui;
mod loops;
mod low_latency;
mod marker_track;
mod mastering_assistant;
mod menu_features;
mod menus;
mod midi_file;
mod midi_fx;
mod midi_fx_ui;
mod midi_in;
mod midi_out;
mod midi_setups;
#[cfg(test)]
mod mix_dod_tests;
mod mix_group;
mod mixer;
mod mixer_window;
mod model;
mod mooring;
mod movie;
mod movie_decode;
mod movie_ffmpeg;
mod movie_jobs;
mod movie_track;
mod movie_view;
mod mpe_input;
mod mtc_in;
mod musical_typing;
mod native_menu;
mod native_popup;
mod new_track_dialog;
mod note_edit;
mod page_setup;
mod pan_puck;
mod patches;
mod pattern;
mod pdc;
mod pdf;
mod performers;
#[cfg(test)]
mod phase2_tests;
mod piano_color;
mod piano_extras;
mod piano_handles;
mod piano_lane;
mod piano_ops;
mod piano_roll;
mod plugin_manager;
mod plugin_picker;
mod plugin_ui_prefs;
mod plugins;
mod plumbline_ui;
mod pre_fader;
mod print_arrange;
mod print_project;
mod print_score;
mod project_assets;
mod project_io;
mod project_settings;
mod prompts;
mod punch;
mod quick_access;
mod recent_files;
mod recorder;
mod recording_delay;
mod redraw;
mod region_automation;
mod region_edit;
mod region_midi;
mod rename_project;
mod render_queue;
mod rex_import;
mod ripplegrid;
mod ruler_marks;
mod sampler_load;
mod scales;
mod score;
mod score_edit;
mod score_engrave;
mod score_export;
mod score_import;
mod score_pane;
mod scripter;
mod semaphore;
mod session_player;
mod share_song;
mod shelf_kit;
mod shelf_sort;
mod shelf_ui;
mod side_panes;
mod signal_flow;
mod signature_track;
mod skimmer_ui;
mod smart_controls;
mod smart_layout;
mod smart_mapping;
mod smart_targets;
mod smart_tempo;
mod smart_tempo_beats;
mod smart_tempo_canvas;
mod smart_tempo_editor;
mod smart_tempo_pane;
mod sound_library;
mod soundfonts;
mod space_designer_ui;
mod spotlight;
mod stack_dialog;
mod start_screen;
mod stem_splitter;
mod step_editor;
mod step_lanes;
mod step_pane;
mod swell;
mod sync_menu;
mod synth_sync;
mod synth_use;
mod synth_views;
mod synth_views_more;
mod synth_widgets;
mod synth_window;
mod sysex;
mod take_menu;
mod takes;
mod tape_delay_ui;
mod templates;
mod tempo_track;
mod theme;
mod tidegauge_ui;
mod tidemark;
mod tinge;
mod to_sampler;
mod tooltips;
mod track_dialogs;
mod track_icons;
mod track_inputs;
mod tracks_area;
mod tracks_content;
mod tracks_tools;
mod transform;
mod transform_presets;
mod transform_ui;
mod transport;
mod trim;
mod ui_scale;
#[cfg(test)]
mod ui_test;
mod undertow;
mod undo;
mod undo_history;
mod updater;
mod vamp;
mod view_options;
mod vortex_ui;
mod waterline;

mod whirlpool;

mod waymarks;

mod widgets;
mod window_chrome;
mod window_commands;

use model::Project;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Bottom {
    Mixer,
    PianoRoll,
    /// An editor of the View menu (see `editor_pane`).
    Pane(editor_pane::Pane),
}

pub struct UiState {
    /// Listens to the effect whose window shows an analyzer.
    pub(crate) fx_tap: fx_tap::Tap,
    pub show_mixer: bool,
    pub show_library: bool,
    pub show_inspector: bool,
    /// List Editors (the Event list on the right).
    pub show_lists: bool,
    pub lists: event_list::ListView,
    /// The MIDI recording in progress.
    pub rec: recorder::Recorder,
    /// The audio recording in progress, and the open audio input.
    pub audio_rec: audio_rec::AudioRecorder,
    /// Capture Recording was asked for.
    pub capture_cmd: bool,
    pub show_quick_help: bool,

    /// Help > Logic-style Key Commands…: the Key Commands window.
    pub key_commands: keys::WindowState,

    /// Help > Allow Control by Other Programs: the control interface (Semaphore) is on.
    pub control_on: bool,

    /// The note editor for audio (Crest).
    pub crest: crest::CrestState,
    pub audio_editor: audio_editor::AudioEditorState,
    pub mixer_window: mixer_window::State,
    pub show_toolbar: bool,
    /// The Note Pad.
    pub show_notes: bool,
    /// The Loop Browser and All Files.
    pub browser: file_browser::BrowserView,
    /// Files to add to the project, from the browsers.
    pub open_paths: Vec<std::path::PathBuf>,
    /// A loop double-clicked in the Loop Browser, to be added at the playhead.
    pub loop_pick: Option<std::path::PathBuf>,
    /// Help > Check for Updates… was chosen.
    pub update_check: bool,
    /// Help > Check for Updates Automatically.
    pub update_auto: bool,
    pub bottom: Bottom,
    /// Last import error or engine warning, shown in the menu bar.
    pub status: Option<String>,
    pub tracks: tracks_area::TracksView,
    /// The region Edit > Cut / Copy put on the clipboard.
    pub region_clip: region_edit::RegionClip,
    pub mixer: mixer::MixerView,
    /// What Mute and Solo were last frame, so mix groups follow (see `groups.rs`).
    pub group_watch: groups::GroupWatch,
    pub inspector: inspector::InspectorView,
    pub library: library::LibraryView,
    pub piano: piano_roll::PianoView,
    /// The MIDI FX window of the selected track is open.
    pub show_midi_fx: bool,
    /// The Project Settings window, with the tab it shows.
    pub settings_tab: Option<project_settings::SettingsTab>,
    /// A Track menu window (rename, colour, icon, header), when one is open.
    pub track_dialog: Option<track_dialogs::TrackDialog>,
    /// Logic's Create New Track dialog (the + above the track headers).
    pub new_track: new_track_dialog::NewTrackDialog,
    /// Track > Create Track Stack…: the dialog choosing the kind of stack.
    pub stack_dialog: stack_dialog::StackDialog,
    /// The audio output the engine plays on, for Project Settings > Audio.
    pub audio_info: Option<engine_sync::AudioInfo>,
    /// The output device and buffer size the user chose (remembered in `audio.txt`).
    pub audio_prefs: audio_prefs::AudioPrefs,
    /// Low Latency Mode, as the control bar and Project Settings set it.
    pub low_latency: low_latency::LowLatency,
    pub recording_delay: recording_delay::RecordingDelay,
    /// The controller of Mix > Automation Quick Access.
    pub(crate) quick_access: quick_access::QuickAccess,
    /// A new output choice from Project Settings > Audio, carried out by `App` after the window.
    pub audio_request: Option<audio_prefs::AudioPrefs>,
    /// The output devices and the buffer sizes the chosen device takes, read when the Audio
    /// tab is opened.
    pub audio_devices: Vec<prowave_engine::OutputDevice>,
    pub audio_buffer_range: Option<(u32, u32)>,
    /// The Audio tab was shown last frame, so its lists are read once per opening.
    pub audio_tab_open: bool,
    /// Project Settings > MIDI: send MIDI panic on the next frame.
    pub midi_panic: bool,
    /// Event list > SysEx…: the message being typed, while its window is open.
    pub sysex_entry: Option<String>,
    /// The MIDI Transform window.
    pub transform: transform_ui::TransformView,
    /// The editor panel shows the Score instead of the Piano Roll for ordinary MIDI regions.
    pub score_tab: bool,
    pub score: score::ScoreView,
    /// A note the Score just added is sounding: its pitch and when it stops.
    pub score_heard: Option<(u8, f64)>,
    /// Flex Time and Flex Pitch work running in the background.
    pub flex: flex_edit::FlexState,
    pub aria: aria_track::AriaState,
    /// The audio Groove Track's hits being read.
    pub groove: groove::GrooveState,
    /// File > Import > MIDI File… or Export > Selection as MIDI File…, run after the menus.
    pub midi_cmd: Option<midi_file::MidiCmd>,
    /// File > Export > Score as MusicXML… picked this frame.
    pub export_xml_cmd: bool,
    /// File > Import > MusicXML / Guitar Pro / Hydrogen Song picked this frame.
    pub import_cmd: Option<score_import::ImportCmd>,
    /// Edit > Undo History… picked this frame: the history window is showing.
    pub show_undo_history: bool,
    /// File > Import > Audio File… picked this frame.
    pub import_audio_cmd: bool,
    /// File > Export > Track as Audio File… picked this frame.
    pub export_track_cmd: bool,
    /// File > Bounce > Regions in Place… (and Record > Bounce In Place) picked this frame.
    pub bounce_region_cmd: bool,
    /// Edit > Bounce and Join picked this frame.
    pub bounce_join_cmd: bool,
    /// File > Bounce picked this frame; run by `App` (which owns the engine).
    pub bounce_cmd: bool,
    /// A bounce is running (greys the Bounce entry).
    pub bouncing: bool,
    /// File > Import > Other Projects… picked this frame (a GarageBand or Logic Pro bundle).
    pub open_band_cmd: bool,
    /// The Logic Pro Import window, while it is open (see `logicx::show_report`).
    pub logicx_report: Option<logicx::Report>,
    /// File > Show in File Manager picked this frame.
    pub reveal_cmd: bool,
    /// The project has a file on disk (greys the File Manager entry until it is saved).
    pub has_path: bool,
    /// The Pattern and Drummer editors, which take the Piano Roll's place for those regions.
    pub steps: step_editor::StepView,
    /// The editors' own windows (Window > Score Editor, Step Sequencer).
    pub editors: editor_pane::Windows,
    /// The Smart Controls pane.
    pub smart: smart_controls::SmartState,
    /// The movie's decoder, pictures and window.
    pub movie: movie_view::MovieState,
    pub live: live::control::State,
    /// True while the pointer is over the Piano Roll (it owns Delete/Cmd+R then).
    pub piano_focus: bool,
    /// Live notes from the Piano Roll, forwarded to the engine every frame.
    pub audition: Vec<piano_roll::Audition>,
    /// File menu command picked this frame; run by `App` once the panels are drawn.
    pub file_cmd: Option<file_commands::FileCmd>,
    /// A New / Open waiting for the answer to the "save changes?" prompt.
    pub ask_save: Option<file_commands::FileCmd>,
    /// Inkwave: Paint Image to Audio, its dialog and the paintings running.
    pub inkwave: inkwave::InkwaveState,
    /// Lookout: the Spectrogram window.
    pub lookout: lookout_ui::LookoutView,
    /// True while the "revert to the last saved version?" prompt is showing.
    pub ask_revert: bool,
    /// The project picked in File > Open Recent, until `App` has opened it.
    pub recent_pick: Option<std::path::PathBuf>,
    /// File > Open Recent. In memory only until `main` loads the saved list.
    pub recent: recent_files::Recent,
    /// The windows and renders of the File menu's own modules.
    file_menu: file_menu::FileMenu,
    /// DSP load shown by the LCD's CPU meter (1.0 = full budget); peak-held, falls slowly.
    pub cpu_load: f32,
    /// Disk streaming load shown by the LCD's HD meter (1.0 = the thread busy all the time).
    pub hd_load: f32,
    /// Light (white) menu bar and menus: Option-click the Smart Controls button.
    pub light_menus: bool,
    /// The Project Chooser, while it covers the window (File > New from Template…).
    pub chooser: Option<start_screen::Chooser>,
    /// The user's interface size (1.0 = 100 %), on top of fitting small windows (`ui_scale`).
    pub ui_scale: f32,
    /// Edit > Undo / Redo picked this frame; run by `App` (which keeps the history).
    pub undo_cmd: Option<undo::UndoCmd>,
    /// Whether there is something to undo / redo (greys the Edit entries).
    pub can_undo: bool,
    pub can_redo: bool,
    /// Mix > Edit Groups… window is open.
    pub show_groups: bool,
    /// Mix > Stem Splitter….
    pub stems: stem_splitter::StemSplitter,
    /// Mix > Mastering.
    pub mastering: mastering_assistant::Mastering,
    /// Mix > Pre-Fader Metering.
    pub pre_fader_metering: bool,
    /// Track or region automation drawn over the tracks.
    pub auto_lanes: automation_lanes::LaneView,
    /// Musical Typing: the computer keyboard as a MIDI keyboard (Window > Show Musical Typing).
    pub typing: musical_typing::MusicalTyping,
    /// Window > Plugin Manager is open.
    pub show_plugin_manager: bool,
    /// Window > Lantern: the MIDI ports and what goes through them.
    pub lantern: lantern::Lantern,
    /// Window > Tidegauge: the loudness of the mix.
    pub tidegauge: tidegauge_ui::Tidegauge,
    /// Window > Chartroom: find a command and run it.
    pub chartroom: chartroom::Chartroom,
    /// Window > Skimmer: cleans up the selected audio region.
    pub skimmer: skimmer_ui::Skimmer,
    pub shelf: shelf_ui::Shelf,
    pub capstone: capstone_ui::Capstone,
    /// The track whose Drum Machine window is open, the selected pad, the pad being held by the
    /// mouse, and why the last sample could not be used.
    pub show_drum_machine: Option<usize>,
    /// The track whose Deepwater window is open.
    pub show_deepwater: Option<usize>,
    /// Ripplegrid: the step grid over the selected track's Drum Machine.
    pub ripple: ripplegrid::RippleState,

    /// View > Show Colors: the colours window (Tinge).
    pub show_colors: bool,
    pub step_lanes: step_lanes::StepLanes,
    /// What the View menu shows of the Tracks area.
    pub view: view_options::ViewOptions,
    pub chords: chord_track::ChordTrack,
    pub arrangement: arrangement_track::ArrangementTrack,
    /// View > Customize Toolbar….
    pub toolbar: customize_toolbar::Toolbar,
    /// A full screen or Window menu entry to carry out.
    pub window_command: Option<window_commands::WindowCommand>,
    /// Navigate > Go to Position….
    pub goto: Option<goto_position::GotoDialog>,
    /// Help > About Pro Wave.
    pub show_about: bool,
    pub drum_pad: usize,
    pub drum_held: Option<usize>,
    pub drum_error: Option<String>,
    /// The Sampler, Quick Sampler and Drum Kit Designer windows.
    pub instruments: instruments::State,
    /// The text in the Plugin Manager's search field, and the manufacturer chosen in its list
    /// (`None`: Show All).
    pub plugin_manager_search: String,
    pub plugin_manager_vendor: Option<String>,
}

impl UiState {
    fn new() -> Self {
        Self {
            show_mixer: true,
            show_library: true,
            show_inspector: true,
            show_lists: false,
            lists: event_list::ListView::default(),
            rec: recorder::Recorder::default(),
            audio_rec: audio_rec::AudioRecorder::default(),
            capture_cmd: false,
            show_quick_help: false,

            key_commands: keys::WindowState::default(),

            control_on: semaphore::wanted_at_start(),
            crest: crest::CrestState::default(),
            audio_editor: Default::default(),
            mixer_window: Default::default(),

            show_toolbar: false,
            show_notes: false,
            browser: file_browser::BrowserView::default(),
            open_paths: Vec::new(),
            loop_pick: None,
            update_check: false,
            update_auto: true,
            bottom: Bottom::Mixer,
            status: None,
            tracks: tracks_area::TracksView::default(),
            region_clip: Vec::new(),
            mixer: mixer::MixerView {
                inputs: audio_rec::InputChoice::load(),
                ..mixer::MixerView::default()
            },
            group_watch: groups::GroupWatch::default(),
            inspector: inspector::InspectorView::default(),
            library: Default::default(),
            piano: piano_roll::PianoView::default(),
            steps: step_editor::StepView::default(),
            editors: editor_pane::Windows::default(),
            smart: smart_controls::SmartState::default(),
            movie: movie_view::MovieState::default(),
            live: Default::default(),
            show_midi_fx: false,
            settings_tab: None,
            track_dialog: None,
            new_track: Default::default(),
            stack_dialog: Default::default(),
            audio_info: None,
            audio_prefs: audio_prefs::AudioPrefs::default(),
            low_latency: low_latency::LowLatency::default(),
            recording_delay: recording_delay::RecordingDelay::default(),
            quick_access: quick_access::QuickAccess::default(),
            audio_request: None,
            audio_devices: Vec::new(),
            audio_buffer_range: None,
            audio_tab_open: false,
            midi_panic: false,
            sysex_entry: None,
            transform: transform_ui::TransformView::default(),
            score_tab: false,
            score: score::ScoreView::default(),
            score_heard: None,
            flex: flex_edit::FlexState::default(),
            aria: aria_track::AriaState::default(),
            groove: groove::GrooveState::default(),
            midi_cmd: None,
            export_xml_cmd: false,
            import_cmd: None,
            show_undo_history: false,
            import_audio_cmd: false,
            export_track_cmd: false,
            bounce_region_cmd: false,
            bounce_join_cmd: false,
            bounce_cmd: false,
            bouncing: false,
            open_band_cmd: false,
            logicx_report: None,
            reveal_cmd: false,
            has_path: false,
            piano_focus: false,
            audition: Vec::new(),
            file_cmd: None,
            ask_save: None,
            inkwave: inkwave::InkwaveState::default(),
            lookout: lookout_ui::LookoutView::default(),
            ask_revert: false,
            recent_pick: None,
            recent: recent_files::Recent::default(),
            file_menu: Default::default(),
            cpu_load: 0.0,
            hd_load: 0.0,
            light_menus: false,
            chooser: None,
            ui_scale: 1.0,
            undo_cmd: None,
            can_undo: false,
            can_redo: false,
            show_groups: false,
            auto_lanes: Default::default(),
            pre_fader_metering: false,
            mastering: Default::default(),
            stems: Default::default(),
            typing: musical_typing::MusicalTyping::new(),
            show_plugin_manager: false,
            lantern: lantern::Lantern::default(),
            tidegauge: tidegauge_ui::Tidegauge::default(),
            fx_tap: Default::default(),
            chartroom: chartroom::Chartroom::default(),

            skimmer: skimmer_ui::Skimmer::default(),
            shelf: shelf_ui::Shelf::default(),
            capstone: capstone_ui::Capstone::default(),
            show_drum_machine: None,

            show_deepwater: None,
            ripple: ripplegrid::RippleState::default(),

            show_colors: false,
            step_lanes: Default::default(),
            view: view_options::ViewOptions::default(),
            chords: chord_track::ChordTrack::default(),
            arrangement: arrangement_track::ArrangementTrack::default(),
            toolbar: customize_toolbar::Toolbar::default(),
            window_command: None,
            goto: None,
            show_about: false,

            drum_pad: 0,
            drum_held: None,
            drum_error: None,
            instruments: Default::default(),
            plugin_manager_search: String::new(),
            plugin_manager_vendor: None,
        }
    }

    /// Reads the system's output devices and the buffer sizes the chosen one takes.
    pub fn refresh_audio_list(&mut self) {
        self.audio_devices = prowave_engine::output_devices();
        self.audio_buffer_range = prowave_engine::buffer_range(self.audio_prefs.device.as_deref());
    }

    /// After a project is replaced: drop editor state (selections, open regions) that indexes
    /// into the old project, keeping which panels are shown.
    fn reset_views(&mut self) {
        self.status = None;
        self.tracks = tracks_area::TracksView::default();
        self.mixer = mixer::MixerView::default();
        self.group_watch.reset();
        self.inspector = inspector::InspectorView::default();
        self.piano = piano_roll::PianoView::default();
        self.piano_focus = false;
        self.audition.clear();
        self.editors = editor_pane::Windows::default();
        self.smart = smart_controls::SmartState::default();
        self.movie = movie_view::MovieState::default();
        self.live.reset();
        self.library.forget_project();
        self.file_menu.close_all();
    }
}

struct App {
    project: Project,
    ui: UiState,
    sync: Option<engine_sync::EngineSync>,
    /// File > Bounce in progress.
    bounce: Option<bounce::Bounce>,
    /// The regions a region bounce will replace when it ends: (track, regions).
    region_bounce: Option<(usize, Vec<usize>)>,
    /// The `.prowave` file the project was opened from or last saved to.
    path: Option<std::path::PathBuf>,
    /// Content at the last open/save, to detect unsaved changes (see `file_commands`).
    saved: prowave_project::ProjectDoc,
    /// The control interface for other programs (Semaphore).
    semaphore: semaphore::Semaphore,
    /// Recovery copies of unsaved changes, and the question asked when the window closes.
    tidemark: tidemark::Tidemark,
    /// macOS: the menus in the system menu bar (elsewhere they are drawn in the window).
    native_menu: Option<native_menu::NativeMenu>,
    /// `--bench <file>`: measuring startup, memory and DSP load, then closing.
    bench: Option<bench::Probe>,
    /// `--layout-shots <folder>`: pictures of the layout at several window sizes, then closing.
    shots: Option<bench::LayoutShots>,
    /// `--screenshot <file>`: one picture of the window, then closing.
    shot: Option<bench::Screenshot>,
    /// The exit code a failed `--screenshot` leaves for `main` (0 while it is fine).
    shot_exit: std::sync::Arc<std::sync::atomic::AtomicI32>,
    /// Edit > Undo / Redo.
    history: undo::History,
    /// Frames since the history last looked for an edit.
    frames_since_record: u32,
    /// The MIDI keyboard (none while benchmarking).
    midi: Option<midi_in::MidiIn>,
    /// Sends the notes of External MIDI tracks to their ports (none while benchmarking).
    midi_out: Option<midi_out::MidiOut>,
    /// Reads MIDI Time Code from the project's port (none while benchmarking).
    mtc_in: Option<mtc_in::MtcIn>,
    /// The input port whose MIDI Clock the song follows, and the follower that reads it.
    clock_in: clock_in::ClockIn,
    clock_follow: clock_follow::ClockFollower,
    /// Makes the transport follow that time code.
    chase: mtc_in::Chase,
    /// Looks for a newer release and installs it (Windows).
    updater: updater::Updater,
}

impl App {
    /// Project Settings > Audio chose another output device or buffer size: the engine restarts
    /// on it. Playback stops and the playhead stays where it was; the MIDI sender and the audio
    /// input are started again on the new engine. Refused while recording or bouncing. If the
    /// new output cannot be opened, the current one keeps playing.
    fn restart_audio(&mut self, prefs: audio_prefs::AudioPrefs) {
        if prefs == self.ui.audio_prefs {
            return;
        }
        if self.bounce.is_some()
            || self.region_bounce.is_some()
            || self.ui.rec.active()
            || self.ui.audio_rec.active()
        {
            self.ui.status = Some(
                i18n::tr("Stop the recording or the bounce before changing the audio output.")
                    .to_string(),
            );
            return;
        }
        let engine = match start_engine(&prefs) {
            Ok(engine) => engine,
            Err(e) => {
                tracing::warn!("audio output change refused: {e}");
                self.ui.status = Some(i18n::trf(
                    "Cannot use that audio output: {}. The current output keeps playing.",
                    &[&e],
                ));
                return;
            }
        };
        // The new engine starts stopped, so the transport stops here too; the playhead is kept.
        if self.project.playing {
            if let Some(old) = self.sync.as_mut() {
                self.project.position_beats = old.engine.state().position_beats;
            }
            self.project.playing = false;
            self.project.counting_in = false;
        }
        // The MIDI sender goes first: its Drop ends its thread before the old engine is dropped.
        self.midi_out = None;
        let mut sync = engine_sync::EngineSync::new(engine, &self.project);
        self.midi_out = start_midi_out(&mut sync);
        // Dropping the old engine stops its stream.
        let _ = self.sync.replace(sync);
        self.ui.live.engine_changed();
        // The monitoring feed of an open input went to the old engine: the input is opened again.
        self.ui.audio_rec.forget_input();
        self.ui.audio_info = self.sync.as_mut().map(|s| s.audio_info());
        self.ui.audio_buffer_range = prowave_engine::buffer_range(prefs.device.as_deref());
        self.ui.audio_prefs = prefs;
        self.ui.audio_prefs.save();
        self.ui.audition.clear();
    }

    /// File > Show in File Manager: opens the folder that holds the project file, with the
    /// project selected where the system supports it.
    fn reveal_project(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        if let Err(e) = file_commands::reveal(&path) {
            self.ui.status = Some(format!("{}: {e}", path.display()));
        }
    }

    /// File > Import > MIDI File… and File > Export > Selection as MIDI File…
    fn run_midi_cmd(&mut self, cmd: midi_file::MidiCmd) {
        let (p, s) = (&mut self.project, &mut self.ui);
        match cmd {
            midi_file::MidiCmd::Import => {
                let picked = rfd::FileDialog::new()
                    .add_filter(i18n::tr("MIDI File"), &midi_file::EXTENSIONS)
                    .pick_file();
                if let Some(path) = picked {
                    s.status = Some(match midi_file::import_path(p, &path) {
                        Ok(n) => i18n::trf("imported {} tracks from {}", &[&n, &path.display()]),
                        Err(e) => i18n::trf("cannot import {}: {}", &[&path.display(), &e]),
                    });
                }
            }
            midi_file::MidiCmd::Export => {
                // The selected region, or all the MIDI of the project.
                let only = s.tracks.selected.filter(|(t, r)| {
                    p.tracks.get(*t).is_some_and(|tr| {
                        tr.kind != model::TrackKind::Audio && *r < tr.regions.len()
                    })
                });
                let picked = rfd::FileDialog::new()
                    .add_filter(i18n::tr("MIDI File"), &["mid"])
                    .add_filter(i18n::tr("MIDI 2.0 Clip File"), &["midi2"])
                    .set_file_name(format!("{}.mid", p.name))
                    .save_file();
                if let Some(path) = picked {
                    s.status = Some(match midi_file::export_path(p, only, &path) {
                        Ok(()) => i18n::trf("saved {}", &[&path.display()]),
                        Err(e) => i18n::trf("cannot write {}: {}", &[&path.display(), &e]),
                    });
                }
            }
        }
    }

    fn import(&mut self, path: &std::path::Path, ctx: &egui::Context) {
        if logicx::is_bundle(path) {
            // A Logic Pro project opens as a new project, as File > Open does, after the question
            // about unsaved changes. Open Recent takes the path from `recent_pick`.
            self.ui.recent_pick = Some(path.to_path_buf());
            self.run_file_cmd(file_commands::FileCmd::OpenRecent, ctx);
            return;
        }
        if file_browser::open_other(&mut self.project, &mut self.ui, path, ctx) {
            self.history.record(&self.project);
            return;
        }
        if midi_file::is_midi_path(path) {
            self.ui.status = Some(match midi_file::import_path(&mut self.project, path) {
                Ok(n) => i18n::trf("imported {} tracks from {}", &[&n, &path.display()]),
                Err(e) => i18n::trf("cannot import {}: {}", &[&path.display(), &e]),
            });
            return;
        }
        if logicx_import::is_supported_path(path) {
            self.ui.status = Some(match logicx_import::preview(&mut self.project, path) {
                Ok(status) => {
                    self.history.record(&self.project);
                    status
                }
                Err(e) => i18n::trf("cannot import {}: {}", &[&path.display(), &e]),
            });
            return;
        }
        if rex_import::is_supported_path(path) {
            self.ui.status = Some(match rex_import::import(&mut self.project, path, ctx) {
                Ok(status) => {
                    self.history.record(&self.project);
                    status
                }
                Err(e) => i18n::trf("cannot import {}: {}", &[&path.display(), &e]),
            });
            return;
        }
        if score_import::is_supported_path(path) {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let result = match ext.as_str() {
                "mxl" | "xml" | "musicxml" => {
                    score_import::import_musicxml(&mut self.project, path)
                }
                "gp" => score_import::import_guitarpro(&mut self.project, path),
                _ => score_import::import_hydrogen(&mut self.project, path),
            };
            self.ui.status = Some(match result {
                Ok(n) => {
                    self.history.record(&self.project);
                    i18n::trf("imported {} tracks from {}", &[&n, &path.display()])
                }
                Err(e) => i18n::trf("cannot import {}: {}", &[&path.display(), &e]),
            });
            return;
        }
        if !import::is_audio_path(path) {
            self.ui.status = Some(i18n::trf("not an audio file: {}", &[&path.display()]));
            return;
        }
        if let Err(e) = import::import_audio(&mut self.project, path, ctx) {
            self.ui.status = Some(i18n::trf("cannot import {}: {}", &[&path.display(), &e]));
        }
    }

    /// File > Export > Score as MusicXML…: asks where to write and exports every track's notes.
    fn export_score(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("MusicXML", &["musicxml", "xml"])
            .set_file_name(format!("{}.musicxml", self.project.name))
            .save_file()
        else {
            return;
        };
        self.ui.status = Some(match score_export::export(&self.project, &path) {
            Ok(notes) => i18n::trf("exported {} notes to {}", &[&notes, &path.display()]),
            Err(e) => e,
        });
    }

    /// File > Import entries handled by the format-specific readers.
    fn run_import_cmd(&mut self, cmd: score_import::ImportCmd, ctx: &egui::Context) {
        use score_import::ImportCmd;
        let path = match cmd {
            ImportCmd::LogicX => rfd::FileDialog::new()
                .set_title(i18n::tr("LogicX Project (Preview)…"))
                .pick_folder(),
            ImportCmd::MusicXml => rfd::FileDialog::new()
                .set_title(i18n::tr("MusicXML Score…"))
                .add_filter(i18n::tr("MusicXML"), &["musicxml", "xml", "mxl"])
                .pick_file(),
            ImportCmd::GuitarPro => rfd::FileDialog::new()
                .set_title(i18n::tr("Guitar Pro…"))
                .add_filter(i18n::tr("Guitar Pro"), &["gp"])
                .pick_file(),
            ImportCmd::Hydrogen => rfd::FileDialog::new()
                .set_title(i18n::tr("Hydrogen Song…"))
                .add_filter(i18n::tr("Hydrogen Song"), &["h2song"])
                .pick_file(),
            ImportCmd::Rex => rfd::FileDialog::new()
                .set_title(i18n::tr("REX Loop…"))
                .add_filter(i18n::tr("REX Loop"), &["rx2", "rex"])
                .pick_file(),
        };
        let Some(path) = path else {
            return;
        };
        let result = match cmd {
            ImportCmd::MusicXml => score_import::import_musicxml(&mut self.project, &path)
                .map(|n| i18n::trf("imported {} tracks from {}", &[&n, &path.display()])),
            ImportCmd::GuitarPro => score_import::import_guitarpro(&mut self.project, &path)
                .map(|n| i18n::trf("imported {} tracks from {}", &[&n, &path.display()])),
            ImportCmd::Hydrogen => score_import::import_hydrogen(&mut self.project, &path)
                .map(|n| i18n::trf("imported {} tracks from {}", &[&n, &path.display()])),
            ImportCmd::Rex => rex_import::import(&mut self.project, &path, ctx),
            ImportCmd::LogicX => logicx_import::preview(&mut self.project, &path),
        };
        self.ui.status = Some(match result {
            Ok(status) => {
                self.history.record(&self.project);
                status
            }
            Err(e) => i18n::trf("cannot import {}: {}", &[&path.display(), &e]),
        });
    }

    /// File > Import > Audio File…: the same import as dropping a file on the window.
    fn import_audio_file(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                i18n::tr("Audio File…"),
                &[
                    "wav", "wave", "aif", "aiff", "aifc", "flac", "mp3", "caf", "ogg", "oga",
                    "m4a", "mp4",
                ],
            )
            .pick_file()
        else {
            return;
        };
        match import::import_audio(&mut self.project, &path, ctx) {
            Ok(()) => {
                // The whole import is one undo step.
                self.history.record(&self.project);
                self.ui.status = Some(i18n::trf(
                    "imported {} tracks from {}",
                    &[&1, &path.display()],
                ));
            }
            Err(e) => {
                self.ui.status = Some(i18n::trf("cannot import {}: {}", &[&path.display(), &e]))
            }
        }
    }

    /// File > Bounce > Project or Section…: asks where to write and starts the bounce.
    fn start_bounce(&mut self) {
        let (start, end) = if self.project.cycle {
            (self.project.cycle_start, self.project.cycle_end)
        } else {
            let end = self
                .project
                .tracks
                .iter()
                .flat_map(|t| t.regions.iter())
                .map(|r| self.project.region_end_beats(r))
                .fold(0.0, f64::max);
            (0.0, end)
        };
        if end <= start || self.bounce.is_some() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("WAV", &["wav", "WAV"])
            .add_filter("FLAC", &["flac", "FLAC"])
            .set_file_name(format!("{}.wav", self.project.name))
            .save_file()
        else {
            return;
        };
        // A name with no extension is a WAV file.
        let path = if path.extension().is_none() {
            path.with_extension("wav")
        } else {
            path
        };
        let engine = self.sync.as_mut().map(|s| &mut s.engine);
        match bounce::Bounce::start(engine, &mut self.project, start, end, path) {
            Ok(running) => self.begun_bounce(running, None),
            Err(e) => self.ui.status = Some(e),
        }
    }

    /// Keeps a bounce that has just started. A real-time bounce sends its seek and Play in this
    /// same frame, so the engine starts capturing exactly when playback starts (no silent lead-in
    /// in the file). An offline bounce has nothing to send: it works on a copy of the project.
    fn begun_bounce(&mut self, running: bounce::Bounce, placed: Option<(usize, Vec<usize>)>) {
        let realtime = running.is_realtime();
        self.bounce = Some(running);
        self.region_bounce = placed;
        if realtime {
            low_latency::apply(&mut self.project, self.ui.low_latency, true);
            if let Some(sync) = self.sync.as_mut() {
                sync.sync(&mut self.project);
            }
        }
    }

    /// File > Import > Other Projects…: a Logic Pro `.logicx` project adds its tracks, with their
    /// plug-ins and regions (see `logicx`); otherwise the audio files of a GarageBand bundle
    /// become tracks (see `garageband`; the arrangement inside the project is not read yet).
    fn import_band(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new()
            .set_title(i18n::tr("Other Projects…"))
            .pick_folder()
        else {
            return;
        };
        if logicx::is_bundle(&path) {
            match logicx::import_into(&mut self.project, &path, ctx) {
                Ok(report) => {
                    self.ui.status = Some(i18n::trf(
                        "imported {} tracks from {}",
                        &[&report.tracks, &path.display()],
                    ));
                    // The whole import is one undo step.
                    self.history.record(&self.project);
                    self.ui.logicx_report = Some(report);
                }
                Err(e) => self.ui.status = Some(e),
            }
            return;
        }
        match garageband::import(&mut self.project, &path, ctx) {
            Ok(n) => {
                self.ui.status = Some(i18n::trf(
                    "imported {} tracks from {}",
                    &[&n, &path.display()],
                ));
                // The whole import is one undo step.
                self.history.record(&self.project);
            }
            Err(e) => self.ui.status = Some(e),
        }
    }

    /// File > Export > Track as Audio File…: bounces the selected track alone to a WAV, with its
    /// effects and sends (the other tracks are soloed off while it runs, then put back).
    fn export_track(&mut self) {
        let track = self.project.selected_track;
        let Some(selected) = self.project.tracks.get(track) else {
            return;
        };
        if selected.regions.is_empty() || self.bounce.is_some() {
            return;
        }
        let name = selected.name.clone();
        let end = self
            .project
            .tracks
            .iter()
            .flat_map(|t| t.regions.iter())
            .map(|r| self.project.region_end_beats(r))
            .fold(0.0, f64::max);
        if end <= 0.0 {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("WAV", &["wav", "WAV"])
            .set_file_name(format!("{name}.wav"))
            .save_file()
        else {
            return;
        };
        let engine = self.sync.as_mut().map(|s| &mut s.engine);
        match bounce::Bounce::start_track(engine, &mut self.project, track, 0.0, end, path) {
            Ok(running) => self.begun_bounce(running, None),
            Err(e) => self.ui.status = Some(e),
        }
    }

    /// File > Bounce > Regions in Place… and Record > Bounce In Place: plays the selected MIDI
    /// region's track alone over the region's span, then replaces the region with the audio.
    fn bounce_region_in_place(&mut self) {
        let Some((track, region)) = self.ui.tracks.selected else {
            return;
        };
        self.start_region_bounce(track, vec![region]);
    }

    /// Edit > Bounce and Join: bounces the selected regions of one track into one audio region,
    /// covering the span from the earliest to the latest (the gaps included).
    fn bounce_and_join(&mut self) {
        let Some((track, first)) = self.ui.tracks.selected else {
            return;
        };
        let mut regions: Vec<usize> = std::iter::once(first)
            .chain(
                self.ui
                    .tracks
                    .extra
                    .iter()
                    .filter(|(t, _)| *t == track)
                    .map(|(_, r)| *r),
            )
            .collect();
        regions.sort_unstable();
        regions.dedup();
        self.start_region_bounce(track, regions);
    }

    /// Bounces `regions` of `track` over their span and remembers to put the audio there.
    fn start_region_bounce(&mut self, track: usize, regions: Vec<usize>) {
        if self.bounce.is_some() {
            return;
        }
        let Some((start, end, name)) = join_span(&self.project, track, &regions) else {
            return;
        };
        let dir = project_io::bounces_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.ui.status = Some(format!("{}: {e}", dir.display()));
            return;
        }
        let path = bounce::free_path(&dir, &format!("{} {start:.3}", file_name(&name)));
        let engine = self.sync.as_mut().map(|s| &mut s.engine);
        match bounce::Bounce::start_regions(
            engine,
            &mut self.project,
            track,
            &regions,
            start,
            end,
            path,
        ) {
            Ok(running) => self.begun_bounce(running, Some((track, regions))),
            Err(e) => self.ui.status = Some(e),
        }
    }

    /// Puts a finished region bounce where the MIDI regions were: they become one audio region.
    fn place_bounce(
        &mut self,
        track: usize,
        regions: Vec<usize>,
        path: &std::path::Path,
        ctx: &egui::Context,
    ) {
        let Ok(file) = prowave_engine::AudioFile::open(path) else {
            self.ui.status = Some(format!("{}: cannot open the bounced audio", path.display()));
            return;
        };
        let audio = crate::import::audio_region(file, ctx);
        let Some((start_beat, end_beat, name)) = join_span(&self.project, track, &regions) else {
            return;
        };
        let start_bar = self.project.beats_to_bar(start_beat) + 1.0;
        let len_bars =
            (self.project.beats_to_bar(end_beat) - self.project.beats_to_bar(start_beat)).max(1e-9);
        let Some(t) = self.project.tracks.get_mut(track) else {
            return;
        };
        let mut removed: Vec<usize> = regions
            .into_iter()
            .filter(|r| *r < t.regions.len())
            .collect();
        removed.sort_unstable();
        removed.dedup();
        for r in removed.into_iter().rev() {
            t.regions.remove(r);
        }
        t.regions.push(crate::model::Region {
            name: name.clone(),
            start_bar: start_bar as f32,
            len_bars: len_bars as f32,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            generated: None,
            aria: None,
            auto: Default::default(),
            audio: Some(audio),
            params: crate::model::RegionParams::default(),
        });
        t.regions
            .sort_by(|a, b| a.start_bar.total_cmp(&b.start_bar));
        // The engine streams the new audio: rebuild its song.
        self.project.song_rev += 1;
        self.history.record(&self.project);
        self.ui.status = Some(i18n::trf("Bounced {} in place", &[&name]));
    }

    /// Runs a bounce once a frame: gathers the engine's frames and stops at the end beat (or
    /// when the transport stops, which cancels it).
    fn run_bounce(&mut self, ctx: &egui::Context) {
        let Some(running) = self.bounce.as_mut() else {
            self.ui.bouncing = false;
            return;
        };
        self.ui.bouncing = true;
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            running.cancel(&mut self.project);
        }
        if running.advance(&self.project) {
            let percent = (running.progress(&self.project) * 100.0).round();
            self.ui.status = Some(i18n::trf("Bouncing {}%", &[&format!("{percent:.0}")]));
            ctx.request_repaint();
            return;
        }
        let reached_end = self.project.playing && self.project.position_beats >= running.end_beat();
        let Some(running) = self.bounce.take() else {
            self.ui.bouncing = false;
            return;
        };
        self.ui.bouncing = false;
        let engine = self.sync.as_mut().map(|s| &mut s.engine);
        let result = running.finish(engine, &mut self.project, reached_end);
        let placed = self.region_bounce.take();
        match result {
            Ok(Some(done)) => {
                self.ui.status = Some(i18n::trf("Bounced to {}", &[&done.path.display()]));
                if let Some((track, regions)) = placed {
                    if done.placeable {
                        self.place_bounce(track, regions, &done.path, ctx);
                    } else {
                        // The file is kept, but the regions are not what it was bounced from.
                        self.ui.status = Some(i18n::trf(
                            "Bounced {} but the region changed during the bounce, so it was not replaced",
                            &[&done.path.display()],
                        ));
                    }
                }
            }
            Ok(None) => self.ui.status = Some(i18n::tr("Bounce cancelled").to_string()),
            Err(e) => self.ui.status = Some(e),
        }
    }
}

/// A region name made safe for a file name (the bounce's media).
fn file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(48)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "Bounce".to_string()
    } else {
        cleaned.to_string()
    }
}

#[cfg(test)]
mod file_name_tests {
    use super::*;

    #[test]
    fn bounce_file_names_are_safe() {
        assert_eq!(file_name("Drums: verse"), "Drums_ verse");
        assert_eq!(file_name("Kick & Snare"), "Kick _ Snare");
        assert_eq!(file_name("   "), "Bounce");
        assert_eq!(file_name(&"x".repeat(100)).chars().count(), 48);
    }

    #[test]
    fn joining_regions_covers_them_all() {
        use crate::model::{Note, Region, RegionParams, TrackKind};
        let mut project = Project::empty();
        project.tracks[0].kind = TrackKind::Instrument;
        for (bar, len, name) in [(1.0, 2.0, "One"), (4.0, 2.0, "Two")] {
            project.tracks[0].regions.push(Region {
                name: name.to_string(),
                start_bar: bar,
                len_bars: len,
                notes: vec![Note {
                    start: 0.0,
                    len: 1.0,
                    pitch: 60,
                    vel: 100,
                    art: 0,
                    chan: 0,
                }],
                controls: Vec::new(),
                folder: None,
                generated: None,
                aria: None,
                auto: Default::default(),
                audio: None,
                params: RegionParams::default(),
            });
        }
        let (start, end, name) = join_span(&project, 0, &[0, 1]).unwrap_or_else(|| panic!("span"));
        assert_eq!((start, end, name.as_str()), (0.0, 20.0, "One"));

        // A region without notes is not bounced, so the span shrinks to the other one.
        project.tracks[0].regions[1].notes.clear();
        let (start, end, _) = join_span(&project, 0, &[0, 1]).unwrap_or_else(|| panic!("span"));
        assert_eq!((start, end), (0.0, 8.0));
        assert!(join_span(&project, 0, &[1]).is_none());
    }
}

/// The span a region bounce covers: the earliest and latest of `regions` on `track`, in beats,
/// and the name the audio region takes (the earliest region's). Only MIDI regions with notes
/// count; `None` when there is nothing to bounce.
fn join_span(p: &Project, track: usize, regions: &[usize]) -> Option<(f64, f64, String)> {
    let t = p.tracks.get(track)?;
    let mut spans: Vec<(f64, f64, String)> = regions
        .iter()
        .filter_map(|r| t.regions.get(*r))
        .filter(|r| r.audio.is_none() && !r.notes.is_empty())
        .map(|r| {
            (
                p.region_start_beats(r),
                p.region_end_beats(r),
                r.name.clone(),
            )
        })
        .collect();
    if spans.is_empty() {
        return None;
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let start = spans[0].0;
    let end = spans.iter().map(|s| s.1).fold(start, f64::max);
    (end > start).then(|| (start, end, spans[0].2.clone()))
}

impl App {
    /// Records finished edits for Undo, and runs Undo / Redo. An edit is looked for when a
    /// gesture ends (button let go, key, menu) and every half second (menus in the macOS menu
    /// bar send no input events), never in the middle of a drag.
    fn track_history(&mut self, ctx: &egui::Context) {
        self.frames_since_record += 1;
        let by_key = keys::ran(ctx);
        let (gesture_ended, dragging) = ctx.input(|i| {
            let ended = by_key
                || i.pointer.any_released()
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key { pressed: true, .. }
                            | egui::Event::Text(_)
                            | egui::Event::Paste(_)
                    )
                });
            (ended, i.pointer.any_down())
        });
        let undo_cmd = self.ui.undo_cmd.take();
        // A recording is one edit: it is recorded when it ends, not on every frame.
        let recording = self.ui.rec.active() || self.ui.audio_rec.active();
        if !dragging
            && !recording
            && (gesture_ended || undo_cmd.is_some() || self.frames_since_record >= 30)
        {
            self.frames_since_record = 0;
            self.history.record(&self.project);
        }
        let changed = match undo_cmd {
            Some(undo::UndoCmd::Undo) => self.history.undo(&mut self.project),
            Some(undo::UndoCmd::Redo) => self.history.redo(&mut self.project),
            Some(undo::UndoCmd::Clear) => {
                self.history.clear(&self.project);
                false
            }
            None => false,
        };
        if changed {
            // Track and region numbers may point elsewhere now.
            self.ui.tracks.clear_selection();
            self.ui.piano.selected.clear();
            ctx.request_repaint();
        }
        self.ui.can_undo = self.history.can_undo();
        self.ui.can_redo = self.history.can_redo();
    }

    /// MIDI Time Code in: the transport follows the port the project chases, if any.
    /// Follow MIDI Clock: the transport starts, continues, stops and jumps as the clock input
    /// says, and the tempo is the clock's. Arrivals are read every frame even when no port is
    /// followed, so the queue does not fill up.
    fn follow_clock(&mut self, ctx: &egui::Context) {
        self.clock_in.sync(self.project.midi_clock_in.as_deref());
        let mut arrivals = Vec::new();
        self.clock_in.poll(&mut arrivals);
        if self.project.midi_clock_in.is_none() {
            return;
        }
        for a in arrivals {
            let Some(event) = self.clock_follow.message(a.at_us, a.data()) else {
                continue;
            };
            clock_follow::apply(&mut self.project, event);
            ctx.request_repaint();
        }
    }

    fn follow_time_code(&mut self, ctx: &egui::Context) {
        let Some(input) = self.mtc_in.as_mut() else {
            return;
        };
        input.sync(self.project.mtc_in.as_deref());
        // The keyboard input does not take the port the time code comes from.
        if let Some(midi) = self.midi.as_mut() {
            midi.avoid(self.project.mtc_in.as_deref());
            // The selected track's own port, else the project's.
            let track = self.project.tracks.get(self.project.selected_track);
            let port = track
                .and_then(|t| t.midi_in_port.as_deref())
                .or(self.project.midi_in_port.as_deref());
            midi.prefer(port);
        }
        let mut events = Vec::new();
        input.poll(&mut events);
        self.chase
            .update(&mut self.project, &events, std::time::Instant::now());
        if self.chase.is_following() {
            // Look again soon enough to notice when the time code stops.
            ctx.request_repaint_after(mtc_in::STALL / 3);
        }
    }

    /// MIDI keyboard notes: play them on the selected instrument and, while recording, put
    /// them into the new region.
    fn play_and_record_midi(&mut self, ctx: &egui::Context) {
        let mut input = Vec::new();
        let mut controllers = Vec::new();
        if let Some(midi) = self.midi.as_mut() {
            // The Track Inspector's MIDI In Port and Channel of the track that plays.
            let ti = self
                .ui
                .rec
                .target()
                .map_or(self.project.selected_track, |(t, _)| t);
            let track = self.project.tracks.get(ti);
            midi.listen_to(track.map_or(0, |t| t.params.midi_in_channel));
            midi.poll(&mut input);
            midi.poll_controllers(&mut controllers);
            let wanted = track.and_then(|t| t.midi_in_port.as_deref());
            if wanted.is_some() && midi.port_name() != wanted {
                input.clear();
            }
        }
        let now = std::time::Instant::now();
        self.ui
            .quick_access
            .update(&mut self.project, &controllers, now);
        if self.ui.quick_access.holding() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        // The computer keyboard, when Musical Typing is on, makes the same live notes.
        self.ui.typing.read_keys(ctx);
        input.extend(self.ui.typing.take());
        let p = &mut self.project;
        let s = &mut self.ui;
        let track = s.rec.target().map_or(p.selected_track, |(t, _)| t);
        let plays = p
            .tracks
            .get(track)
            .is_some_and(|t| t.kind != model::TrackKind::Audio);
        // In MPE input a member channel's bend and controllers are one note's: the
        // instruments here have no per-note expression, so they are not played to all.
        let mut channel = 0;
        for note in &input {
            if !plays {
                break;
            }
            if let recorder::LiveNote::Channel { val } = *note {
                channel = val;
            }
            let member = s.rec.mpe() && channel != 0;
            s.audition.push(match *note {
                recorder::LiveNote::Bend { .. }
                | recorder::LiveNote::Modulation { .. }
                | recorder::LiveNote::Control { .. }
                    if member =>
                {
                    continue
                }
                recorder::LiveNote::Control { number, val } => piano_roll::Audition::Control {
                    track: track.min(usize::from(u16::MAX)) as u16,
                    number,
                    value: u16::from(val),
                },
                recorder::LiveNote::On { pitch, vel } => piano_roll::Audition::On {
                    pitch,
                    vel,
                    track: track.min(usize::from(u16::MAX)) as u16,
                },
                recorder::LiveNote::Off { pitch } => piano_roll::Audition::Off { pitch },
                // Bend and modulation reach a SoundFont or an external instrument as they are
                // played (and are recorded).
                recorder::LiveNote::Bend { val } => piano_roll::Audition::Control {
                    track: track.min(usize::from(u16::MAX)) as u16,
                    number: prowave_engine::PITCH_BEND_CONTROL,
                    value: val,
                },
                recorder::LiveNote::Channel { val } => piano_roll::Audition::Control {
                    track: track.min(usize::from(u16::MAX)) as u16,
                    number: model::NOTE_CHANNEL,
                    value: u16::from(val),
                },
                recorder::LiveNote::Modulation { val } => piano_roll::Audition::Control {
                    track: track.min(usize::from(u16::MAX)) as u16,
                    number: recorder::MODULATION_WHEEL,
                    value: u16::from(val),
                },
                // The engine has no sustain pedal or pressure for the keys yet: they are only
                // recorded.
                recorder::LiveNote::Sustain { .. }
                | recorder::LiveNote::Pressure { .. }
                | recorder::LiveNote::Zone { .. } => continue,
            });
        }
        // Record on an audio track is the audio recorder's (see `record_audio`).
        let midi = if s.rec.active() || s.rec.takes_a_new_take() || !audio_rec::takes_over(p) {
            recorder::update(&mut s.rec, p, &input)
        } else {
            recorder::Outcome::Nothing
        };
        match midi {
            recorder::Outcome::Started(t, r) => {
                s.tracks.select_only(t, r);
                s.piano.selected.clear();
            }
            recorder::Outcome::Finished(kept) => {
                s.tracks.set_primary(kept);
                s.piano.selected.clear();
            }
            recorder::Outcome::NoTrack => {
                s.status = Some(i18n::tr("Record: there is no instrument track").into());
            }
            recorder::Outcome::Nothing => {}
        }
        if std::mem::take(&mut s.capture_cmd) {
            match recorder::capture(&mut s.rec, p) {
                Some(region) => s.tracks.select_only(region.0, region.1),
                None => s.status = Some(i18n::tr("Capture Recording: nothing was played").into()),
            }
        }
        if s.rec.active() || !input.is_empty() {
            ctx.request_repaint();
        }
    }

    /// Audio inputs: opens the input while a track wants it and records the armed tracks.
    fn record_audio(&mut self, ctx: &egui::Context) {
        // What is played back is late by the output's delay and by delay compensation, so what
        // is played along with it is recorded that much later.
        let pdc_us = self.sync.as_ref().map_or(0, |sync| {
            let rate = sync.engine.sample_rate().max(1);
            let samples = pdc::total_latency(&self.project, rate as f32);
            (samples as u64 * 1_000_000 / u64::from(rate)).min(1_000_000) as u32
        });
        let latency_us = self
            .sync
            .as_mut()
            .map_or(0, |sync| sync.engine.state().output_latency_us)
            .saturating_add(pdc_us);
        let rate = self
            .sync
            .as_ref()
            .map_or(48_000, |s| s.engine.sample_rate());
        let latency_us = self.ui.recording_delay.compensation_us(latency_us, rate);
        let s = &mut self.ui;
        match s
            .audio_rec
            .update(&mut s.mixer.inputs, &mut self.project, latency_us, ctx)
        {
            audio_rec::Outcome::Finished(kept, warning) => {
                if kept.is_some() {
                    s.tracks.set_primary(kept);
                }
                if warning.is_some() {
                    s.status = warning;
                }
            }
            audio_rec::Outcome::Failed(message) => s.status = Some(message),
            audio_rec::Outcome::Nothing => {}
        }
        // On Slipstream the engine monitors the device's own input, so the recorder's feed (on
        // another clock) is dropped instead of replacing it.
        let recorder_feed = s.audio_rec.take_feed();
        if let Some(sync) = self.sync.as_mut() {
            let feed = match sync.engine.take_slipstream_feed() {
                Some(feed) => Some(feed),
                None if sync.engine.is_slipstream() => None,
                None => recorder_feed,
            };
            if let Some(feed) = feed {
                sync.engine
                    .send(prowave_engine::Command::SetInput(Some(feed)));
            }
        }
        if s.audio_rec.active() {
            redraw::next_frame(ctx);
        } else if s.audio_rec.listening() {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }

    /// The window while the Project Chooser is up: the menu bar and the chooser, with the
    /// File key commands and prompts still working.
    fn chooser_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if let Some(menu) = self.native_menu.as_mut() {
            menu.update(ctx, &mut self.project, &mut self.ui);
        }
        let typing = ctx.egui_wants_keyboard_input();
        keys::dispatch(ctx, &mut self.project, &mut self.ui, typing);
        if let Some(sync) = self.sync.as_mut() {
            sync.sync(&mut self.project);
        }
        // Audio files dropped on the chooser go into the open project.
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            self.ui.chooser = None;
            for path in dropped {
                self.import(&path, ctx);
            }
        }
        top_bar(ui, &mut self.project, &mut self.ui);
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| start_screen::show(ui, &mut self.ui));
        if let Some(cmd) = self.ui.file_cmd.take() {
            self.run_file_cmd(cmd, ctx);
        }
        menu_features::show_all(ctx, &mut self.project, &mut self.ui);
        self.handle_close_request(ctx);
        self.show_save_prompt(ctx);
        self.show_recover_prompt(ctx);
        window_chrome::resize_edges(ctx);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let _frame_time = bench::frame_timer();
        self.ui.has_path = self.path.is_some();
        let dt = ctx.input(|i| i.stable_dt) as f64;
        ui_scale::apply(&ctx, self.ui.ui_scale);
        tracks_area::poll_normalize(&ctx, &mut self.project, &mut self.ui);
        smart_tempo::poll(&ctx, &mut self.project, &mut self.ui);
        flex_edit::poll(&ctx, &mut self.project, &mut self.ui);
        aria_track::poll(&ctx, &mut self.project, &mut self.ui);
        groove::poll(&ctx, &mut self.project, &mut self.ui);
        groove_follow::poll(&mut self.project, &mut self.ui);
        if let Some(probe) = self.bench.as_mut() {
            if probe.frame(&ctx) {
                self.bench = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if let Some(shots) = self.shots.as_mut() {
            if shots.frame(&ctx) {
                self.shots = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if let Some(shot) = self.shot.as_mut() {
            if let Some(outcome) = shot.frame(&ctx) {
                self.shot = None;
                match outcome {
                    bench::ShotOutcome::Saved => {}
                    bench::ShotOutcome::Failed(message) => {
                        eprintln!("cannot save the picture: {message}");
                        self.shot_exit
                            .store(1, std::sync::atomic::Ordering::Release);
                    }
                    bench::ShotOutcome::TimedOut => {
                        eprintln!("the window did not hand out a picture in time");
                        self.shot_exit
                            .store(1, std::sync::atomic::Ordering::Release);
                    }
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if self.ui.chooser.is_some() {
            self.chooser_ui(ui, &ctx);
            return;
        }
        keys::capture(&ctx, &mut self.ui);
        // Read before the panels: Return leaves a text field in the frame it is pressed.
        let typing = ctx.egui_wants_keyboard_input();
        if let Some(menu) = self.native_menu.as_mut() {
            menu.update(&ctx, &mut self.project, &mut self.ui);
        }
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        for path in dropped {
            if !instruments::drop_file(&mut self.project, &mut self.ui, &path) {
                self.import(&path, &ctx);
            }
        }
        let panic = std::mem::take(&mut self.ui.midi_panic);
        if let Some(out) = self.midi_out.as_mut() {
            out.sync(&self.project);
            if panic {
                out.panic();
            }
        }
        self.follow_time_code(&ctx);
        self.follow_clock(&ctx);
        // Pattern and Drummer regions follow their length and the bars under them.
        self.project.refresh_generated();
        let bouncing = self.bounce.is_some();
        low_latency::apply(&mut self.project, self.ui.low_latency, bouncing);
        if let Some(sync) = self.sync.as_mut() {
            sync.sync(&mut self.project);
            automation::tick(&mut self.project);
            groups::propagate(&mut self.project, &mut self.ui.group_watch);
            if sync.needs_retry() {
                ctx.request_repaint();
            }
            let load = sync.take_dsp_load();
            self.ui.cpu_load = load.max(self.ui.cpu_load - dt as f32 * 0.8);
            // The HD meter holds its peak for about a second, like the CPU meter.
            self.ui.hd_load = sync.disk_load().max(self.ui.hd_load - dt as f32 * 0.8);
            if sync.underruns() > 0 {
                self.ui.status = Some(i18n::trf(
                    "disk too slow: {} underruns",
                    &[&sync.underruns()],
                ));
            }
        } else if self.project.playing {
            // No audio device: fall back to a UI-driven clock.
            let map = self.project.tempo_map();
            self.project.position_beats = map.advance(self.project.position_beats, dt);
        }
        if self.project.playing {
            redraw::next_frame(&ctx);
        }
        let master_peaks = self.sync.as_mut().map(|s| s.master_peaks());
        let mut meters = match self.sync.as_mut() {
            Some(sync) => mixer::Meters {
                tracks: sync.track_meters(self.project.tracks.len()),
                reduction: sync.gain_reduction(self.project.tracks.len()),
                fx_input: sync.fx_inputs(self.project.tracks.len()),
                pitch: sync.pitches(self.project.tracks.len()),
                master_reduction: sync.master_fx_meters().0,
                master_fx_input: sync.master_fx_meters().1,
                master: sync.master_peaks(),
            },
            None => mixer::Meters::default(),
        };
        if let Some(sync) = self.sync.as_mut() {
            pre_fader::fill(&mut meters, sync, &self.ui);
        }
        self.ui
            .audio_rec
            .show_levels(&self.project, &mut meters.tracks);
        let p = &mut self.project;
        let s = &mut self.ui;
        self.semaphore.tick(&ctx, p, s, &meters);

        top_bar(ui, p, s);
        egui::Panel::top("control")
            .exact_size(58.0)
            .frame(egui::Frame::new().fill(egui::Color32::from_gray(0x47)))
            .show(ui, |ui| transport::control_bar(ui, p, s, master_peaks));
        if s.show_library {
            egui::Panel::left("library")
                .exact_size(290.0)
                .frame(egui::Frame::new())
                .show(ui, |ui| library::show(ui, p, s));
        }
        if s.show_inspector {
            egui::Panel::left("inspector")
                .exact_size(inspector::WIDTH)
                .frame(egui::Frame::new())
                .show(ui, |ui| inspector::show(ui, p, s, &meters));
        }
        if s.show_toolbar {
            egui::Panel::top("toolbar")
                .exact_size(side_panes::TOOLBAR_HEIGHT)
                .show(ui, |ui| side_panes::toolbar(ui, p, s));
        }
        if s.browser.open.is_some() {
            egui::Panel::right("browser")
                .exact_size(file_browser::WIDTH)
                .show(ui, |ui| file_browser::show(ui, s));
        }
        if s.show_notes {
            egui::Panel::right("notes")
                .exact_size(side_panes::NOTES_WIDTH)
                .show(ui, |ui| side_panes::note_pad(ui, p));
        }
        if s.show_lists {
            egui::Panel::right("lists")
                .exact_size(event_list::WIDTH)
                .frame(egui::Frame::new())
                .show(ui, |ui| event_list::show(ui, p, s));
        }
        // Set again by the editor under the pointer, if one is shown.
        s.piano_focus = false;
        if s.show_mixer || s.bottom != Bottom::Mixer {
            // About half of the space under the control bar (500 points at most), so the Tracks
            // area keeps room on short screens, but never less than a whole channel strip tall:
            // a shorter panel cut every strip's fader off at the bottom (issue #36). The Piano
            // Roll can be pulled taller; the mixer has a fixed height, as in Logic. (It follows
            // the window, so it is never outside its range when the window shrinks.)
            let room = ui.available_height();
            let usual = (room * 0.48).clamp(160.0, 500.0);
            let panel = egui::Panel::bottom("bottom").frame(egui::Frame::new());
            let panel = if s.bottom == Bottom::Mixer {
                panel
                    .resizable(false)
                    .exact_size(mixer::panel_height(room, p, &s.mixer))
            } else {
                panel.resizable(true).default_size(usual)
            };
            panel.show(ui, |ui| match s.bottom {
                Bottom::Mixer if mixer_window::floats_over_dock(&ctx, s) => {
                    mixer_window::placeholder(ui)
                }
                Bottom::Mixer => mixer::show(ui, p, s, &meters),
                Bottom::PianoRoll => piano_roll::show(ui, p, s),
                Bottom::Pane(pane) => editor_pane::dock(ui, p, s, pane),
            });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| tracks_area::show(ui, p, s, &meters));
        fx_ui::show(&ctx, p, s, &meters);
        mixer_window::show(&ctx, p, s, &meters);
        s.fx_tap.update(self.sync.as_mut());
        plugin_manager::show(&ctx, p, s);
        lantern::show(&ctx, p, &mut s.lantern, self.midi_out.as_ref());
        tidegauge_ui::show(&ctx, &mut s.tidegauge, self.sync.as_mut());
        chartroom::show(&ctx, p, s);
        shelf_ui::show(&ctx, p, s);
        skimmer_ui::show(&ctx, p, s);
        capstone_ui::frame(&mut s.capstone, p, &ctx);
        aria_track::show(&ctx, p, s);
        hosted_plugins::idle();
        automation::show(&ctx, p, s);
        menu_features::show_all(&ctx, p, s);
        keys::show(&ctx, s);
        undo_history::show(&ctx, p, s, &mut self.history);

        side_panes::quick_help(&ctx, &mut self.ui);
        for path in std::mem::take(&mut self.ui.open_paths) {
            self.import(&path, &ctx);
        }
        if let Some(path) = self.ui.loop_pick.take() {
            let bar = self
                .project
                .beats_to_bar(self.project.position_beats)
                .floor() as f32
                + 1.0;
            let target = loops::Target { track: None, bar };
            loops::add(&self.project, &mut self.ui, &path, target);
        }
        live::drive(
            &mut self.project,
            &mut self.ui,
            self.sync.as_mut().map(|s| &mut s.engine),
        );
        let movie_added = movie_jobs::poll(&mut self.project, &mut self.ui, &ctx);
        if loops::poll(&mut self.project, &mut self.ui, &ctx) || movie_added {
            self.history.record(&self.project);
        }
        self.record_audio(&ctx);
        self.run_bounce(&ctx);
        self.play_and_record_midi(&ctx);
        if std::mem::take(&mut self.ui.update_check) {
            self.updater.start_check(true);
        }
        let unsaved = || file_commands::content(&self.project) != self.saved;
        if self.updater.show(&ctx, &unsaved) == updater::Action::Quit {
            self.tidemark.quit_confirmed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // Forward live notes (piano keys, note auditioning) to the engine.
        // Notes on tracks past the engine's limit are silent, like the rest of those tracks.
        // A rejected event stays queued (with everything after it, to keep On/Off order)
        // and is retried next frame, so a Note Off is never lost.
        if let Some(sync) = self.sync.as_mut() {
            let mut sent = 0;
            for ev in &self.ui.audition {
                let cmd = match *ev {
                    piano_roll::Audition::On { track, .. }
                        if usize::from(track) >= prowave_engine::MAX_TRACKS =>
                    {
                        None
                    }
                    piano_roll::Audition::On { pitch, vel, track } => {
                        Some(prowave_engine::Command::NoteOn { pitch, vel, track })
                    }
                    piano_roll::Audition::Off { pitch } => {
                        Some(prowave_engine::Command::NoteOff { pitch })
                    }
                    piano_roll::Audition::Control { track, .. }
                        if usize::from(track) >= prowave_engine::MAX_TRACKS =>
                    {
                        None
                    }
                    piano_roll::Audition::Control {
                        track,
                        number,
                        value,
                    } => Some(prowave_engine::Command::LiveControl {
                        track,
                        number,
                        value,
                    }),
                };
                if cmd.is_some_and(|cmd| !sync.engine.send(cmd)) {
                    break;
                }
                sent += 1;
            }
            self.ui.audition.drain(..sent);
            if !self.ui.audition.is_empty() {
                ctx.request_repaint();
            }
        } else {
            self.ui.audition.clear();
        }
        keys::dispatch(&ctx, &mut self.project, &mut self.ui, typing);
        if let Some(cmd) = self.ui.file_cmd.take() {
            self.run_file_cmd(cmd, &ctx);
        }
        if let Some(cmd) = self.ui.midi_cmd.take() {
            self.run_midi_cmd(cmd);
        }
        if std::mem::take(&mut self.ui.export_xml_cmd) {
            self.export_score();
        }
        if let Some(cmd) = self.ui.import_cmd.take() {
            self.run_import_cmd(cmd, &ctx);
        }
        if std::mem::take(&mut self.ui.import_audio_cmd) {
            self.import_audio_file(&ctx);
        }
        if std::mem::take(&mut self.ui.bounce_cmd) {
            self.start_bounce();
        }
        if std::mem::take(&mut self.ui.export_track_cmd) {
            self.export_track();
        }
        if std::mem::take(&mut self.ui.bounce_region_cmd) {
            self.bounce_region_in_place();
        }
        if std::mem::take(&mut self.ui.bounce_join_cmd) {
            self.bounce_and_join();
        }
        if std::mem::take(&mut self.ui.open_band_cmd) {
            self.import_band(&ctx);
        }
        if std::mem::take(&mut self.ui.reveal_cmd) {
            self.reveal_project();
        }
        // The Audio tab shows the running output, its buffer size included, so it is read each frame.
        if self.ui.settings_tab == Some(project_settings::SettingsTab::Audio) {
            self.ui.audio_info = self.sync.as_mut().map(|s| s.audio_info());
        }
        project_settings::show(&ctx, &mut self.project, &mut self.ui);
        if let Some(prefs) = self.ui.audio_request.take() {
            self.restart_audio(prefs);
        }
        track_dialogs::show(&ctx, &mut self.project, &mut self.ui);
        logicx::show_report(&ctx, &mut self.ui.logicx_report);
        new_track_dialog::show(&ctx, &mut self.project, &mut self.ui);
        stack_dialog::show(&ctx, &mut self.project, &mut self.ui);
        midi_fx_ui::show(&ctx, &mut self.project, &mut self.ui);
        transform_ui::show(&ctx, &mut self.project, &mut self.ui);
        smart_tempo::show(&ctx, &mut self.project, &mut self.ui);
        group_editor::show(&ctx, &mut self.project, &mut self.ui);
        let typed = self
            .project
            .tracks
            .get(self.project.selected_track)
            .map(|t| t.name.clone());
        let drum_kit = self
            .project
            .tracks
            .get(self.project.selected_track)
            .is_some_and(|t| {
                t.drums.is_some()
                    || t.acoustic.is_some()
                    || t.soundfont.as_ref().is_some_and(|sf| sf.bank == 128)
            });
        self.ui.typing.follow_track(
            typed.as_ref().map(|_| self.project.selected_track),
            drum_kit,
        );
        musical_typing::show(&ctx, &mut self.ui.typing, typed.as_deref());
        drum_machine_ui::show(&ctx, &mut self.project, &mut self.ui);

        inkwave::show(&ctx, &mut self.project, &mut self.ui);
        lookout_ui::show(&ctx, &mut self.ui);

        deepwater_ui::show(&ctx, &mut self.project, &mut self.ui);
        ripplegrid::show(&ctx, &mut self.project, &mut self.ui);

        tinge::show(&ctx, &mut self.project, &mut self.ui);

        deepwater_ui::show(&ctx, &mut self.project, &mut self.ui);
        crest::show(&ctx, &mut self.project, &mut self.ui);

        self.handle_close_request(&ctx);
        self.tidemark_tick(&ctx);
        self.show_save_prompt(&ctx);
        self.show_recover_prompt(&ctx);
        self.show_revert_prompt(&ctx);
        self.track_history(&ctx);
        window_chrome::resize_edges(&ctx);
    }
}

/// The in-window menu bar; on macOS, where the menus are in the system menu bar, only a line
/// for errors and warnings while there is one.
fn top_bar(ui: &mut egui::Ui, p: &mut Project, s: &mut UiState) {
    let frame = egui::Frame::side_top_panel(ui.style()).fill(menus::bar_fill(s.light_menus));
    if menus::IN_WINDOW {
        let bar = egui::Panel::top("menu")
            .frame(frame)
            .show(ui, |ui| menus::menu_bar(ui, p, s));
        if window_chrome::CUSTOM {
            let fg = menus::bar_text(s.light_menus);
            window_chrome::bar_controls(ui, bar.response.rect, bar.inner + 8.0, fg);
        }
    } else if menus::has_status(p, s) {
        egui::Panel::top("status")
            .frame(frame)
            .show(ui, |ui| ui.horizontal(|ui| menus::status_line(ui, p, s)));
    }
}

/// Starts the engine as the choice says: on Slipstream when asked for (macOS, Windows and Linux,
/// default output), falling back to the usual way if that cannot start.
fn start_engine(
    prefs: &audio_prefs::AudioPrefs,
) -> Result<prowave_engine::Engine, prowave_engine::EngineError> {
    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    if prefs.slipstream && prefs.device.is_none() {
        match prowave_engine::Engine::start_slipstream(prefs.buffer) {
            Ok(engine) => return Ok(engine),
            Err(e) => tracing::warn!("Slipstream could not start ({e}); using the usual output"),
        }
    }
    prowave_engine::Engine::start_on(prefs.device.as_deref(), prefs.buffer)
}

/// Opens the output the saved choice asks for. A saved device that is gone, or will not start,
/// gives the system's default output instead; the flag tells the caller that happened.
fn open_output(
    prefs: &audio_prefs::AudioPrefs,
) -> Result<(prowave_engine::Engine, bool), prowave_engine::EngineError> {
    match start_engine(prefs) {
        Ok(engine) => Ok((engine, false)),
        Err(e) if prefs.device.is_some() => {
            tracing::warn!("saved audio output failed ({e}); using the system default");
            prowave_engine::Engine::start_on(None, prefs.buffer).map(|engine| (engine, true))
        }
        Err(e) => Err(e),
    }
}

/// The MIDI sender for one engine: it plays the engine's note, time code and clock queues out
/// on the project's ports.
fn start_midi_out(sync: &mut engine_sync::EngineSync) -> Option<midi_out::MidiOut> {
    sync.take_midi_out()
        .zip(sync.take_mtc_out())
        .zip(sync.take_clock_out())
        .map(|((notes, mtc), clock)| {
            midi_out::MidiOut::start(midi_out::Queues { notes, mtc, clock })
        })
}

/// Log to stderr; `RUST_LOG` overrides the default (warnings, plus info from ProWave; the
/// Vulkan loader's harmless layer-manifest warnings from `wgpu_hal` are hidden).
fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn,wgpu_hal=error,prowave=info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
}

/// The Pro Wave logo, 256×256 with transparency (generated from dist/icons/prowave-1024.png).
const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon-256.png");

/// The Flex and Smart Tempo layout pictures (`PROWAVE_SHOT_SCENE=flex…`): a drum loop on an
/// audio track, made in the temporary folder, with Flex markers, a Flex Pitch MIDI track and
/// a Groove Track; `flexeditor` opens the Smart Tempo Editor on it, `flexmenu` the loop's
/// right-click menu and `flexgroove` a track's.
fn shot_flex_scene(app: &mut App, ctx: &egui::Context, kind: &str) {
    let dir = std::env::temp_dir().join("prowave-shots");
    let _ = std::fs::create_dir_all(&dir);
    let wav = dir.join("Drum Loop.wav");
    // Two bars of a 96 BPM beat: kick, snare and hats, a little late here and there.
    let rate = 44_100usize;
    let beat = 60.0 / 96.0;
    let frames = (beat * 8.0 * 2.0 * rate as f64) as usize;
    let mut v = vec![0f32; frames];
    let mut seed = 7u32;
    for k in 0..32 {
        let t = k as f64 * beat / 2.0 + if k % 4 == 3 { 0.025 } else { 0.0 };
        let at = (t * rate as f64) as usize;
        let (len, level, low) = match k % 4 {
            0 => (9000, 0.9, true),
            2 => (6000, 0.8, false),
            _ => (2500, 0.07, false),
        };
        for i in 0..len {
            if at + i >= frames {
                break;
            }
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
            let decay = (-(i as f32) / (len as f32 / 5.0)).exp();
            let body = if low {
                (i as f32 * 60.0 * std::f32::consts::TAU / rate as f32).sin()
            } else {
                noise
            };
            v[at + i] += body * level * decay;
        }
    }
    let stereo: Vec<f32> = v.iter().flat_map(|s| [*s, *s]).collect();
    if prowave_engine::write_wav(&wav, &stereo, rate as u32).is_err() {
        return;
    }
    let pr = &mut app.project;
    pr.position_beats = 0.0;
    if import::import_audio(pr, &wav, ctx).is_err() {
        return;
    }
    let t = pr.tracks.len() - 1;
    pr.tracks[t].regions[0].start_bar = 3.0;
    // Move the audio track near the top, where the pictures see it.
    let track = pr.tracks.remove(t);
    pr.tracks.insert(5, track);
    let t = 5;
    flex_edit::set_mode(pr, t, 0, prowave_engine::FlexMode::Rhythmic);
    if let Some(f) = pr.tracks[t].regions[0]
        .audio
        .as_mut()
        .and_then(|a| a.flex.as_mut())
    {
        f.markers = flex_edit::markers_from(
            (1..32).map(|k| (k as f64 * beat / 2.0, k as f64 * beat / 2.0 * 0.98)),
        );
    }
    groove::set_groove_track(pr, Some(t));
    pr.tracks[0].params.follow_groove = true;
    pr.selected_track = t;
    app.ui.tracks.select_only(t, 0);
    match kind {
        "editor" => smart_tempo::open_editor(&app.project, &mut app.ui, t, 0),
        "menu" => app.ui.tracks.shot_menu = Some((t, Some(0))),
        "groove" => app.ui.tracks.shot_menu = Some((0, None)),
        _ => {}
    }
}

/// The Mixer layout pictures (`PROWAVE_SHOT_SCENE=mix…`): the demo project playing, with two
/// Aux strips (a reverb and a delay), sends to them, effects on the strips, a compressor
/// working, and automation in its different modes. `mixfx` also opens the compressor's window,
/// `mixeq` the Channel EQ's, `mixspace` the Space Designer's and `mixauto` the Automation editor;
/// `mixplugin` puts a hosted plug-in on a strip and opens its window, `mixplugins` opens the
/// Plugin Manager, `mixnewtrack` the Create New Track dialog.
fn shot_mixer_scene(app: &mut App, ctx: &egui::Context, kind: &str) {
    use model::{AutoMode, AutoTarget, Insert, SendSlot, TrackKind};
    use prowave_engine::FxKind;
    let p = &mut app.project;
    let aux = |p: &mut model::Project, name: &str, kind: FxKind, mix: usize| {
        let i = p.add_track(TrackKind::Aux);
        p.tracks[i].name = name.into();
        let mut fx = Insert::new(kind);
        fx.params[mix] = 1.0;
        p.tracks[i].inserts = vec![fx];
        p.tracks[i].volume_db = -4.0;
    };
    aux(p, "Hall Reverb", FxKind::Reverb, 3);
    aux(p, "Echo", FxKind::Delay, 4);
    let at =
        |p: &model::Project, name: &str| p.tracks.iter().position(|t| t.name == name).unwrap_or(0);
    let piano = at(p, "Classic Electric Piano");
    let grand = at(p, "Steinway Grand Piano");
    let pad = at(p, "Analog Pad");
    let drums = at(p, "Drummer");
    let bass = at(p, "Electric Bass");
    let vocal = at(p, "Lead Vocal");
    for (t, a, b) in [
        (piano, 0.45, 0.30),
        (grand, 0.35, 0.0),
        (pad, 0.60, 0.25),
        (bass, 0.20, 0.0),
        (vocal, 0.58, 0.42),
    ] {
        let mut v = vec![SendSlot {
            bus: Some(1),
            level: a,
            pre: t == pad,
        }];
        if b > 0.0 {
            v.push(SendSlot {
                bus: Some(2),
                level: b,
                pre: false,
            });
        }
        p.tracks[t].sends = v;
    }
    // A broad boost low and high, a notch in the middle.
    let mut eq = Insert::new(FxKind::ChannelEq);
    let old = prowave_fx::channel_eq::from_three_band(&[4.0, -3.5, 600.0, 1.4, 5.0]);
    eq.params[..old.len()].copy_from_slice(&old);
    p.tracks[piano].inserts = vec![Insert::new(FxKind::Delay), eq];
    let mut eq2 = Insert::new(FxKind::ChannelEq);
    let old = prowave_fx::channel_eq::from_three_band(&[-2.0, 5.0, 2500.0, 0.9, 1.0]);
    eq2.params[..old.len()].copy_from_slice(&old);
    let mut comp = Insert::new(FxKind::Compressor);
    comp.params[0] = -34.0;
    comp.params[1] = 6.0;
    if kind == "vortex" {
        // The Vortex Pulse pedal, with a good deal of Sustain.
        comp = Insert::new(FxKind::VortexPulse);
        comp.params[prowave_engine::vortex_pulse::idx::SUSTAIN] = 7.0;
        comp.params[prowave_engine::vortex_pulse::idx::LEVEL] = 7.0;
    }
    if kind == "plumbline" {
        // Plumbline in A minor, retuning in 35 ms.
        comp = Insert::new(FxKind::Plumbline);
        comp.params[0] = 10.0;
        comp.params[1] = 2.0;
        comp.params[3] = 35.0;
    }
    if kind == "hornet" {
        // The Hornet Compressor's faceplate, with the Input up and a fast attack.
        comp = Insert::new(FxKind::FetComp);
        comp.params[prowave_engine::hornet::idx::INPUT] = 14.0;
        comp.params[prowave_engine::hornet::idx::ATTACK] = 6.0;
    }
    p.tracks[grand].inserts = vec![eq2, comp];
    let mut multi = Insert::new(FxKind::MultiEq);
    multi.params[..16].copy_from_slice(&[
        70.0, 3.0, 200.0, -4.0, 1.2, 700.0, 2.5, 1.5, 2200.0, -3.0, 2.0, 5500.0, 5.0, 1.0, 11000.0,
        -2.0,
    ]);
    p.tracks[pad].inserts = vec![Insert::new(FxKind::Chorus), multi];
    // A noise gate and a limiter on the vocal, and a group of the two pianos.
    let mut gate = Insert::new(FxKind::Gate);
    gate.params[0] = -38.0;
    let mut limiter = Insert::new(FxKind::Limiter);
    limiter.params[0] = 9.0;
    limiter.params[1] = -3.0;
    p.tracks[vocal].inserts = vec![gate, limiter];
    if let Some(g) = p.add_group("Keys") {
        p.assign_group(piano, Some(g));
        p.assign_group(grand, Some(g));
    }
    for (t, mode) in [
        (piano, AutoMode::Read),
        (grand, AutoMode::Read),
        (pad, AutoMode::Touch),
        (drums, AutoMode::Latch),
        (bass, AutoMode::Off),
    ] {
        p.tracks[t].auto.mode = mode;
    }
    for (beat, db) in [
        (0.0, -9.0),
        (16.0, -3.2),
        (32.0, -9.0),
        (48.0, -1.0),
        (64.0, -12.0),
    ] {
        p.tracks[piano].auto.set_point(AutoTarget::Volume, beat, db);
    }
    for (beat, pan) in [(0.0, -0.6), (24.0, 0.6), (48.0, -0.2)] {
        p.tracks[piano].auto.set_point(AutoTarget::Pan, beat, pan);
    }
    p.tracks[grand]
        .auto
        .set_point(AutoTarget::Volume, 0.0, -4.0);
    // The Tape Delay's feedback follows a lane with bent stretches.
    let feedback = AutoTarget::Fx { slot: 0, param: 1 };
    for (beat, v) in [(0.0, 0.2), (16.0, 0.8), (40.0, 0.35), (60.0, 0.9)] {
        p.tracks[piano].auto.set_point(feedback, beat, v);
    }
    p.tracks[piano].auto.fx[0].points[0].curve = 0.7;
    p.tracks[piano].auto.fx[0].points[1].curve = -0.6;
    p.tracks[piano].auto.shown = feedback;
    let (piano_t, grand_t) = (piano, grand);
    p.selected_track = grand_t;
    p.position_beats = 16.0;
    p.playing = true;
    app.ui.show_mixer = true;
    app.ui.bottom = Bottom::Mixer;
    match kind {
        "fx" | "hornet" | "vortex" | "plumbline" => {
            app.ui.mixer.fx_window = Some((grand_t, 1));
            if kind == "plumbline" {
                #[allow(deprecated)]
                let id = egui::Id::new(("plumbline_window", grand_t, 1usize));
                plumbline_ui::seed_history(ctx, id);
            }
        }
        "lantern" => {
            app.ui.lantern.open = true;
            lantern::demo();
        }

        "tidegauge" => app.ui.tidegauge.open = true,
        "tidegaugek" => {
            app.ui.tidegauge.open = true;
            app.ui.tidegauge.k_scale = Some(14);
        }
        // The Chartroom with "mix" typed.
        "chartroom" => {
            chartroom::toggle(&mut app.ui.chartroom);
            app.ui.chartroom.type_for_picture("mix");
        }

        "skimmer" => app.ui.skimmer.open = true,

        "tideswing" | "riptide" | "breakwater" | "whitecap" => {
            let kind = match kind {
                "riptide" => FxKind::FreqShift,
                "breakwater" => FxKind::SoftClip,
                "whitecap" => FxKind::Transient,
                _ => FxKind::AutoPan,
            };
            let mut insert = Insert::new(kind);
            if kind == FxKind::FreqShift {
                insert.params[prowave_engine::riptide::idx::SHIFT] = 140.0;
                insert.params[prowave_engine::riptide::idx::FEEDBACK] = 35.0;
            }
            app.project.tracks[grand_t].inserts[1] = insert;
            app.ui.mixer.fx_window = Some((grand_t, 1));
        }
        "eq" => app.ui.mixer.fx_window = Some((piano_t, 1)),
        "multi" => app.ui.mixer.fx_window = Some((pad, 1)),
        "chorus" => app.ui.mixer.fx_window = Some((pad, 0)),
        "limiter" => app.ui.mixer.fx_window = Some((vocal, 1)),
        "delay" => {
            let echo = app
                .project
                .tracks
                .iter()
                .position(|t| t.name == "Echo")
                .unwrap_or(0);
            app.ui.mixer.fx_window = Some((echo, 0));
        }
        "master" => {
            // The Mastering Glue preset on the Stereo Out strip.
            let mut glue = Insert::new(FxKind::Reverb);
            glue.params = space_designer_ui::mastering_preset(0);
            app.project.master_inserts = vec![glue];
            app.ui.mixer.fx_window = Some((mixer::MASTER_STRIP, 0));
        }
        "space" => {
            app.project.tracks[bass].inserts = vec![Insert::new(FxKind::Reverb)];
            app.ui.mixer.fx_window = Some((bass, 0));
        }
        // A hosted plug-in's window: the first Audio Unit the system lists (macOS has its
        // own), since no plug-in file is certain to be installed.
        "plugin" => {
            if let Some(info) = prowave_plugin_host::scan_audio_units().first() {
                let hosted = Insert::new_hosted(hosted_plugins::add(info, None));
                app.project.tracks[bass].inserts = vec![hosted];
                app.ui.mixer.fx_window = Some((bass, 0));
            }
        }
        "plugins" => app.ui.show_plugin_manager = true,
        "newtrack" => app.ui.new_track.open(),
        "auto" => {
            app.ui.mixer.auto_editor.track = Some(piano_t);
            app.ui.mixer.auto_editor.span = 72.0;
        }
        _ => {}
    }
}

/// The window's class (Wayland: its app id). Wayland desktops find the icon and the menu entry
/// by the `.desktop` file's name, which is `prowave-studio` for the packages and the Flatpak's
/// own id inside a Flatpak, so the class is the same; X11 desktops use `StartupWMClass`.
fn window_app_id() -> String {
    std::env::var("FLATPAK_ID")
        .ok()
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| "prowave-studio".to_string())
}

/// What `--help` prints.
fn print_help() {
    println!(
        "Pro Wave {} — a music production app in Rust (egui + cpal)",
        env!("CARGO_PKG_VERSION")
    );
    println!();
    println!("Usage: prowave [options] [project.prowave] [audio files...]");
    println!();
    println!("  --play                    start playing on launch");
    println!("  --piano                   open the Piano Roll on launch");
    println!("  -h, --help                print this help and exit");
    println!("  -V, --version             print the version and exit");
    println!("  --bench <file>            measure startup, memory and DSP load, then exit");
    println!(
        "  --layout-shots <folder>   save pictures of the layout at four window sizes, then exit"
    );
    println!("  --screenshot <file.png>   save one picture of the window, then exit");
    println!("  --scan-ladspa <file>      list the plug-ins in a LADSPA library, then exit (the");
    println!("                            Plugin Manager reads each library in a child process)");
    println!("  --scan-vamp <file>        list the analysers in a Vamp library, then exit");
    println!();
    println!("A .prowave path opens that project; other paths are imported as audio files.");
}

fn main() -> eframe::Result {
    // The Plugin Manager reads each plug-in library in a copy of this program, so a plug-in
    // that crashes or hangs does not take the app with it: print what is in it and go.
    {
        let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
        if let [_, flag, path] = args.as_slice() {
            if flag == "--scan-ladspa" {
                std::process::exit(plugins::scan_main(std::path::Path::new(path)));
            }
            if flag == "--scan-vamp" {
                std::process::exit(vamp::scan_main(std::path::Path::new(path)));
            }
        }
    }
    bench::mark_start();
    // Started by an update that is waiting for the program to close: put the update in place.
    if updater::run_helper_if_requested() {
        return Ok(());
    }
    let all_args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    // A plug-in's own process is this program started with `--plugin-host` (see `plugins`): it
    // serves the plug-in and never comes back here.
    prowave_plugin_host::serve_if_requested(&all_args);
    // The child process that lists one plug-in file's plug-ins (see `plugins`).
    if hosted_plugins::run_scan_if_requested(&all_args) {
        return Ok(());
    }
    // `--version` and `--help` answer without opening a window.
    let flag = |name: &str| {
        let name = std::ffi::OsStr::new(name);
        all_args.iter().any(|a| a.as_os_str() == name)
    };
    if flag("--version") || flag("-V") {
        println!("Pro Wave {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if flag("--help") || flag("-h") {
        print_help();
        return Ok(());
    }
    let bench_out = bench::requested(&all_args);
    let shots_dir = bench::shots_requested(&all_args);
    let shot_out = bench::screenshot_requested(&all_args);
    // A `--screenshot` without a file is an error before the window opens: the session it
    // would otherwise start is not a measuring run and may change the user's settings.
    if shot_out.is_none() && all_args.iter().any(|a| a == bench::SCREENSHOT_ARG) {
        eprintln!("--screenshot needs a file name, for example: prowave --screenshot shot.png");
        std::process::exit(2);
    }
    let shot_exit = std::sync::Arc::new(std::sync::atomic::AtomicI32::new(0));
    if bench_out.is_none() && shots_dir.is_none() && shot_out.is_none() {
        updater::clean_up_after_update();
    }
    // Measuring runs leave the user's settings (recent projects, size) alone.
    let measuring = bench_out.is_some() || shots_dir.is_some() || shot_out.is_some();
    // Release builds: on a crash, write a report to the temp folder instead of a raw panic.
    human_panic::setup_panic!(human_panic::Metadata::new(
        "Pro Wave",
        env!("CARGO_PKG_VERSION")
    ));
    init_logging();
    i18n::init();
    project_io::remove_stale_media(
        std::time::Duration::from_secs(7 * 24 * 3600),
        &tidemark::protected_media_dirs(&tidemark::root()),
    );
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1600.0, 980.0])
        // Smaller than this the panels have no room left, even scaled down.
        .with_min_inner_size([800.0, 520.0])
        // Fill the screen, as Logic does; on a small screen 1600 x 980 would not fit.
        .with_maximized(true)
        // Just the app name, on every system: no project name or view in the title bar.
        .with_title("Pro Wave")
        // Window class: lets Linux desktops match the window to its .desktop entry and icon.
        .with_app_id(window_app_id())
        // Windows and Linux: no title bar from the system; the menu bar row has the window
        // buttons (see window_chrome.rs).
        .with_decorations(!window_chrome::CUSTOM);
    // Title bar / taskbar icon. A broken icon must not stop the app from starting.
    // macOS takes the Dock icon from the app bundle (prowave.icns, on the macOS icon tile);
    // setting one here would swap it for the bare logo once the app is running. An empty
    // icon tells eframe to leave the Dock icon alone instead of using its default egui logo.
    if cfg!(target_os = "macos") {
        viewport = viewport.with_icon(egui::IconData::default());
    } else {
        match eframe::icon_data::from_png_bytes(APP_ICON_PNG) {
            Ok(icon) => viewport = viewport.with_icon(icon),
            Err(e) => tracing::warn!("app icon could not be decoded: {e}"),
        }
    }
    // `--screenshot`: a picture without stealing the focus, so whoever asked for it keeps
    // working in their own window while the app draws.
    if shot_out.is_some() {
        viewport = viewport.with_active(false);
    }
    let wgpu_options = graphics::config();
    let started_backends = graphics::started_backends(&wgpu_options);
    let opts = eframe::NativeOptions {
        viewport,
        wgpu_options,
        // macOS activates a newly launched app and puts it in front; the picture must not
        // pull the user away from what they are doing.
        #[cfg(target_os = "macos")]
        event_loop_builder: shot_out.as_ref().map(|_| {
            Box::new(
                |builder: &mut winit::event_loop::EventLoopBuilder<eframe::UserEvent>| {
                    use winit::platform::macos::EventLoopBuilderExtMacOS as _;
                    builder.with_activate_ignoring_other_apps(false);
                },
            ) as eframe::EventLoopBuilderHook
        }),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Pro Wave",
        opts,
        Box::new(|cc| {
            redraw::set_software(cc.wgpu_render_state.as_ref().is_some_and(|rs| {
                rs.adapter.get_info().device_type == eframe::wgpu::DeviceType::Cpu
            }));
            theme::apply(&cc.egui_ctx);
            // Cmd/Ctrl + = / - / 0 resize the interface through `ui_scale` instead, which
            // also keeps the fit for small windows.
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            // The plug-ins of the last run are listed at once, and the scan for new, changed and
            // removed ones runs in the background, as Logic does at every start.
            hosted_plugins::set_repaint(&cc.egui_ctx);
            hosted_plugins::scan(false);
            // Every start begins clean; the picture runs need something to show.
            let project = if shots_dir.is_some() || shot_out.is_some() {
                Project::demo()
            } else {
                Project::empty()
            };
            let mut audio_error = None;
            let mut midi_out = None;
            let prefs = audio_prefs::AudioPrefs::load();
            let sync = match open_output(&prefs) {
                Ok((e, fell_back)) => {
                    if fell_back {
                        audio_error = Some(
                            i18n::tr(
                                "The saved output device is not available; using the system default",
                            )
                            .to_string(),
                        );
                    }
                    let mut sync = engine_sync::EngineSync::new(e, &project);
                    if !measuring {
                        midi_out = start_midi_out(&mut sync);
                    }
                    Some(sync)
                }
                Err(err) => {
                    tracing::warn!("audio disabled: {err}");
                    audio_error =
                        Some(i18n::trf("No sound: {}. Check your audio device.", &[&err]));
                    None
                }
            };
            let mut app = App {
                saved: file_commands::content(&project),
                semaphore: semaphore::Semaphore::default(),
                tidemark: if measuring {
                    tidemark::Tidemark::off()
                } else {
                    tidemark::Tidemark::start()
                },
                history: undo::History::new(&project),
                project,
                ui: UiState {
                    audio_prefs: prefs,
                    low_latency: low_latency::LowLatency::load(),
                    recording_delay: recording_delay::RecordingDelay::load(),
                    quick_access: quick_access::QuickAccess::load(),
                    ..UiState::new()
                },
                sync,
                bounce: None,
                region_bounce: None,
                path: None,
                native_menu: None,
                bench: bench_out.clone().map(bench::Probe::new),
                shots: shots_dir.clone().map(bench::LayoutShots::new),
                shot: shot_out.clone().map(bench::Screenshot::new),
                shot_exit: shot_exit.clone(),
                frames_since_record: 0,
                midi: (!measuring).then(midi_in::MidiIn::new),
                midi_out,
                mtc_in: (!measuring).then(|| mtc_in::MtcIn::new(cc.egui_ctx.clone())),
                clock_in: clock_in::ClockIn::default(),
                clock_follow: clock_follow::ClockFollower::default(),
                chase: mtc_in::Chase::default(),
                updater: updater::Updater::new(),
            };
            if !measuring {
                app.ui.update_auto = updater::auto_enabled();
                app.updater.check_at_startup();
            }
            #[cfg(target_os = "macos")]
            {
                app.native_menu = Some(native_menu::NativeMenu::install(&cc.egui_ctx));
            }
            app.ui.status = audio_error;
            if let Some(n) = measuring
                .then(|| {
                    std::env::var("PROWAVE_BENCH_TRACKS")
                        .ok()?
                        .parse::<usize>()
                        .ok()
                })
                .flatten()
            {
                app.project = bench::many_tracks(n.clamp(1, 1000));
                app.saved = file_commands::content(&app.project);
                app.history.reset(&app.project);
            }
            if app.shots.is_some() {
                // The pictures also show the Tempo track, with a few tempo changes.
                app.ui.tracks.show_tempo = true;
                app.ui.tracks.show_markers = true;
                app.ui.tracks.show_signatures = true;
                app.project.set_signature_from(5, (3, 4));
                app.project.set_signature_from(9, (6, 8));
                // A VCA and an External MIDI track near the front, to see their strips.
                {
                    use model::{Track, TrackKind};
                    let pr = &mut app.project;
                    pr.tracks.insert(1, Track::new("VCA 1", TrackKind::Vca));
                    pr.vca_inserted(1);
                    let mut ext = Track::new("External MIDI 1", TrackKind::ExternalMidi);
                    ext.midi_port = Some("USB MIDI Interface".into());
                    ext.midi_channel = 3;
                    pr.tracks.insert(2, ext);
                    pr.vca_inserted(2);
                    pr.assign_vca(0, Some(1));
                    pr.assign_vca(3, Some(1));
                    pr.tracks[1].volume_db = -4.0;
                }
                if let Some(r) = app
                    .project
                    .tracks
                    .get_mut(4)
                    .and_then(|t| t.regions.get_mut(0))
                {
                    r.params.fade_in = 4.0;
                    r.params.fade_out = 8.0;
                }
                for (bar, name) in [(0.0, "Intro"), (4.0, "Verse"), (12.0, "Chorus")] {
                    let i = app.project.add_marker(app.project.bar_to_beats(bar));
                    app.project.markers[i].name = name.into();
                }
                app.project.add_tempo_change(32.0, 132.0);
                app.project.add_tempo_change(48.0, 104.0);
                // A tempo curve from the first change to the second.
                app.project.set_tempo_ramp(1, true);
                // `PROWAVE_SHOT_SCENE=pattern` or `drummer` opens that editor on a new region
                // of the Drummer track.
                let scene = std::env::var("PROWAVE_SHOT_SCENE").unwrap_or_default();
                // `midi-out`: the External MIDI track selected, with a program and a bank set.
                if scene == "midi-out" {
                    if let Some(ti) = app
                        .project
                        .tracks
                        .iter()
                        .position(|t| t.kind == crate::model::TrackKind::ExternalMidi)
                    {
                        app.project.selected_track = ti;
                        app.project.tracks[ti].midi_program = Some(40);
                        app.project.tracks[ti].midi_bank = Some(2);
                        app.ui.inspector.track_open = true;
                    }
                }
                // `select-all`: every region selected (Edit > Select All).
                if scene == "select-all" {
                    app.ui.tracks.select_all(&app.project);
                }
                // `tracks-extras`: the Master strip, two hidden header parts and a chosen icon.
                if scene == "tracks-extras" {
                    app.project.show_master_track = true;
                    app.project.header_hidden = vec![
                        crate::model::HeaderPart::Pan,
                        crate::model::HeaderPart::Volume,
                    ];
                    app.project.tracks[0].icon = Some(crate::track_icons::IconKind::Guitar);
                }
                // `settings-metronome` and the like open Project Settings on that tab.
                app.ui.settings_tab = match scene.as_str() {
                    "settings-general" => Some(project_settings::SettingsTab::General),
                    "settings-sync" => Some(project_settings::SettingsTab::Synchronization),
                    "settings-metronome" => Some(project_settings::SettingsTab::Metronome),
                    "settings-recording" => Some(project_settings::SettingsTab::Recording),
                    "settings-tuning" => Some(project_settings::SettingsTab::Tuning),
                    "settings-audio" => Some(project_settings::SettingsTab::Audio),
                    "settings-midi" => Some(project_settings::SettingsTab::Midi),
                    _ => None,
                };
                if scene == "score" || scene == "midifx" {
                    app.ui.tracks.select_only(0, 0);
                    app.project.selected_track = 0;
                    app.ui.bottom = Bottom::PianoRoll;
                    app.ui.score_tab = true;
                    app.ui.show_midi_fx = scene == "midifx";
                    app.project.tracks[0].midi_fx = vec![
                        midi_fx::FxSlot {
                            fx: midi_fx::MidiFx::Arpeggiator {
                                rate: pattern::StepRate::Eighth,
                                pattern: midi_fx::ArpPattern::UpDown,
                                octaves: 2,
                                gate: 80,
                            },
                            on: true,
                        },
                        midi_fx::FxSlot {
                            fx: midi_fx::MidiFx::Scale {
                                root: 0,
                                minor: true,
                            },
                            on: true,
                        },
                    ];
                }
                if scene == "shelf" {
                    shelf_ui::demo(&mut app.ui.shelf);
                }
                if let Some(kind) = scene.strip_prefix("flex") {
                    shot_flex_scene(&mut app, &cc.egui_ctx, kind);
                }
                if let Some(kind) = scene.strip_prefix("mix") {
                    shot_mixer_scene(&mut app, &cc.egui_ctx, kind);
                }
                if scene == "pattern" || scene == "drummer" {
                    let pr = &mut app.project;
                    if let Some(t) = pr
                        .tracks
                        .iter()
                        .position(|t| t.kind == model::TrackKind::Drummer)
                    {
                        if let Some(ri) = pr.add_generated_region(t, scene == "drummer", 40.0) {
                            pr.selected_track = t;
                            app.ui.tracks.select_only(t, ri);
                            app.ui.bottom = Bottom::PianoRoll;
                        }
                    }
                }
                app.saved = file_commands::content(&app.project);
                app.history.reset(&app.project);
            }
            if !measuring {
                app.ui.recent = recent_files::Recent::load();
                app.ui.ui_scale = ui_scale::load();
                app.ui.toolbar = customize_toolbar::load();
                keys::load_saved();
            }
            // `prowave song.prowave` opens a project; `prowave song.wav drums.aiff` imports each
            // file as an audio track (into the opened project, if any).
            // `--play` starts the transport on launch; `--piano` opens the Piano Roll.
            // A benchmark run takes no other arguments.
            let args: Vec<std::ffi::OsString> = if measuring {
                Vec::new()
            } else {
                std::env::args_os().skip(1).collect()
            };
            let is_project = |a: &std::ffi::OsString| {
                std::path::Path::new(a)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case(prowave_project::EXTENSION))
            };
            if let Some(file) = args.iter().find(|a| is_project(a)) {
                app.open(std::path::Path::new(file), &cc.egui_ctx);
            }
            for arg in args.iter().filter(|a| !is_project(a)) {
                if arg == "--play" {
                    app.project.playing = true;
                } else if arg == "--piano" {
                    app.ui.bottom = Bottom::PianoRoll;
                } else {
                    app.import(std::path::Path::new(arg), &cc.egui_ctx);
                }
            }
            Ok(Box::new(app))
        }),
    );
    // The app (and with it the engine's open media files) is gone by now.
    project_io::remove_session_media();
    // OpenGL can't draw to this window: the app never started, so try the system's own API.
    let step = std::env::var(graphics::STEP_VAR)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    if let Some(how) = result.as_ref().err().and_then(|e| {
        graphics::next_relaunch(
            step,
            started_backends,
            e,
            wayland,
            cfg!(target_os = "linux"),
        )
    }) {
        tracing::warn!("the window could not be drawn; relaunching ({how:?})");
        match graphics::relaunch(&how) {
            Ok(code) => std::process::exit(code),
            Err(e) => tracing::error!("could not relaunch: {e}"),
        }
    }
    if let (Some(out), Err(e)) = (&bench_out, &result) {
        bench::report_without_window(out, &e.to_string());
        return Ok(());
    }
    // A `--screenshot` that failed to save or timed out is an error for the script that ran it.
    let shot_code = shot_exit.load(std::sync::atomic::Ordering::Acquire);
    if shot_code != 0 {
        std::process::exit(shot_code);
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn app_icon_decodes_as_a_square_rgba_image() {
        let icon = eframe::icon_data::from_png_bytes(super::APP_ICON_PNG).unwrap();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    }
}

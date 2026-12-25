//! What the windows of the program keep between frames, without a user interface.
use crate::{
    aria_track, arrangement_track, audio_editor, audio_engine, audio_prefs, audio_rec,
    automation_lanes, capstone_ui, chartroom, chord_track, control_bar, crest, customize_toolbar,
    editor_pane, engine_sync, event_list, file_browser, file_commands, file_menu, flex_edit,
    fx_tap, goto_position, groove, groups, inkwave, inspector, instruments, keys, lantern, library,
    live, logicx, lookout_ui, low_latency, mastering_assistant, midi_file, mixer, mixer_window,
    movie_view, musical_typing, new_track_dialog, piano_roll, project_settings, quick_access,
    recent_files, recorder, recording_delay, region_edit, ripplegrid, score, score_import,
    semaphore, shelf_ui, skimmer_ui, smart_controls, stack_dialog, start_screen, stem_splitter,
    step_editor, step_lanes, tidegauge_ui, track_dialogs, tracks_area, transform_ui, undo,
    view_options, web_remote, window_commands, Bottom,
};

pub struct ViewState {
    /// The Web Remote and its window.
    pub remote: web_remote::Remote,
    /// Listens to the effect whose window shows an analyzer.
    pub fx_tap: fx_tap::Tap,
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
    pub audio_watch: audio_engine::Watch,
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
    /// The interface gives the Piano Roll a window of its own: Window > Piano Roll opens it
    /// instead of docking the editor.
    pub piano_windows: bool,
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
    pub quick_access: quick_access::QuickAccess,
    /// A new output choice from Project Settings > Audio, carried out by the session after the window.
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
    /// The Bounce window left a request this frame; run by the session (which owns the engine).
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
    /// File menu command picked this frame; run by the interface once the panels are drawn.
    pub file_cmd: Option<file_commands::FileCmd>,
    /// A New / Open waiting for the answer to the "save changes?" prompt.
    pub ask_save: Option<file_commands::FileCmd>,
    /// Inkwave: Paint Image to Audio, its dialog and the paintings running.
    pub inkwave: inkwave::InkwaveState,
    /// Lookout: the Spectrogram window.
    pub lookout: lookout_ui::LookoutView,
    /// True while the "revert to the last saved version?" prompt is showing.
    pub ask_revert: bool,
    /// The project picked in File > Open Recent, until it has been opened.
    pub recent_pick: Option<std::path::PathBuf>,
    /// File > Open Recent. In memory only until `main` loads the saved list.
    pub recent: recent_files::Recent,
    /// The windows and renders of the File menu's own modules.
    pub file_menu: file_menu::FileMenu,
    /// DSP load shown by the LCD's CPU meter (1.0 = full budget); peak-held, falls slowly.
    pub cpu_load: f32,
    /// Disk streaming load shown by the LCD's HD meter (1.0 = the thread busy all the time).
    pub hd_load: f32,
    /// Light (white) menu bar and menus: Option-click the Smart Controls button.
    pub light_menus: bool,
    /// What the LCD shows, where the interface has its display modes.
    pub lcd_mode: control_bar::LcdMode,
    /// The Project Chooser, while it covers the window (File > New from Template…).
    pub chooser: Option<start_screen::Chooser>,
    /// The user's interface size (1.0 = 100 %), on top of fitting small windows (`ui_scale`).
    pub ui_scale: f32,
    /// Edit > Undo / Redo picked this frame; run by the session (which keeps the history).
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
    /// The window of Help > Check for Updates… is up (the GPUI interface).
    pub show_update: bool,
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

impl ViewState {
    pub fn new() -> Self {
        Self {
            show_mixer: true,
            show_library: true,
            show_inspector: true,
            show_lists: false,
            lists: event_list::ListView::default(),
            rec: recorder::Recorder::default(),
            audio_rec: audio_rec::AudioRecorder::default(),
            audio_watch: Default::default(),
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
            piano_windows: false,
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
            lcd_mode: Default::default(),
            chooser: None,
            remote: web_remote::Remote::default(),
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
            show_update: false,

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
    pub fn reset_views(&mut self) {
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

impl Default for ViewState {
    fn default() -> Self {
        Self::new()
    }
}

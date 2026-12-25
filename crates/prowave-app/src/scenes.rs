//! The views the screenshot tool can photograph, by name.

mod arrange;
mod bar;
mod browsers;
mod console;
mod controls;
mod editors;
mod fields;
mod gallery;
mod lists;
mod menus;
mod notes;
mod panes;
mod piano;
mod plugins;
mod score;
mod session;
mod tracks;

use gpui::{
    point, px, AnyView, App, AppContext, Context, IntoElement, Modifiers, MouseMoveEvent,
    PlatformInput, Render, Window,
};

use crate::shell::Shell;

pub use piano::{heavy_song, song_of};
pub use score::{long_score, showcase, showcase_session};
pub use session::{plugins, session};

/// The song the Tracks area's pictures and tests use.
pub fn tracks_song() -> prowave_studio::session::Session {
    tracks::session()
}

/// The heavy Tracks song with `points` of automation on every track, shown, and with
/// `globals` the global tracks too.
pub fn automated_song(points: usize, globals: bool) -> prowave_studio::session::Session {
    match globals {
        true => arrange::global_heavy(points),
        false => arrange::automation_heavy(points),
    }
}

/// The demo song with a Channel EQ, a Compressor and ChromaVerb on its first track, and the
/// windows of the first `windows` of them open with Link off; the EQ's analyzer is on.
pub fn plugin_song(windows: usize) -> prowave_studio::session::Session {
    plugins::several(windows)
}

/// Opens the window of slot `slot` of the first track, as [`plugin_song`] counts them.
pub fn open_plugin(session: &mut prowave_studio::session::Session, slot: usize) {
    session.ui.mixer.fx_window = Some((0, slot));
}

/// A face's name and the song that shows it.
pub type FaceSong = (&'static str, fn() -> prowave_studio::session::Session);

/// The demo song with one effect on its first track and that effect's window to open, for each
/// of the faces measured by the `frames` example.
pub fn face_songs() -> [FaceSong; 4] {
    plugins::face_songs()
}

/// The Loop Browser over a made-up folder of `count` loops, measured by the `frames` example.
pub fn loop_song(count: usize) -> prowave_studio::session::Session {
    browsers::loop_browser(count)
}

/// A name and a heavy song for each of the Step Sequencer, audio, tempo and step editors,
/// measured by the `frames` example.
pub fn editor_songs() -> [FaceSong; 7] {
    editors::HEAVY
}

/// A name and a heavy song for each long list, measured by the `frames` example.
pub fn list_songs() -> [FaceSong; 2] {
    lists::HEAVY
}

/// The heavy Tracks song alone.
pub fn heavy_tracks() -> prowave_studio::session::Session {
    tracks::heavy()
}

/// A named view.
pub struct Scene {
    pub name: &'static str,
    pub build: fn(&mut Window, &mut App) -> AnyView,
    /// Where the pointer rests while the picture is taken, in points.
    pub pointer: Option<(f32, f32)>,
}

const fn scene(name: &'static str, build: fn(&mut Window, &mut App) -> AnyView) -> Scene {
    Scene {
        name,
        build,
        pointer: None,
    }
}

pub const SCENES: &[Scene] = &[
    scene("shell-mixer", |_, cx| {
        cx.new(|cx| Shell::new(session(), cx)).into()
    }),
    scene("shell-console", console::mixer),
    scene("shell-console-64", console::heavy),
    scene("plugin-channel-eq", plugins::channel_eq),
    scene("plugin-compressor", plugins::compressor),
    scene("plugin-amp", plugins::amp),
    scene("plugin-grouped", plugins::grouped),
    scene("plugin-rack", plugins::rack),
    scene("plugin-controls", plugins::controls),
    scene("plugin-two", plugins::two),
    scene("plugin-delay-designer", plugins::delay_designer),
    scene("plugin-pedalboard", plugins::pedalboard),
    scene("plugin-match-eq", plugins::match_eq),
    scene("plugin-space-designer", plugins::space_designer),
    scene("plugin-space-filter", plugins::space_designer_filter),
    scene("plugin-tape-delay", plugins::tape_delay),
    scene("plugin-chorus", plugins::chorus),
    scene("plugin-hornet", plugins::hornet),
    scene("plugin-vortex", plugins::vortex),
    scene("plugin-plumbline", plugins::plumbline),
    scene("mixer-window", console::floating),
    scene("shell-smart", console::smart),
    scene("atmos-windows", console::atmos),
    scene("groups-window", console::groups),
    scene("shell-editor", |_, cx| {
        cx.new(|cx| Shell::new(session::editor(), cx)).into()
    }),
    scene("piano-roll", piano::docked),
    scene("piano-controllers", piano::controllers),
    scene("piano-heavy", piano::heavy),
    scene("piano-window", piano::floating),
    scene("step-input", piano::step_input),
    scene("score", score::docked),
    scene("score-pages", score::pages),
    scene("score-pane", score::pane),
    scene("score-window", score::floating),
    scene("score-heavy", score::heavy),
    scene("print", score::print),
    scene("page-setup", score::page_setup),
    scene("step-sequencer", editors::step_sequencer),
    scene("step-sequencer-heavy", editors::step_sequencer_heavy),
    scene("step-sequencer-window", editors::step_window),
    scene("drummer-editor", editors::drummer_editor),
    scene("audio-editor", editors::audio_track),
    scene("flex-time", editors::flex_time),
    scene("flex-pitch", editors::flex_pitch),
    scene("flex-editor", editors::flex_window),
    scene("smart-tempo", editors::smart_tempo),
    scene("step-editor", editors::step_editor),
    scene("shell-tracks", tracks::build),
    scene("shell-tracks-heavy", tracks::build_heavy),
    scene("tracks-global", arrange::build_global),
    scene("chord-editor", arrange::build_chord),
    scene("signature-editor", arrange::build_signature),
    scene("tracks-automation", arrange::build_automation),
    scene("tracks-automation-heavy", arrange::build_automation_heavy),
    scene("automation-editor", arrange::build_editor),
    scene("gallery", |_, cx| cx.new(|_| gallery::Gallery).into()),
    scene("controls", |_, cx| cx.new(|_| controls::Controls).into()),
    scene("notes-10k", |_, cx| cx.new(|_| notes::Notes).into()),
    scene("menus", |window, cx| {
        cx.new(|cx| menus::Menus::new(window, cx)).into()
    }),
    scene("menu-bar-file", menus::file),
    scene("menu-bar-view", menus::view),
    scene("menu-plugins", menus::plugins),
    scene("menu-effect-slot", menus::effect_slot),
    scene("menu-send", menus::send),
    scene("menu-snap", menus::snap),
    scene("fields", |window, cx| {
        cx.new(|cx| fields::Fields::new(window, cx)).into()
    }),
    scene("shell-lists", panes::lists),
    scene("shell-editor-split", panes::editor),
    scene("plugin-manager", panes::plugin_manager),
    scene("event-list", lists::event_list),
    scene("event-list-heavy", lists::event_list_heavy),
    scene("marker-list", lists::marker_list),
    scene("tempo-list", lists::tempo_list),
    scene("signature-list", lists::signature_list),
    scene("midi-transform", lists::transform),
    scene("midi-fx", lists::midi_fx),
    scene("sysex", lists::sysex),
    scene("performers", lists::performers),
    scene("shell-library", browsers::library_view),
    scene("shell-loops", browsers::loops_view),
    scene("shell-files", browsers::files_view),
    scene("project-audio", browsers::project_audio),
    scene("chartroom", browsers::chartroom),
    scene("project-chooser", browsers::chooser),
    scene("drum-vault", browsers::drum_vault),
    scene("skimmer", browsers::skimmer),
    scene("sound-library", browsers::sound_library),
    scene("control-bar-lit", bar::lit),
    scene("control-bar-beats", bar::beats),
    scene("goto-position", bar::goto),
    scene("customize-toolbar", bar::customize),
    Scene {
        name: "tooltip",
        build: |_, cx| cx.new(|cx| Shell::new(session(), cx)).into(),
        // On the Library button, at the left of the control bar.
        pointer: Some((27.0, 54.0)),
    },
];

impl Scene {
    /// What the window receives before the picture, at interface scale `scale`.
    pub fn input(&self, scale: f32) -> Vec<PlatformInput> {
        let moved = |(x, y): (f32, f32)| {
            PlatformInput::MouseMove(MouseMoveEvent {
                position: point(px(x * scale), px(y * scale)),
                modifiers: Modifiers::none(),
                pressed_button: None,
            })
        };
        self.pointer.into_iter().map(moved).collect()
    }
}

/// The scene called `name`.
pub fn find(name: &str) -> Option<&'static Scene> {
    SCENES.iter().find(|s| s.name == name)
}

/// A window root around any scene's view.
pub struct Root(pub AnyView);

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}

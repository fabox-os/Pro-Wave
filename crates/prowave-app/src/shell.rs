//! The main window as Logic lays it out: control bar across the top, inspector on the left, the
//! Tracks area, and under it the Mixer or an editor. It owns the application's [`Session`]:
//! every control reads the project from it and writes back to it.

mod atmos;
mod audio;
mod automation_editor;
mod browse;
mod canvas;
mod chartroom;
mod choices;
mod chooser;
mod chord_editor;
mod commands;
mod control_bar;
mod controls;
mod dialogs;
mod drive;
mod editors;
mod file_menu;
mod files;
mod fit;
mod follow;
mod groups;
mod inspector;
mod instruments;
mod keys;
mod layout;
mod lists;
mod live;
mod media;
mod menubar;
mod meters;
mod midi_fx;
mod mixer;
mod movie;
mod naming;
mod open;
mod panel_kind;
mod panel_view;
mod panes;
mod parts;
mod performers;
mod piano;
mod plugin_manager;
mod plugins;
mod print;
mod prompts;
mod rename;
mod render;
mod score;
mod smart;
mod special;
mod step_lanes;
mod steps;
mod strip;
mod strip_menus;
mod sysex;
mod system_bar;
mod tempo;
mod texts;
mod tool_windows;
mod toolbar_row;
mod toolbars;
mod tracks;
mod transform;

use std::rc::Rc;

use gpui::{
    AnyWindowHandle, App, AppContext, Context, Entity, FocusHandle, ScrollHandle, Subscription,
    UniformListScrollHandle, Window,
};
use prowave_document::hosted_plugins;
use prowave_studio::launch::Launch;
use prowave_studio::plugin_list;
use prowave_studio::session::Session;
use prowave_studio::Bottom;
use prowave_ui_kit::{MenuBar, MenuBarEvent, MenuHost, PanelEvent, PanelMode, Panels, Target};

pub use browse::Keywords;
pub use choices::Choice;
pub use controls::Param;
pub use dialogs::DialogKind;
pub use editors::{EditorCanvas, Part as EditorPart, Surface as EditorSurface};
pub use file_menu::FileWindow;
pub use files::PickFile;
pub use instruments::Window as InstrumentWindow;
pub use layout::Layout;
pub use menubar::QUIT as QUIT_ENTRY;
pub use mixer::mixer_pane_height;
pub use panel_view::{PanelKind, ShellPanel};
pub use piano::{PianoLayout, Surface as PianoSurface};
pub use plugin_manager::{PluginManager, PluginSource};
pub use plugins::Act as PluginAct;
pub use prowave_studio::mixer::{StripKey, MASTER_STRIP};
use render::Look;
pub use score::ScoreLayout;
pub use special::Tool;
pub use strip_menus::SlotKind;
pub use toolbars::Toolbar;

/// What the bottom pane shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Mixer,
    Editor,
    SmartControls,
    Score,
    Steps,
    Session,
    Performers,
    SmartTempo,
    AudioEditor,
    Movie,
}

/// The main window's view.
pub struct Shell {
    session: Session,
    focus: FocusHandle,
    driver: drive::Driver,
    meters: meters::Meters,
    /// The menu bar drawn in the window, where the system has none.
    bar: Option<Entity<MenuBar>>,
    /// The menus last given to the system menu bar, and the language they were in.
    system_menus: Option<Vec<menubar::Menu>>,
    /// The open pop-up or context menu.
    host: Entity<MenuHost>,
    /// Where the pop-up and toolbar menu buttons are.
    choice_targets: [Target; Choice::ALL.len()],
    toolbar_targets: [Target; Toolbar::ALL.len()],
    scrolls: Scrolls,
    tracks: tracks::State,
    piano: piano::State,
    score: score::State,
    /// The Step Sequencer, Audio Track Editor, Smart Tempo and Step Editor.
    editors: editors::State,
    /// The pictures of the movie's window and pane on the graphics card.
    movie_images: Vec<std::sync::Arc<gpui::RenderImage>>,
    /// The field of the window that asks for a name or a number.
    naming: Option<naming::Field>,
    /// The field over a figure of Project Settings or New Tracks that is being typed.
    typing_figure: Option<dialogs::Typing>,
    /// The fields and the updater of the File and Help menus' sheets and windows.
    file: file_menu::State,
    browse: browse::State,
    media: media::State,
    /// The pictures of the special tool windows.
    tools: special::State,
    chartroom: chartroom::State,
    chooser_scroll: UniformListScrollHandle,
    editor: automation_editor::State,
    /// The height the editor pane was dragged to.
    editor_h: Option<f32>,
    /// The interface size last given to the window.
    scale: f32,
    /// Set where the interface shrinks to fit a narrow window.
    fit: Option<fit::Fit>,
    /// The menus are the light ones now.
    light_menus: bool,
    panels: Entity<Panels>,
    /// What the plug-in windows need that is no view state.
    plugins: plugins::State,
    /// What the instrument windows draw that is no view state.
    instruments: instruments::State,
    /// The view of the Plugin Manager panel, while it has been open.
    plugin_manager: Option<Entity<PluginManager>>,
    plugin_source: PluginSource,
    /// A plug-in scan was running at the last tick.
    scanning: bool,
    notes: Option<panes::Notes>,
    lists: Option<lists::Lists>,
    rename: Option<rename::Rename>,
    /// Puts up the file dialogs.
    pick_file: PickFile,
    /// A file dialog is up: nothing else is done until it answers.
    asking: bool,
    prompt_focus: FocusHandle,
    /// The window the shell is drawn in.
    window: Option<AnyWindowHandle>,
    /// The floating windows that are windows of the desktop.
    panel_windows: Vec<PanelWindow>,
    /// The views of the floating windows, while they have been open.
    panel_views: Vec<(PanelKind, Entity<ShellPanel>)>,
    /// The name field of the Smart Controls mapping view.
    mapping_name: Option<smart::MappingName>,
    /// The view of the room being dragged in.
    pad: Option<&'static str>,
    /// The track the 3D Object Panner's window was opened for.
    panner_shown: Option<usize>,
    _events: Vec<Subscription>,
}

/// Another window of the desktop that shows part of the shell: its menus open there and its
/// keys are the shell's.
struct PanelWindow {
    window: AnyWindowHandle,
    host: Entity<MenuHost>,
    focus: FocusHandle,
}

/// The scroll positions of the areas. The Tracks area keeps its own in the view state.
#[derive(Default)]
struct Scrolls {
    /// The Mixer's strips, sideways.
    mixer: ScrollHandle,
    inspector: ScrollHandle,
    /// The Smart Controls mappings, or the list of a floating window.
    mappings: ScrollHandle,
    /// The Toolbar under the control bar, sideways.
    toolbar: ScrollHandle,
}

/// Puts the menus in the macOS menu bar, before the first window. The shell keeps them up to
/// date; choosing an entry there dispatches [`prowave_ui_kit::MenuCommand`].
pub fn install_system_menus(session: &Session, cx: &mut App) {
    system_bar::set(&menubar::system_tree(session), cx);
}

impl Shell {
    /// The shell on `session`, with a menu bar of its own unless the system has one.
    pub fn new(session: Session, cx: &mut Context<Self>) -> Self {
        Self::with_menu_bar(session, !cfg!(target_os = "macos"), cx)
    }

    /// The shell with or without the menu bar drawn in the window.
    pub fn with_menu_bar(mut session: Session, drawn: bool, cx: &mut Context<Self>) -> Self {
        prowave_ui_kit::set_translator(choices::say);
        // The Piano Roll can also be opened in a window of its own.
        session.ui.piano_windows = true;
        let panels = cx.new(|cx| Panels::new(PanelMode::Overlay, cx));
        let events = vec![cx.subscribe(&panels, Self::panel_event)];
        let mut shell = Self {
            session,
            focus: cx.focus_handle(),
            driver: drive::Driver::new(cx),
            meters: Default::default(),
            bar: None,
            system_menus: None,
            host: cx.new(|_| MenuHost::default()),
            choice_targets: Default::default(),
            toolbar_targets: Default::default(),
            scrolls: Scrolls::default(),
            tracks: tracks::State::default(),
            piano: piano::State::default(),
            score: score::State::default(),
            editors: Default::default(),
            movie_images: Vec::new(),
            naming: None,
            typing_figure: None,
            file: file_menu::State::default(),
            browse: browse::State::default(),
            media: media::State::default(),
            tools: Default::default(),
            chartroom: chartroom::State::default(),
            chooser_scroll: UniformListScrollHandle::new(),
            editor: automation_editor::State::default(),
            editor_h: None,
            scale: 1.0,
            fit: None,
            light_menus: false,
            panels,
            plugins: Default::default(),
            instruments: Default::default(),
            plugin_manager: None,
            plugin_source: Rc::new(plugin_list::installed),
            scanning: false,
            notes: None,
            lists: None,
            rename: None,
            pick_file: Rc::new(files::system_dialog),
            asking: false,
            prompt_focus: cx.focus_handle(),
            window: None,
            panel_windows: Vec::new(),
            panel_views: Vec::new(),
            mapping_name: None,
            pad: None,
            panner_shown: None,
            _events: events,
        };
        if drawn {
            shell.make_menu_bar(cx);
        }
        shell
    }

    /// The menu bar, with the titles of the language in use.
    fn make_menu_bar(&mut self, cx: &mut Context<Self>) {
        let titles = menubar::titles();
        let shell = cx.weak_entity();
        let bar = cx.new(|_| {
            MenuBar::new("Pro Wave", titles, move |index, cx| {
                shell
                    .upgrade()
                    .map(|shell| menubar::entries(&shell.read(cx).session, index))
                    .unwrap_or_default()
            })
        });
        let picks = cx.subscribe(&bar, |shell, _, event: &MenuBarEvent, cx| {
            let MenuBarEvent::Picked(id) = event;
            shell.later(id.clone(), cx);
        });
        self._events.push(picks);
        self.bar = Some(bar);
    }

    /// Opens panels as native windows, as the program does; without this they are boxes in
    /// the window, for tests and screenshots.
    pub fn native_panels(mut self, cx: &mut Context<Self>) -> Self {
        self.panels = cx.new(|cx| Panels::new(PanelMode::Windows, cx));
        let events = cx.subscribe(&self.panels, Self::panel_event);
        self._events.push(events);
        self
    }

    fn panel_event(&mut self, _: Entity<Panels>, event: &PanelEvent, cx: &mut Context<Self>) {
        let PanelEvent::Closed(id) = event;
        if id.as_ref() == plugin_manager::ID {
            self.session.ui.show_plugin_manager = false;
            cx.notify();
        }
        if let Some(key) = plugins::key_of(id) {
            self.plugin_closed(key);
            cx.notify();
        }
        if let Some(window) = instruments::Window::of(id) {
            self.instrument_closed(window, cx);
        }
        for kind in PanelKind::every() {
            if *id == kind.id() {
                kind.closed(&mut self.session.ui);
                cx.notify();
            }
        }
    }

    /// Uses `pick` for the file dialogs, in tests.
    pub fn set_file_dialogs(&mut self, pick: PickFile) {
        self.pick_file = pick;
    }

    /// Lists these plug-ins in the Plugin Manager, for scenes and tests.
    pub fn set_plugin_source(&mut self, source: PluginSource) {
        self.plugin_source = source;
    }

    /// The application the shell shows.
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Changes the application from outside the shell's controls, as one undo step.
    pub fn change(
        &mut self,
        change: impl FnOnce(&mut Session),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        change(&mut self.session);
        self.acted(window, cx);
    }

    /// What the bottom pane shows.
    pub fn pane(&self) -> Pane {
        match self.session.ui.bottom {
            Bottom::PianoRoll => Pane::Editor,
            Bottom::Pane(prowave_studio::editor_pane::Pane::SmartControls) => Pane::SmartControls,
            Bottom::Pane(prowave_studio::editor_pane::Pane::Score) => Pane::Score,
            Bottom::Pane(prowave_studio::editor_pane::Pane::Steps) => Pane::Steps,
            Bottom::Pane(prowave_studio::editor_pane::Pane::Session) => Pane::Session,
            Bottom::Pane(prowave_studio::editor_pane::Pane::Performers) => Pane::Performers,
            Bottom::Pane(prowave_studio::editor_pane::Pane::SmartTempo) => Pane::SmartTempo,
            Bottom::Pane(prowave_studio::editor_pane::Pane::AudioEditor) => Pane::AudioEditor,
            Bottom::Pane(prowave_studio::editor_pane::Pane::Movie) => Pane::Movie,
            _ => Pane::Mixer,
        }
    }

    pub fn panels(&self) -> &Entity<Panels> {
        &self.panels
    }

    /// The Plugin Manager's view, once opened.
    pub fn plugin_manager(&self) -> Option<&Entity<PluginManager>> {
        self.plugin_manager.as_ref()
    }

    /// The height the editor pane was dragged to.
    pub fn editor_height(&self) -> Option<f32> {
        self.editor_h
    }

    /// Sets the height of the editor pane, as dragging its divider does.
    pub fn set_editor_height(&mut self, points: f32, cx: &mut Context<Self>) {
        self.editor_h = Some(points);
        cx.notify();
    }

    /// Scrolls the tracks down, the song along and the strips across, in points from the
    /// start, as far as each goes.
    pub fn scroll_to(&mut self, down: f32, along: f32, across: f32, window: &Window) {
        let point = f32::from(window.rem_size()) / 16.0;
        let at = |x: f32, y: f32| gpui::point(gpui::px(-x * point), gpui::px(-y * point));
        let v = &mut self.session.ui.tracks;
        (v.scroll_y, v.scroll_x) = (down.max(0.0), along.max(0.0));
        self.scrolls.mixer.set_offset(at(across, 0.0));
    }

    pub fn menu_bar(&self) -> Option<&Entity<MenuBar>> {
        self.bar.as_ref()
    }

    pub fn menu_host(&self) -> &Entity<MenuHost> {
        &self.host
    }

    /// The view of a floating window, once opened.
    pub fn panel_view(&self, kind: PanelKind) -> Option<&Entity<ShellPanel>> {
        let found = self.panel_views.iter().find(|(k, _)| *k == kind);
        found.map(|(_, view)| view)
    }

    /// Takes note of a floating window. Returns whether it is a window of its own, not a box
    /// over this one.
    fn set_panel(&mut self, panel: PanelWindow) -> bool {
        if self.window == Some(panel.window) {
            return false;
        }
        self.panel_windows.retain(|p| p.window != panel.window);
        self.panel_windows.push(panel);
        true
    }

    /// The size of the box a floating window has where it is drawn over the main window.
    fn panel_box(&self, kind: PanelKind, cx: &App) -> gpui::Size<gpui::Pixels> {
        let fallback = kind.size(560.0).0;
        let size = self.panels.read(cx).box_size(&kind.id());
        let (w, h) = size.unwrap_or(fallback);
        gpui::size(gpui::px(w), gpui::px(h))
    }

    /// The floating window `window` is, if it is one.
    fn panel_of(&self, window: &Window) -> Option<&PanelWindow> {
        let handle = window.window_handle();
        self.panel_windows.iter().find(|p| p.window == handle)
    }

    /// Where the menus of `window` open.
    fn host_of(&self, window: &Window) -> Entity<MenuHost> {
        match self.panel_of(window) {
            Some(panel) => panel.host.clone(),
            None => self.host.clone(),
        }
    }

    /// The whole menu tree as it would open now, each menu with its title.
    pub fn menu_tree(&self) -> Vec<menubar::Menu> {
        menubar::tree(&self.session)
    }

    /// The shell in a window of the desktop, with the keyboard focus.
    pub fn open(session: Session, window: &mut Window, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let shell = Self::new(session, cx)
                .native_panels(cx)
                .fit_narrow_windows();
            shell.focus(window, cx);
            shell
        })
    }

    /// What the program does once its window is there: listens to the inputs, offers what an
    /// earlier run left, looks for plug-ins and opens what the command line names.
    pub fn start(&mut self, launch: &Launch, window: &mut Window, cx: &mut Context<Self>) {
        let waker = self.waker();
        self.session.start_inputs(waker.clone());
        hosted_plugins::set_waker(waker.clone());
        hosted_plugins::scan(false);
        self.session.launch(launch, &waker);
        self.acted(window, cx);
    }

    /// Gives the shell the keyboard focus, so that the key commands work and Tab goes through
    /// its controls.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }
}

//! The shell's floating windows (the Mixer, the 3D Object Panner, Dolby Atmos, Edit Groups, the
//! editors, MIDI Transform, MIDI FX and the small windows):
//! one view that draws its part of the shell's session, with its own menus and keyboard.

use gpui::{
    div, AppContext, Context, Entity, ExternalPaths, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Styled, Subscription, UniformListScrollHandle, Window,
};
use prowave_ui_kit::{dp, panel_inset, MenuHost, Metrics, Target, TextField, Theme, FONT_FAMILY};

use super::choices::Choice;
use super::layout::Layout;
pub use super::panel_kind::PanelKind;
use super::toolbars::Toolbar;
use super::{
    atmos, audio, automation_editor, chord_editor, dialogs, editors, file_menu, groups,
    instruments, media, midi_fx, mixer, piano, plugins, score, special, step_lanes, steps, sysex,
    tempo, tool_windows, transform, Look, PanelWindow, Scrolls, Shell,
};

/// The content of one of the floating windows.
pub struct ShellPanel {
    shell: Entity<Shell>,
    kind: PanelKind,
    focus: FocusHandle,
    host: Entity<MenuHost>,
    pub(super) scrolls: Scrolls,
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
    /// The window's activation is watched.
    watching: bool,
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
            watching: false,
        }
    }

    pub(super) fn shell(&self) -> &Entity<Shell> {
        &self.shell
    }

    /// Lets Musical Typing's keys go when this window of the desktop loses the keyboard.
    fn watch_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.watching {
            return;
        }
        self.watching = true;
        cx.observe_window_activation(window, |panel, window, cx| {
            if !window.is_window_active() {
                let shell = panel.shell.clone();
                shell.update(cx, |shell, cx| shell.typing_lost(window, cx));
            }
        })
        .detach();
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
            true => {
                // Less the title bar the window draws where the desktop gives none.
                let whole = window.viewport_size();
                gpui::size(whole.width, whole.height - panel_inset(window, cx))
            }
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
            PanelKind::Instrument(shown) => self.follow_instrument_fields(shown, window, cx),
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
            PanelKind::Instrument(shown) => {
                let state = &shell.instruments;
                instruments::content(&look, shown, state, self, (width, height), cx)
            }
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
            PanelKind::File(which) => file_menu::content(&look, which, &shell.file, height),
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
        self.watch_activation(window, cx);
        let (down, up) = (self.shell.clone(), self.shell.clone());
        let (released, dropped) = (self.shell.clone(), self.shell.clone());
        root.track_focus(&self.focus)
            .capture_key_down(move |event, window, cx| {
                down.update(cx, |shell, cx| shell.key_going_down(event, window, cx));
            })
            .on_key_down(move |event, window, cx| {
                up.update(cx, |shell, cx| shell.key_coming_up(event, window, cx));
            })
            .capture_key_up(move |event, window, cx| {
                released.update(cx, |shell, cx| shell.typing_up(event, window, cx));
            })
            .on_drop(move |paths: &ExternalPaths, window, cx| {
                dropped.update(cx, |shell, cx| shell.files_dropped(paths, window, cx));
            })
            .child(self.host.clone())
    }
}

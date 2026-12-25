//! What is kept in step with the session after each tick: what was asked for, the windows
//! that follow the view state, the menus and the status line.

use std::time::Duration;

use gpui::{
    div, AppContext, Context, InteractiveElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window,
};
use prowave_document::model::{HeaderPart, Project};
use prowave_studio::editor_pane::Pane;
use prowave_studio::piano_roll::PianoView;
use prowave_studio::plugin_list;
use prowave_studio::track_dialogs::TrackDialog;
use prowave_ui_kit::{dp, set_ui_scale, tooltip, Metrics, PanelSpec, Theme};

use super::plugin_manager::{ChoseUi, Dismissed};
use super::{
    menubar, mixer, plugin_manager, system_bar, PanelKind, PluginManager, Shell, ShellPanel,
    StripKey, Tool,
};
use prowave_document::i18n::{tr, trf};

/// How often the Plugin Manager looks at a running scan.
const SCAN_LOOK: Duration = Duration::from_millis(200);

impl Shell {
    /// Brings the window up to what the session says after a tick: what was asked for, the
    /// windows that follow the view state, the menus and the status line.
    pub(super) fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Rename Track is typed in the track's header; a header without names leaves it to
        // the Rename Track window.
        let hidden = &self.session.project.header_hidden;
        let in_header = !hidden.contains(&HeaderPart::Name);
        match self.session.ui.track_dialog.take() {
            Some(TrackDialog::Rename { track, .. }) if in_header => {
                self.begin_rename("header", StripKey::Track(track), window, cx);
            }
            other => self.session.ui.track_dialog = other,
        }
        self.follow_dialogs();
        self.follow_region_name(window, cx);
        self.window_command(window);
        self.follow_plugin_manager(window, cx);
        self.follow_automation_editor(window, cx);
        self.follow_tools(window, cx);
        self.follow_file_menu(window, cx);
        self.follow_panels(window, cx);
        self.follow_plugins(window, cx);
        self.follow_instruments(window, cx);
        self.follow_mapping_name(window, cx);
        self.follow_piano(cx);
        self.follow_score(window, cx);
        self.follow_editors(window, cx);
        self.follow_naming(window, cx);
        self.follow_print();
        if std::mem::take(&mut self.session.ui.movie.pick) {
            let ask = prowave_studio::file_dialog::FileAsk::OpenMovie;
            self.ask(ask, None, window, cx);
        }
        // Smart Controls' Learn takes the first control moved.
        prowave_studio::smart_mapping::poll(&mut self.session.project, &mut self.session.ui);
        self.follow_lists(cx);
        self.follow_notes(cx);
        self.follow_browsers(window, cx);
        self.follow_media(window, cx);
        self.follow_chartroom(window, cx);
        self.follow_menus(cx);
        self.follow_scale(window);
        self.follow_menu_look(cx);
        self.follow_tracks(window, cx);
        self.follow_global(window, cx);
        self.follow_live();
        self.follow_movie(window, cx);
    }

    fn follow_plugin_manager(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.panels.read(cx).is_open(plugin_manager::ID);
        match (self.session.ui.show_plugin_manager, open) {
            (true, false) => self.open_plugin_manager(window, cx),
            (false, true) => {
                let panels = self.panels.clone();
                panels.update(cx, |panels, cx| {
                    panels.close(plugin_manager::ID, window, cx);
                });
            }
            _ => {}
        }
        let Some(view) = self
            .plugin_manager
            .clone()
            .filter(|_| self.session.ui.show_plugin_manager)
        else {
            return;
        };
        // The table is read again while a scan finds more, and once when it has ended.
        let scanning = plugin_list::scanning();
        let refresh = scanning || self.scanning;
        self.scanning = scanning;
        let missing = plugin_list::not_found(&self.session.project);
        let mode = self.session.ui.mixer.preferred_plugin_ui;
        view.update(cx, |view, cx| {
            view.set_missing(missing, cx);
            view.set_mode(mode, cx);
            if refresh {
                view.refresh(cx);
            }
        });
        if scanning {
            self.schedule(SCAN_LOOK, window, cx);
        }
    }

    /// Opens and closes the floating windows as the view state asks.
    fn follow_panels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for kind in PanelKind::every() {
            let wanted = kind.wanted(&self.session.project, &self.session.ui);
            let panels = self.panels.clone();
            let open = panels.read(cx).is_open(&kind.id());
            // The panner of another track has another title.
            let stale = kind == PanelKind::Panner
                && self.panner_shown != self.session.ui.file_menu.atmos.panner;
            if open && (wanted.is_none() || stale) {
                panels.update(cx, |panels, cx| panels.close(&kind.id(), window, cx));
            }
            // The MIDI FX window follows the selected track, and the Spectrogram the region
            // asked about: their titles with them.
            let titled = matches!(kind, PanelKind::MidiFx | PanelKind::Tool(Tool::Spectrogram));
            if let (true, Some(title), true) = (titled, &wanted, open) {
                let size = kind.size(0.0).0;
                panels.update(cx, |panels, cx| {
                    panels.update(&kind.id(), title.clone(), size, window, cx);
                });
            }
            if let Some(title) = wanted.filter(|_| !open || stale) {
                if kind == PanelKind::PianoRoll {
                    // Its view starts from the docked one's.
                    let ui = &mut self.session.ui;
                    ui.editors.piano_view = PianoView::for_window(&ui.piano);
                }
                self.open_panel(kind, title, window, cx);
            }
        }
        self.panner_shown = self.session.ui.file_menu.atmos.panner;
        // Window > Score Editor (and the other editors) again brings its window to the front.
        let front = match self.session.ui.editors.raise.take() {
            Some(Pane::Score) => Some(PanelKind::Score),
            Some(Pane::Steps) => Some(PanelKind::StepSequencer),
            Some(Pane::AudioEditor) => Some(PanelKind::AudioEditor),
            _ => None,
        };
        if let Some(kind) = front {
            let id = kind.id();
            self.panels
                .update(cx, |panels, cx| panels.front_of(&id, window, cx));
        }
    }

    fn open_panel(
        &mut self,
        kind: PanelKind,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let m = *cx.global::<Metrics>();
        let (size, least) = kind.size(mixer::needed_height(&self.session, &m));
        self.open_sized(kind, title, (size, least), window, cx);
    }

    /// Opens the panel of `kind` with this content size, and this least.
    pub(super) fn open_sized(
        &mut self,
        kind: PanelKind,
        title: String,
        (size, least): ((f32, f32), (f32, f32)),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let spec = PanelSpec::new(kind.id(), title, size).min_size(least.0, least.1);
        let shell = cx.weak_entity();
        self.panels.update(cx, |host, cx| {
            host.open(
                spec,
                move |_, cx| {
                    let owner = shell.upgrade();
                    let view = owner.map(|owner| cx.new(|cx| ShellPanel::new(kind, owner, cx)));
                    let _ = shell.update(cx, |shell, _| {
                        shell.panel_views.retain(|(k, _)| *k != kind);
                        shell
                            .panel_views
                            .extend(view.clone().map(|view| (kind, view)));
                    });
                    // The shell may be gone by then.
                    view.map_or_else(|| cx.new(|_| gpui::Empty).into(), Into::into)
                },
                window,
                cx,
            );
        });
    }

    fn open_plugin_manager(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shell = cx.weak_entity();
        let panels = self.panels.downgrade();
        let source = self.plugin_source.clone();
        let spec = PanelSpec::new(plugin_manager::ID, tr("Plugin Manager"), (680.0, 440.0))
            .min_size(520.0, 260.0);
        self.panels.update(cx, |host, cx| {
            host.open(
                spec,
                move |window, cx| {
                    let view = cx.new(|cx| PluginManager::new(source.clone(), panels, window, cx));
                    // The shell may be gone by then.
                    let _ = shell.update(cx, |shell, cx| {
                        let done = cx.subscribe(&view, |shell, _, _: &Dismissed, cx| {
                            shell.session.ui.show_plugin_manager = false;
                            cx.notify();
                        });
                        shell._events.push(done);
                        let chose = cx.subscribe(&view, |shell, _, chosen: &ChoseUi, cx| {
                            let mixer = &mut shell.session.ui.mixer;
                            mixer.preferred_plugin_ui = chosen.0;
                            mixer.plugin_view_override = None;
                            cx.notify();
                        });
                        shell._events.push(chose);
                        shell.plugin_manager = Some(view.clone());
                    });
                    view.into()
                },
                window,
                cx,
            );
        });
    }

    /// The status line, and the menus where they are the system's.
    fn follow_menus(&mut self, cx: &mut Context<Self>) {
        let status = self.session.ui.status.clone();
        if let Some(bar) = &self.bar {
            let titles = menubar::titles();
            if bar.read(cx).titles() != titles.as_slice() {
                // Another language: the bar is made again.
                self.make_menu_bar(cx);
            }
        }
        let silent = silent_tracks(&self.session.project);
        if let Some(bar) = &self.bar {
            bar.update(cx, |bar, cx| {
                bar.set_status(status.map(Into::into), cx);
                bar.set_notice(silent, cx);
            });
        }
        if cfg!(target_os = "macos") {
            let menus = menubar::system_tree(&self.session);
            if self.system_menus.as_ref() != Some(&menus) {
                system_bar::set(&menus, cx);
                self.system_menus = Some(menus);
            }
        }
    }

    /// View > Bigger and Smaller Interface Size. Only a change is applied: the window may have
    /// been given a scale of its own.
    fn follow_scale(&mut self, window: &mut Window) {
        let scale = self.session.ui.ui_scale;
        if scale != self.scale {
            self.scale = scale;
            set_ui_scale(window, scale);
        }
    }

    /// Where the menus are the system's, the status line lies over the foot of the window.
    pub(super) fn status_overlay(&self, theme: &Theme) -> Option<gpui::Stateful<gpui::Div>> {
        if self.bar.is_some() {
            return None;
        }
        let status = self.session.ui.status.clone();
        let silent = silent_tracks(&self.session.project);
        if status.is_none() && silent.is_none() {
            return None;
        }
        let silent = silent.map(|(text, hover)| {
            div()
                .id("status-notice")
                .debug_selector(|| "status-notice".to_string())
                .child(text)
                .tooltip(tooltip(hover))
        });
        Some(
            div()
                .id("status")
                .debug_selector(|| "status".to_string())
                .absolute()
                .left(dp(8.0))
                .bottom(dp(8.0))
                .px(dp(8.0))
                .py(dp(3.0))
                .rounded(dp(4.0))
                .bg(theme.tooltip)
                .text_color(theme.status)
                .children(status)
                .children(silent),
        )
    }
}

/// The warning, and its hover text, while the project has more tracks than the engine plays:
/// the others are silent, which would otherwise show nowhere.
fn silent_tracks(p: &Project) -> Option<(SharedString, SharedString)> {
    let most = prowave_engine::MAX_TRACKS;
    (p.tracks.len() > most).then(|| {
        let text = trf(
            "Tracks {}–{} are silent (limit {})",
            &[&(most + 1), &p.tracks.len(), &most],
        );
        let hover = tr(
            "The audio engine plays up to 1024 tracks. Tracks after that are kept in the project but not played.",
        );
        (text.into(), hover.to_string().into())
    })
}

//! The window: what every part of it draws with, how they are laid out, and what is kept in
//! step with the session after each tick.

use std::time::Duration;

use gpui::{
    div, AnyWindowHandle, App, AppContext, Context, Entity, ExternalPaths, InteractiveElement,
    IntoElement, ParentElement, Render, Styled, Window,
};
use prowave_document::model::Project;
use prowave_studio::editor_pane::Pane as EditorPane;
use prowave_studio::piano_roll::PianoView;
use prowave_studio::plugin_list;
use prowave_studio::session::Session;
use prowave_studio::track_dialogs::TrackDialog;
use prowave_studio::{Bottom, ViewState};
use prowave_ui_kit::{
    dp, set_ui_scale, system_menus, Button, Edit, Grow, MenuButton, MenuCommand, Metrics,
    PanelSpec, SlotEvent, Splitter, Target, Theme, FONT_FAMILY,
};

use super::choices::{self, Choice};
use super::controls::Param;
use super::layout::Layout;
use super::meters::Meters;
use super::plugin_manager::Dismissed;
use super::toolbars::Toolbar;
use super::{
    control_bar, inspector, lists, menubar, mixer, panes, piano, plugin_manager, plugins, prompts,
    rename, smart, toolbar_row, tracks, unported, Pane, PanelKind, PluginManager, Scrolls, Shell,
    ShellPanel, SlotKind, StripKey,
};

/// How often the Plugin Manager looks at a running scan.
const SCAN_LOOK: Duration = Duration::from_millis(200);

/// What every part of the shell draws with: the look, the session and the way back to the shell.
pub(super) struct Look<'a> {
    pub theme: Theme,
    pub m: Metrics,
    pub layout: Layout,
    pub session: &'a Session,
    pub meters: &'a Meters,
    pub shell: Entity<Shell>,
    /// The window drawn.
    pub window: AnyWindowHandle,
    /// Pixels in a point.
    pub point: f32,
    pub scrolls: &'a Scrolls,
    pub tracks: &'a tracks::State,
    pub piano: &'a piano::State,
    pub rename: Option<&'a rename::Rename>,
    pub plugins: &'a plugins::State,
    /// The height of the editor pane, which can be dragged.
    pub editor_h: f32,
    pub targets: (
        &'a [Target; Choice::ALL.len()],
        &'a [Target; Toolbar::ALL.len()],
    ),
}

impl<'a> Look<'a> {
    pub fn project(&self) -> &'a Project {
        &self.session.project
    }

    pub fn view(&self) -> &'a ViewState {
        &self.session.ui
    }

    /// A handler that does something with the shell.
    pub fn on_shell(
        &self,
        run: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        let shell = self.shell.clone();
        move |window, cx| shell.update(cx, |shell, cx| run(shell, window, cx))
    }

    /// A click that changes the application: one undo step.
    pub fn act(
        &self,
        change: impl Fn(&mut Session) + 'static,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        self.on_shell(move |shell, window, cx| {
            change(&mut shell.session);
            shell.acted(window, cx);
        })
    }

    /// `button` as a toggle that shows `on` and sets it through `set`.
    pub fn toggle(
        &self,
        button: Button,
        on: bool,
        set: impl Fn(&mut Session, bool) + 'static,
    ) -> Button {
        let shell = self.shell.clone();
        button.on(on).on_toggle(move |on, window, cx| {
            shell.update(cx, |shell, cx| {
                set(&mut shell.session, on);
                shell.acted(window, cx);
            });
        })
    }

    /// `button` as the menu entry `label`: its check mark, and what picking it does.
    pub fn entry(&self, button: Button, label: &'static str) -> Button {
        let on = prowave_studio::menus::checked(label, self.project(), self.view());
        button
            .on(on)
            .on_click(self.on_shell(move |shell, window, cx| shell.pick(label, window, cx)))
    }

    /// The gesture handler of the value control of `param`.
    pub fn edit(&self, param: Param) -> impl Fn(&Edit, &mut Window, &mut App) + 'static {
        let shell = self.shell.clone();
        move |&edit, window, cx| {
            shell.update(cx, |shell, cx| shell.edit(param, edit, window, cx));
        }
    }

    /// What a strip slot does with what was asked of it.
    pub fn slot(
        &self,
        channel: StripKey,
        kind: SlotKind,
    ) -> impl Fn(&SlotEvent, &mut Window, &mut App) + 'static {
        let shell = self.shell.clone();
        move |&event, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.slot_event(channel, kind, event, window, cx);
            });
        }
    }

    /// The pop-up button of `choice`, showing what is chosen.
    pub fn pop_up(&self, id: &'static str, choice: Choice) -> MenuButton {
        let shell = self.shell.clone();
        MenuButton::pop_up(id, choice.value(self.session))
            .target(self.targets.0[choice as usize].clone())
            .on_open(move |target, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.open_choice(choice, target, window, cx);
                });
            })
    }

    /// The button of a toolbar's pull-down menu.
    pub fn pull_down(&self, id: &'static str, title: &str, toolbar: Toolbar) -> MenuButton {
        let shell = self.shell.clone();
        MenuButton::pull_down(id, choices::say(title))
            .target(self.targets.1[toolbar as usize].clone())
            .on_open(move |target, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.open_toolbar(toolbar, target, window, cx);
                });
            })
    }
}

impl Shell {
    /// Brings the window up to what the session says after a tick: what was asked for, the
    /// windows that follow the view state, the menus and the status line.
    pub(super) fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.session.ui.track_dialog.take() {
            Some(TrackDialog::Rename { track, .. }) => {
                self.begin_rename("header", StripKey::Track(track), window, cx);
            }
            other => self.session.ui.track_dialog = other,
        }
        if std::mem::take(&mut self.session.ui.new_track.open) {
            self.open_new_track(window, cx);
        }
        if std::mem::take(&mut self.session.ui.stack_dialog.open) {
            self.open_stack_choice(window, cx);
        }
        self.follow_region_name(window, cx);
        self.window_command(window);
        self.follow_plugin_manager(window, cx);
        self.follow_automation_editor(window, cx);
        self.follow_panels(window, cx);
        self.follow_plugins(window, cx);
        self.follow_mapping_name(window, cx);
        self.follow_piano(cx);
        if std::mem::take(&mut self.session.ui.movie.pick) {
            let ask = prowave_studio::file_dialog::FileAsk::OpenMovie;
            self.ask(ask, None, window, cx);
        }
        unported::report(&mut self.session.ui);
        // Smart Controls' Learn takes the first control moved.
        prowave_studio::smart_mapping::poll(&mut self.session.project, &mut self.session.ui);
        self.follow_lists(cx);
        self.follow_notes(cx);
        self.follow_menus(cx);
        self.follow_scale(window);
        self.follow_menu_look(cx);
        self.follow_tracks(window, cx);
        self.follow_global(window, cx);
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
        view.update(cx, |view, cx| {
            view.set_missing(missing, cx);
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
        for kind in PanelKind::ALL {
            let wanted = kind.wanted(&self.session.project, &self.session.ui);
            let panels = self.panels.clone();
            let open = panels.read(cx).is_open(&kind.id());
            // The panner of another track has another title.
            let stale = kind == PanelKind::Panner
                && self.panner_shown != self.session.ui.file_menu.atmos.panner;
            if open && (wanted.is_none() || stale) {
                panels.update(cx, |panels, cx| panels.close(&kind.id(), window, cx));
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
        let spec = PanelSpec::new(plugin_manager::ID, "Plugin Manager", (680.0, 440.0))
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
        if let Some(bar) = &self.bar {
            bar.update(cx, |bar, cx| {
                bar.set_status(status.map(Into::into), cx);
            });
        }
        if cfg!(target_os = "macos") {
            let menus = menubar::system_tree(&self.session);
            if self.system_menus.as_ref() != Some(&menus) {
                cx.set_menus(system_menus(&menus));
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
    fn status_overlay(&self, theme: &Theme) -> Option<gpui::Stateful<gpui::Div>> {
        if self.bar.is_some() {
            return None;
        }
        let status = self.session.ui.status.clone()?;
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
                .child(status),
        )
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.attach(window, cx);
        let (theme, m) = (*cx.global::<Theme>(), *cx.global::<Metrics>());
        let point = f32::from(window.rem_size()) / 16.0;
        let viewport = window.viewport_size();
        // Zoom to Fit needs to know how wide the lanes are.
        self.tracks.point = point;
        let (lanes_w, _) = self.lanes_size(window);
        if lanes_w > 0.0 {
            self.session.ui.tracks.lanes_w = lanes_w;
        }
        let (shows_lists, shows_notes) = (self.session.ui.show_lists, self.session.ui.show_notes);
        if shows_lists {
            self.make_lists(window, cx);
        }
        if shows_notes {
            self.make_notes(window, cx);
        }
        self.sync_piano_focus();
        self.prepare_piano(cx);
        let bar_h = if self.bar.is_some() {
            m.menu_bar_h
        } else {
            0.0
        };
        // The Toolbar takes its row from what is under the control bar.
        let toolbar_h = if self.session.ui.show_toolbar {
            m.app_toolbar_h
        } else {
            0.0
        };
        let height = f32::from(viewport.height) / point - bar_h - toolbar_h;
        let layout = Layout::new(f32::from(viewport.width) / point, height, &m);
        let ui = &self.session.ui;
        let inspector = layout.inspector && ui.show_inspector;
        // Without the inspector the Tracks area has its room, and the right panes take theirs.
        let whole = if inspector {
            layout.main_w
        } else {
            f32::from(viewport.width) / point
        };
        let right = if shows_lists { panes::LISTS_W } else { 0.0 }
            + if shows_notes { panes::NOTES_W } else { 0.0 };
        let pane = match ui.bottom {
            Bottom::PianoRoll => Some(Pane::Editor),
            Bottom::Pane(EditorPane::SmartControls) => Some(Pane::SmartControls),
            _ => ui.show_mixer.then_some(Pane::Mixer),
        };
        let (least, most) = Layout::editor_range(height, &m);
        let mixer_height = mixer::mixer_pane_height(&self.session, height, layout.pane_h, &m);
        let editor_h = self.editor_h.unwrap_or(layout.pane_h);
        let look = Look {
            theme,
            m,
            layout: Layout {
                main_w: (whole - right).max(0.0),
                inspector,
                pane_h: if pane == Some(Pane::Mixer) {
                    mixer_height
                } else {
                    layout.pane_h
                },
                ..layout
            },
            session: &self.session,
            meters: &self.meters,
            shell: cx.entity(),
            window: window.window_handle(),
            point,
            scrolls: &self.scrolls,
            tracks: &self.tracks,
            piano: &self.piano,
            rename: self.rename.as_ref(),
            plugins: &self.plugins,
            editor_h: editor_h.min(most).max(least),
            targets: (&self.choice_targets, &self.toolbar_targets),
        };
        let resizes = matches!(pane, Some(Pane::Editor | Pane::SmartControls));
        let divider = resizes.then(|| {
            let shell = cx.entity();
            Splitter::new("editor-divider", look.editor_h, least, most, Grow::Up)
                .default_value(look.layout.pane_h)
                .label("Editor height")
                .on_edit(move |edit, _, cx| {
                    if let &Edit::Change(height) = edit {
                        shell.update(cx, |shell, cx| {
                            shell.editor_h = Some(height);
                            cx.notify();
                        });
                    }
                })
        });
        let pane = pane.map(|pane| match pane {
            Pane::Mixer => mixer::pane(&look, cx),
            Pane::Editor => piano::pane(&look),
            Pane::SmartControls => smart::pane(&look, self.mapping_name.as_ref(), cx),
        });
        let prompt = prompts::overlay(&look, &self.prompt_focus, self.asking);
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|shell, event, window, cx| {
                shell.key_going_down(event, window, cx);
            }))
            .on_key_down(cx.listener(|shell, event, window, cx| {
                shell.key_coming_up(event, window, cx);
            }))
            .on_action(cx.listener(|shell, command: &MenuCommand, window, cx| {
                shell.pick(&command.id, window, cx);
            }))
            .on_drop(cx.listener(|shell, paths: &ExternalPaths, window, cx| {
                shell.files_dropped(paths, window, cx);
            }))
            .bg(theme.split)
            .font_family(FONT_FAMILY)
            .text_size(dp(m.text))
            .line_height(dp(m.text * 1.3))
            .text_color(theme.text)
            .children(self.bar.clone())
            .child(control_bar::control_bar(&look))
            .children(ui.show_toolbar.then(|| toolbar_row::toolbar_row(&look, cx)))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .children(inspector.then(|| inspector::inspector(&look)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(tracks::tracks(&look))
                            .children(divider)
                            .children(pane),
                    )
                    .children(
                        self.lists
                            .as_ref()
                            .filter(|_| shows_lists)
                            .map(|shown| lists::lists(&look, shown)),
                    )
                    .children(
                        self.notes
                            .as_ref()
                            .filter(|_| shows_notes)
                            .map(|notes| panes::notes(&look, notes)),
                    ),
            )
            .children(self.status_overlay(&theme))
            .child(self.panels.clone())
            .child(self.host.clone())
            .children(prompt)
    }
}

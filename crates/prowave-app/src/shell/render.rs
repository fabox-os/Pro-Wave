//! The window: what every part of it draws with, how they are laid out, and what is kept in
//! step with the session after each tick.

use gpui::{
    div, AnyWindowHandle, App, Context, Entity, ExternalPaths, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Window,
};
use prowave_document::model::Project;
use prowave_studio::editor_pane::Pane as EditorPane;
use prowave_studio::file_browser::Tab;
use prowave_studio::session::Session;
use prowave_studio::{Bottom, ViewState};
use prowave_ui_kit::{
    dp, resize_edges, Button, Edit, Grow, MenuButton, MenuCommand, Metrics, SlotEvent, Splitter,
    Target, Theme, FONT_FAMILY,
};

use super::browse;
use super::chartroom;
use super::choices::{self, Choice};
use super::chooser;
use super::controls::Param;
use super::layout::Layout;
use super::meters::Meters;
use super::toolbars::Toolbar;
use super::{
    audio, control_bar, dialogs, editors, file_menu, inspector, lists, live, mixer, movie, naming,
    panes, performers, piano, plugins, print, prompts, rename, score, smart, steps, tempo,
    toolbar_row, tracks, Pane, Scrolls, Shell, SlotKind, StripKey,
};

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
    pub score: &'a score::State,
    pub editors: &'a editors::State,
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
        self.make_browser_fields(window, cx);
        self.sync_piano_focus();
        self.prepare_piano(cx);
        self.load_pattern_libraries();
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
        let width = f32::from(viewport.width) / point;
        let layout = Layout::new(width, height, &m);
        let ui = &self.session.ui;
        let library_w = if ui.show_library { m.library_w } else { 0.0 };
        let browser_w = if ui.browser.open.is_some() {
            m.browser_w
        } else {
            0.0
        };
        let inspector = ui.show_inspector && layout.inspector_beside(library_w + browser_w, &m);
        // Without the inspector the Tracks area has its room, and the side panes take theirs.
        let whole = width - library_w - browser_w - if inspector { m.inspector_w } else { 0.0 };
        let right = if shows_lists { panes::LISTS_W } else { 0.0 }
            + if shows_notes { panes::NOTES_W } else { 0.0 };
        let pane = match ui.bottom {
            Bottom::PianoRoll => Some(Pane::Editor),
            Bottom::Pane(EditorPane::SmartControls) => Some(Pane::SmartControls),
            Bottom::Pane(EditorPane::Score) => Some(Pane::Score),
            Bottom::Pane(EditorPane::Steps) => Some(Pane::Steps),
            Bottom::Pane(EditorPane::Session) => Some(Pane::Session),
            Bottom::Pane(EditorPane::Performers) => Some(Pane::Performers),
            Bottom::Pane(EditorPane::SmartTempo) => Some(Pane::SmartTempo),
            Bottom::Pane(EditorPane::AudioEditor) => Some(Pane::AudioEditor),
            Bottom::Pane(EditorPane::Movie) => Some(Pane::Movie),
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
            score: &self.score,
            editors: &self.editors,
            rename: self.rename.as_ref(),
            plugins: &self.plugins,
            editor_h: editor_h.min(most).max(least),
            targets: (&self.choice_targets, &self.toolbar_targets),
        };
        let resizes = pane.is_some_and(|pane| pane != Pane::Mixer);
        let divider = resizes.then(|| {
            let shell = cx.entity();
            Splitter::new("editor-divider", look.editor_h, least, most, Grow::Up)
                .default_value(look.layout.pane_h)
                .label(choices::say("Editor height"))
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
            Pane::Score => score::pane(&look),
            Pane::Steps => editors::pane(
                &look,
                EditorPane::Steps,
                steps::editor(&look, editors::Surface::Dock),
            ),
            Pane::Session => editors::pane(
                &look,
                EditorPane::Session,
                steps::editor(&look, editors::Surface::Dock),
            ),
            Pane::Performers => {
                editors::pane(&look, EditorPane::Performers, performers::body(&look, cx))
            }
            Pane::SmartTempo => tempo::pane(&look),
            Pane::AudioEditor => audio::pane(&look),
            Pane::Movie => editors::pane(&look, EditorPane::Movie, movie::pane(&look)),
        });
        let chooser = chooser::screen(&look, width, &self.chooser_scroll);
        let chartroom = chartroom::overlay(&look, &self.chartroom);
        let name = self.browse.name.as_ref();
        let prompt = prompts::overlay(&look, &self.prompt_focus, self.asking, name)
            .or_else(|| print::overlay(&look))
            .or_else(|| naming::overlay(&look, self.naming.as_ref()))
            .or_else(|| dialogs::sheet(&look, self.typing_figure.as_ref()))
            .or_else(|| file_menu::overlay(&look, &self.file));
        let root = div()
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
            .capture_key_up(cx.listener(|shell, event, window, cx| {
                shell.typing_up(event, window, cx);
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
            .children(self.bar.clone());
        // The Project Chooser covers everything under the menu bar.
        if let Some(chooser) = chooser {
            return root
                .child(chooser)
                .children(self.status_overlay(&theme))
                .child(self.panels.clone())
                .child(self.host.clone())
                .children(chartroom)
                .children(prompt)
                .children(resize_edges(window, cx));
        }
        root.child(control_bar::control_bar(&look))
            .children(ui.show_toolbar.then(|| toolbar_row::toolbar_row(&look, cx)))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .children(
                        ui.show_library
                            .then(|| browse::library(&look, &self.browse)),
                    )
                    .children(inspector.then(|| inspector::inspector(&look)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(live::beside(&look, cx))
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
                    )
                    .children(ui.browser.open.map(|tab| match tab {
                        Tab::Loops => browse::loops(&look, &self.browse),
                        Tab::Files => browse::files(&look, &self.browse),
                    })),
            )
            .children(self.status_overlay(&theme))
            .child(self.panels.clone())
            .child(self.host.clone())
            .children(chartroom)
            .children(prompt)
            .children(resize_edges(window, cx))
    }
}

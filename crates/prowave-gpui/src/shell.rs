//! The main window as Logic lays it out: control bar across the top, inspector on the left, the
//! Tracks area, and under it the Mixer or an editor. A new project with one audio track, whose
//! controls work on the shell's own [`Demo`] state until the session is connected.

mod choices;
mod control_bar;
mod demo;
mod editor;
mod inspector;
mod layout;
mod list_data;
mod menubar;
mod mixer;
mod open;
mod panes;
mod parts;
mod plugin_manager;
mod rename;
mod strip;
mod texts;
mod tracks;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    div, AnyWindowHandle, App, AppContext, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Render, ScrollHandle, Styled, Task, Window,
};
use prowave_ui_kit::{
    bind_menu_keys, dp, system_menus, Button, Edit, Grow, MenuBar, MenuBarEvent, MenuButton,
    MenuCommand, MenuHost, Metrics, PanelMode, PanelSpec, Panels, SlotEvent, Splitter, Target,
    Theme, FONT_FAMILY,
};

pub use choices::{Choice, Toolbar};
pub use demo::{Channel, Demo, Insert, Param, Step, AUDIO, MASTER, MAX_TRACK_NAME, STEREO_OUT};
pub use layout::Layout;
pub use list_data::{Event, Marker};
pub use menubar::MenuModel;
pub use open::SlotKind;
pub use plugin_manager::{Plugin, PluginManager};

/// How often the meters move.
const TICK: Duration = Duration::from_millis(33);

/// What the bottom pane shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Mixer,
    Editor,
}

/// The main window's view.
pub struct Shell {
    demo: Demo,
    focus: FocusHandle,
    /// Runs while the meters move.
    ticking: Option<Task<()>>,
    menus: Rc<RefCell<MenuModel>>,
    /// The menu bar drawn in the window, where the system has none.
    bar: Option<Entity<MenuBar>>,
    /// The open pop-up or context menu.
    host: Entity<MenuHost>,
    /// Where the pop-up and toolbar menu buttons are.
    choice_targets: [Target; Choice::ALL.len()],
    toolbar_targets: [Target; Toolbar::ALL.len()],
    scrolls: Scrolls,
    panels: Entity<Panels>,
    /// The view of the Plugin Manager panel, while it has been open.
    plugin_manager: Option<Entity<PluginManager>>,
    notes: Option<panes::Notes>,
    lists: Option<panes::Lists>,
    rename: Option<rename::Rename>,
    /// The window the shell is drawn in.
    window: Option<AnyWindowHandle>,
}

/// The scroll positions of the areas.
#[derive(Default)]
struct Scrolls {
    /// The headers and lanes, down.
    tracks: ScrollHandle,
    /// The ruler and lanes, along the song.
    time: ScrollHandle,
    /// The Mixer's strips, sideways.
    mixer: ScrollHandle,
}

/// Puts the menus in the macOS menu bar. Choosing an entry there dispatches
/// [`MenuCommand`], which the shell reports.
pub fn install_system_menus(cx: &mut App) {
    let tree = MenuModel::new().system_tree();
    bind_menu_keys(&tree, cx);
    cx.set_menus(system_menus(&tree));
}

impl Shell {
    /// The shell, with a menu bar of its own unless the system has one.
    pub fn new(pane: Pane, cx: &mut Context<Self>) -> Self {
        Self::with_menu_bar(pane, !cfg!(target_os = "macos"), cx)
    }

    /// The shell with or without the menu bar drawn in the window.
    pub fn with_menu_bar(pane: Pane, drawn: bool, cx: &mut Context<Self>) -> Self {
        let demo = Demo::new(pane);
        let menus = Rc::new(RefCell::new(MenuModel::new()));
        menus.borrow_mut().follow(&demo);
        let bar = drawn.then(|| {
            let titles = menus.borrow().titles();
            let model = menus.clone();
            let bar = cx.new(|_| {
                MenuBar::new("Pro Wave", titles, move |index| {
                    model.borrow().entries(index)
                })
            });
            cx.subscribe(&bar, |shell, _, event: &MenuBarEvent, cx| {
                let MenuBarEvent::Picked(id) = event;
                shell.report(id.clone(), cx);
            })
            .detach();
            bar
        });
        Self {
            demo,
            focus: cx.focus_handle(),
            ticking: None,
            menus,
            bar,
            host: cx.new(|_| MenuHost::default()),
            choice_targets: Default::default(),
            toolbar_targets: Default::default(),
            scrolls: Scrolls::default(),
            panels: cx.new(|cx| Panels::new(PanelMode::Overlay, cx)),
            plugin_manager: None,
            notes: None,
            lists: None,
            rename: None,
            window: None,
        }
    }

    /// Opens panels as native windows, as the program does; without this they are boxes in
    /// the window, for tests and screenshots.
    pub fn native_panels(mut self, cx: &mut Context<Self>) -> Self {
        self.panels = cx.new(|cx| Panels::new(PanelMode::Windows, cx));
        self
    }

    pub fn panels(&self) -> &Entity<Panels> {
        &self.panels
    }

    /// The Plugin Manager's view, once opened.
    pub fn plugin_manager(&self) -> Option<&Entity<PluginManager>> {
        self.plugin_manager.as_ref()
    }

    pub fn open_plugin_manager(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shell = cx.weak_entity();
        let panels = self.panels.downgrade();
        let spec = PanelSpec::new(plugin_manager::ID, "Plugin Manager", (680.0, 440.0))
            .min_size(520.0, 260.0);
        self.panels.update(cx, |host, cx| {
            host.open(
                spec,
                move |window, cx| {
                    let view = cx.new(|cx| PluginManager::new(panels, window, cx));
                    // The shell may be gone by then.
                    let _ = shell.update(cx, |shell, _| {
                        shell.plugin_manager = Some(view.clone());
                    });
                    view.into()
                },
                window,
                cx,
            );
        });
    }

    /// Adds tracks to the demo, for the scenes and tests that need the areas to scroll.
    pub fn demo_tracks(&mut self, count: usize, cx: &mut Context<Self>) {
        self.demo.add_tracks(count);
        cx.notify();
    }

    /// Shows or hides a part of the demo by the name its button has, such as "lists".
    pub fn demo_show(&mut self, name: &'static str, on: bool, cx: &mut Context<Self>) {
        self.demo.set_lit(name, on);
        cx.notify();
    }

    /// Sets the height of the editor pane, as dragging its divider does.
    pub fn demo_editor_height(&mut self, points: f32, cx: &mut Context<Self>) {
        self.demo.editor_h = Some(points);
        cx.notify();
    }

    /// Writes the Note Pad's text, before it is first shown.
    pub fn demo_notes(&mut self, text: &str) {
        self.demo.notes = text.to_string();
    }

    /// Scrolls the tracks down, the song along and the strips across, in points from the
    /// start, as far as each goes.
    pub fn demo_scroll(&mut self, down: f32, along: f32, across: f32, window: &Window) {
        let point = f32::from(window.rem_size()) / 16.0;
        let at = |x: f32, y: f32| gpui::point(gpui::px(-x * point), gpui::px(-y * point));
        self.scrolls.tracks.set_offset(at(0.0, down));
        self.scrolls.time.set_offset(at(along, 0.0));
        self.scrolls.mixer.set_offset(at(across, 0.0));
    }

    /// Puts an effect in an Audio FX slot, for a scene that shows its menu.
    pub fn demo_plug(&mut self, channel: usize, k: usize, kind: prowave_engine::FxKind) {
        self.demo.plug(channel, k, choices::PluginAct::Effect(kind));
    }

    pub fn menu_bar(&self) -> Option<&Entity<MenuBar>> {
        self.bar.as_ref()
    }

    pub fn menu_host(&self) -> &Entity<MenuHost> {
        &self.host
    }

    /// The whole menu tree as it would open now, each menu with its title.
    pub fn menu_tree(&self) -> Vec<(gpui::SharedString, Vec<prowave_ui_kit::MenuEntry>)> {
        self.menus.borrow().tree()
    }

    /// The shell in a window of the desktop, with the keyboard focus.
    pub fn open(pane: Pane, window: &mut Window, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let shell = Self::new(pane, cx).native_panels(cx);
            shell.focus(window, cx);
            shell
        })
    }

    /// Gives the shell the keyboard focus, so that Tab goes through its controls.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    pub fn demo(&self) -> &Demo {
        &self.demo
    }

    /// Starts the meters if there is something for them to show.
    fn wake(&mut self, cx: &mut Context<Self>) {
        if self.ticking.is_some() || !self.demo.animating() {
            return;
        }
        self.ticking = Some(cx.spawn(async move |shell, cx| loop {
            cx.background_executor().timer(TICK).await;
            let more = shell.update(cx, |shell, cx| {
                let more = shell.demo.tick(TICK.as_secs_f32());
                if !more {
                    shell.ticking = None;
                }
                cx.notify();
                more
            });
            if !matches!(more, Ok(true)) {
                break;
            }
        }));
    }
}

/// What every part of the shell draws with: the look, the state and the way back to the shell.
struct Look<'a> {
    theme: Theme,
    m: Metrics,
    layout: Layout,
    demo: &'a Demo,
    shell: Entity<Shell>,
    /// Pixels in a point.
    point: f32,
    scrolls: &'a Scrolls,
    rename: Option<&'a rename::Rename>,
    /// The height of the editor pane, which can be dragged.
    editor_h: f32,
    targets: (
        &'a [Target; Choice::ALL.len()],
        &'a [Target; Toolbar::ALL.len()],
    ),
}

impl Look<'_> {
    /// A handler that changes the state with what a control reported.
    fn update<T: 'static>(
        &self,
        change: impl Fn(&mut Demo, T) + 'static,
    ) -> impl Fn(T, &mut Window, &mut App) + 'static {
        let shell = self.shell.clone();
        move |value, _, cx| {
            shell.update(cx, |shell, cx| {
                change(&mut shell.demo, value);
                shell.wake(cx);
                cx.notify();
            });
        }
    }

    /// The gesture handler of the value control of `param`.
    fn edit(&self, param: Param) -> impl Fn(&Edit, &mut Window, &mut App) + 'static {
        let apply = self.update(move |demo, edit| demo.edit(param, &edit));
        move |edit, window, cx| apply(*edit, window, cx)
    }

    /// A click handler.
    fn act(
        &self,
        change: impl Fn(&mut Demo) + 'static,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        let apply = self.update(move |demo, ()| change(demo));
        move |window, cx| apply((), window, cx)
    }

    /// What a strip slot does with what was asked of it.
    fn slot(
        &self,
        channel: usize,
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
    fn pop_up(&self, id: &'static str, choice: Choice) -> MenuButton {
        let shell = self.shell.clone();
        MenuButton::pop_up(id, choice.value(self.demo))
            .target(self.targets.0[choice as usize].clone())
            .on_open(move |target, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.open_choice(choice, target, window, cx);
                });
            })
    }

    /// The button of a toolbar's pull-down menu.
    fn pull_down(&self, id: &'static str, title: &str, toolbar: Toolbar) -> MenuButton {
        let shell = self.shell.clone();
        MenuButton::pull_down(id, choices::say(title))
            .target(self.targets.1[toolbar as usize].clone())
            .on_open(move |target, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.open_toolbar(toolbar, target, window, cx);
                });
            })
    }

    /// `button` as a toggle that shows `on` and sets it through `set`.
    fn toggle(&self, button: Button, on: bool, set: impl Fn(&mut Demo, bool) + 'static) -> Button {
        button.on(on).on_toggle(self.update(set))
    }

    /// `button` as a toggle of its own, one that changes nothing else yet.
    fn switch(&self, button: Button, name: &'static str) -> Button {
        self.toggle(button, self.demo.is_lit(name), move |demo, on| {
            demo.set_lit(name, on)
        })
    }

    /// `button` as one of the choices `group`, of which `chosen` is lit.
    fn choice(&self, button: Button, group: &'static [&'static str], name: &'static str) -> Button {
        self.toggle(button, self.demo.is_lit(name), move |demo, _| {
            for &other in group {
                demo.set_lit(other, other == name);
            }
        })
    }
}

impl Shell {
    /// Where the menus are the system's, the status line lies over the foot of the window.
    fn status_overlay(&self, theme: &Theme) -> Option<gpui::Stateful<gpui::Div>> {
        if self.bar.is_some() {
            return None;
        }
        let status = self.demo.status.clone()?;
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
        let (theme, m) = (*cx.global::<Theme>(), *cx.global::<Metrics>());
        let point = f32::from(window.rem_size()) / 16.0;
        let viewport = window.viewport_size();
        self.window = Some(window.window_handle());
        let shows_lists = self.demo.is_lit("lists");
        let shows_notes = self.demo.is_lit("note-pad");
        if shows_lists {
            self.make_lists(window, cx);
        }
        if shows_notes {
            self.make_notes(window, cx);
        }
        self.menus.borrow_mut().follow(&self.demo);
        let bar_h = if self.bar.is_some() {
            m.menu_bar_h
        } else {
            0.0
        };
        let layout = Layout::new(
            f32::from(viewport.width) / point,
            f32::from(viewport.height) / point - bar_h,
            &m,
        );
        let inspector = layout.inspector && self.demo.inspector;
        // Without the inspector the Tracks area has its room, and the right panes take theirs.
        let whole = if inspector {
            layout.main_w
        } else {
            f32::from(viewport.width) / point
        };
        let right = if shows_lists { panes::LISTS_W } else { 0.0 }
            + if shows_notes { panes::NOTES_W } else { 0.0 };
        let (least, most) = Layout::editor_range(f32::from(viewport.height) / point - bar_h, &m);
        let editor_h = self.demo.editor_h.unwrap_or(layout.pane_h);
        let look = Look {
            theme,
            m,
            layout: Layout {
                main_w: (whole - right).max(0.0),
                inspector,
                ..layout
            },
            demo: &self.demo,
            shell: cx.entity(),
            point,
            scrolls: &self.scrolls,
            rename: self.rename.as_ref(),
            editor_h: editor_h.min(most).max(least),
            targets: (&self.choice_targets, &self.toolbar_targets),
        };
        let pane = match self.demo.pane {
            Pane::Mixer => mixer::mixer(&look, cx),
            Pane::Editor => editor::editor(&look),
        };
        let divider = (self.demo.pane == Pane::Editor).then(|| {
            let resize = look.update(|demo, edit: Edit| {
                if let Edit::Change(height) = edit {
                    demo.editor_h = Some(height);
                }
            });
            Splitter::new("editor-divider", look.editor_h, least, most, Grow::Up)
                .default_value(look.layout.pane_h)
                .label("Editor height")
                .on_edit(move |edit, window, cx| resize(*edit, window, cx))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .on_action(cx.listener(|shell, command: &MenuCommand, _, cx| {
                if command.id == menubar::QUIT {
                    cx.quit();
                } else {
                    shell.report(command.id.clone(), cx);
                }
            }))
            .on_key_down(
                cx.listener(|shell, event: &gpui::KeyDownEvent, window, cx| {
                    let key = &event.keystroke;
                    // F10 opens the menu bar, as on Linux and Windows.
                    if key.key == "f10" && !key.modifiers.modified() {
                        if let Some(bar) = &shell.bar {
                            cx.stop_propagation();
                            bar.update(cx, |bar, cx| bar.open_by_key(0, window, cx));
                        }
                    }
                    if key.key == "tab" && !key.modifiers.control && !key.modifiers.platform {
                        cx.stop_propagation();
                        if key.modifiers.shift {
                            window.focus_prev(cx);
                        } else {
                            window.focus_next(cx);
                        }
                    }
                }),
            )
            .bg(theme.split)
            .font_family(FONT_FAMILY)
            .text_size(dp(m.text))
            .line_height(dp(m.text * 1.3))
            .text_color(theme.text)
            .children(self.bar.clone())
            .child(control_bar::control_bar(&look))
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
                            .child(pane),
                    )
                    .children(
                        self.lists
                            .as_ref()
                            .filter(|_| shows_lists)
                            .map(|lists| panes::lists(&look, lists)),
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
    }
}

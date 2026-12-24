//! The plug-in windows: which are open and what each shows is `MixerView::plugin_windows`, kept
//! in step with the project after every tick; here they are drawn in panels of the kit, one
//! each. A window has the header of Logic's (`frame`), and under it the effect's face
//! (`face`, `faces`), its Controls (`controls`), or nothing of its own while a hosted plug-in's
//! process shows its window.

mod actions;
mod controls;
mod edit;
mod face;
mod faces;
mod frame;
mod graph;

use std::time::Duration;

use gpui::{AppContext, Context, Window};
use prowave_document::hosted_plugins;
use prowave_document::i18n::tr;
use prowave_document::model::{Insert, Project};
use prowave_engine::FxKind;
use prowave_studio::fx_curves::Analyzer;
use prowave_studio::fx_ui::{self, PluginView};
use prowave_studio::mixer::edit::strip_inserts;
use prowave_studio::mixer::MASTER_STRIP;
use prowave_studio::plugin_history::Settings;
use prowave_studio::plugin_ui_prefs::PluginUiMode;
use prowave_studio::plugin_windows::PluginWindow;
use prowave_ui_kit::{Metrics, PanelSpec};

pub use actions::Act;
pub(super) use edit::{node, release_param, set_param};

use super::{PanelKind, Shell, ShellPanel};

/// What the shell keeps for its plug-in windows that is no view state.
#[derive(Default)]
pub(super) struct State {
    /// The settings of a window as they were before the gesture under way.
    before: Option<(u32, Settings)>,
    /// Where the saved settings of hosted plug-ins are, when not the user's folder.
    config: Option<std::path::PathBuf>,
}

/// What the panel of the window `key` is known by.
pub(super) fn panel_id(key: u32) -> String {
    format!("plugin-{key}")
}

/// The window a panel of this id belongs to.
pub(super) fn key_of(id: &str) -> Option<u32> {
    id.strip_prefix("plugin-")?.parse().ok()
}

/// The insert in `slot` of `strip`.
pub(super) fn insert_of(p: &Project, strip: usize, slot: usize) -> Option<Insert> {
    if strip != MASTER_STRIP && strip >= p.tracks.len() {
        return None;
    }
    strip_inserts(p, strip).get(slot).copied()
}

/// What the strip of a window is called.
pub(super) fn strip_name(p: &Project, strip: usize) -> String {
    match p.tracks.get(strip) {
        Some(track) if strip != MASTER_STRIP => track.name.clone(),
        _ => tr("Stereo Out").to_string(),
    }
}

/// What a window shows under its header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum View {
    Face,
    Controls,
    /// The hosted plug-in's own window, in its process; its Controls here while that does not
    /// come up.
    OwnWindow,
}

/// What `window` shows of `insert`; `preferred` is the saved choice for hosted plug-ins.
pub(super) fn view_of(insert: &Insert, window: &PluginWindow, preferred: PluginUiMode) -> View {
    if insert.hosted != 0 {
        let instance = hosted_plugins::instance(insert.hosted);
        let crashed = hosted_plugins::crashed(insert.hosted);
        let has = !crashed && instance.is_some_and(|i| i.has_editor());
        return match fx_ui::plugin_view(has, crashed, preferred, window.view) {
            PluginView::Editor => View::OwnWindow,
            PluginView::Sliders => View::Controls,
        };
    }
    match window.view {
        Some(PluginUiMode::Sliders) => View::Controls,
        _ if face::face_of(insert).is_some() => View::Face,
        _ => View::Controls,
    }
}

/// The content size of a window in points.
pub(super) fn size_of(insert: &Insert, view: View, naming: bool, m: &Metrics) -> (f32, f32) {
    let (width, body) = match (view, face::face_of(insert)) {
        (View::Face, Some(face)) => (face.size)(insert),
        _ => controls::SIZE,
    };
    let rows = if naming { 3.0 } else { 2.0 };
    let height = rows * m.plugin_row_h + 1.0 + body + m.plugin_foot_h;
    (width.max(frame::MIN_WIDTH), height)
}

impl Shell {
    /// Brings the plug-in windows and their panels up to the session.
    pub(super) fn follow_plugins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ui = &mut self.session.ui;
        let mixer = &mut ui.mixer;
        mixer
            .plugin_windows
            .sync(&self.session.project, &mut mixer.fx_window);
        // What a slot's menu chose is with its window now.
        mixer.plugin_view_override = None;
        let keys: Vec<u32> = mixer
            .plugin_windows
            .windows()
            .iter()
            .map(|w| w.key)
            .collect();
        for (place, &key) in keys.iter().enumerate() {
            self.follow_plugin(key, place, window, cx);
        }
        let open = self.panels.read(cx).ids();
        let still = self.session.ui.mixer.plugin_windows.windows();
        let gone: Vec<_> = open
            .into_iter()
            .filter(|id| key_of(id).is_some_and(|key| !still.iter().any(|w| w.key == key)))
            .collect();
        for id in gone {
            self.close_plugin_panel(&id, window, cx);
        }
        if let Some(key) = self.session.ui.mixer.plugin_windows.take_raise() {
            let panels = self.panels.clone();
            panels.update(cx, |panels, cx| {
                panels.front_of(&panel_id(key), window, cx);
            });
        }
    }

    fn follow_plugin(
        &mut self,
        key: u32,
        place: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let preferred = self.session.ui.mixer.preferred_plugin_ui;
        let Some(shown) = self.session.ui.mixer.plugin_windows.get(key).cloned() else {
            return;
        };
        let (strip, slot) = (shown.strip, shown.slot);
        let Some(insert) = insert_of(&self.session.project, strip, slot) else {
            return;
        };
        if let Some(w) = self.session.ui.mixer.plugin_windows.get_mut(key) {
            w.history.opened(Settings::of(&insert));
        }
        let view = view_of(&insert, &shown, preferred);
        if view == View::OwnWindow {
            if self.follow_own_window(key, &shown, insert, window, cx) {
                return;
            }
        } else if let Some(w) = self.session.ui.mixer.plugin_windows.get_mut(key) {
            // Controls must not leave the plug-in's window behind.
            fx_ui::forget_editor(&mut w.editor, None);
        }
        let naming = self.naming(insert.hosted);
        let m = *cx.global::<Metrics>();
        let size = size_of(&insert, view, naming, &m);
        let title = strip_name(&self.session.project, strip);
        let id = panel_id(key);
        if self.panels.read(cx).is_open(&id) {
            let panels = self.panels.clone();
            panels.update(cx, |panels, cx| {
                panels.update(&id, title, size, window, cx);
            });
        } else {
            self.open_plugin_panel(key, title, size, place, window, cx);
        }
    }

    /// A frame of a hosted plug-in's own window. Returns whether it stands in for ours.
    fn follow_own_window(
        &mut self,
        key: u32,
        shown: &PluginWindow,
        insert: Insert,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(instance) = hosted_plugins::instance(insert.hosted) else {
            return false;
        };
        let (strip, slot) = (shown.strip, shown.slot);
        let owner = strip_name(&self.session.project, strip);
        let now = self.seconds(cx);
        let mut editor = shown.editor;
        let mut bypass = insert.bypass;
        let frame = fx_ui::follow_editor(
            &instance,
            insert.hosted,
            &owner,
            &mut editor,
            &mut bypass,
            now,
        );
        let windows = &mut self.session.ui.mixer.plugin_windows;
        if let Some(w) = windows.get_mut(key) {
            w.editor = editor;
        }
        if bypass != insert.bypass {
            fx_ui::apply_plugin_window(
                &mut self.session.project,
                strip,
                slot,
                insert,
                bypass,
                false,
            );
            self.settle(window, cx);
        }
        if frame.closed {
            let mixer = &mut self.session.ui.mixer;
            mixer.plugin_windows.close(key, &mut mixer.fx_window);
            self.close_plugin_panel(&panel_id(key), window, cx);
            return true;
        }
        if frame.stands_in {
            self.close_plugin_panel(&panel_id(key), window, cx);
            // Its close and power buttons are in another process: look again soon.
            self.schedule(Duration::from_millis(100), window, cx);
        }
        frame.stands_in
    }

    fn close_plugin_panel(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let panels = self.panels.clone();
        panels.update(cx, |panels, cx| panels.close(id, window, cx));
        if let Some(key) = key_of(id) {
            self.drop_plugin_view(key);
        }
    }

    /// A window's view goes with it: a key is never used again.
    fn drop_plugin_view(&mut self, key: u32) {
        self.panel_views
            .retain(|(kind, _)| *kind != PanelKind::Plugin(key));
    }

    fn open_plugin_panel(
        &mut self,
        key: u32,
        title: String,
        size: (f32, f32),
        place: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let kind = PanelKind::Plugin(key);
        let spec = PanelSpec::new(panel_id(key), title, size)
            .min_size(320.0, 200.0)
            .cascade(u8::try_from(place % 8).unwrap_or(0));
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

    /// Whether the settings menu of this plug-in asks for a name.
    pub(super) fn naming(&self, plugin: u32) -> bool {
        let rows = &self.session.ui.mixer.plugin_settings;
        plugin != 0 && rows.get(&plugin).is_some_and(|r| r.naming.is_some())
    }

    /// The window `key` is the one used: what the commands act on.
    pub(super) fn focus_plugin(&mut self, key: u32) {
        let mixer = &mut self.session.ui.mixer;
        mixer.plugin_windows.focus(key, &mut mixer.fx_window);
    }

    /// The user closed the window of `key`.
    pub(super) fn plugin_closed(&mut self, key: u32) {
        self.drop_plugin_view(key);
        let mixer = &mut self.session.ui.mixer;
        mixer.plugin_windows.close(key, &mut mixer.fx_window);
    }

    /// Whether a window shows an analyzer, which moves by itself.
    pub(super) fn analyzing(&self) -> bool {
        self.analyzed().is_some()
    }

    /// The strip and slot of the window the engine's tap is for: the one used last that shows
    /// an analyzer.
    fn analyzed(&self) -> Option<(usize, usize)> {
        let mixer = &self.session.ui.mixer;
        let preferred = mixer.preferred_plugin_ui;
        let windows = mixer.plugin_windows.windows();
        let found = windows.iter().rev().find(|w| {
            let on = mixer.eq_analyzers.get(&(w.strip, w.slot));
            on.is_some_and(|a| *a != Analyzer::Off)
                && insert_of(&self.session.project, w.strip, w.slot).is_some_and(|i| {
                    i.kind == FxKind::ChannelEq && view_of(&i, w, preferred) == View::Face
                })
        });
        found.map(|w| (w.strip, w.slot))
    }

    /// Before a tick: asks the engine for the sound of the effect whose analyzer shows.
    pub(super) fn listen_analyzer(&mut self) {
        if let Some((strip, slot)) = self.analyzed() {
            self.session.ui.fx_tap.listen(strip, slot);
        }
    }
}

/// The content of the panel of the window `key`.
pub(super) fn content(
    look: &super::Look,
    key: u32,
    panel: &ShellPanel,
    size: (f32, f32),
) -> gpui::Div {
    frame::window(look, key, panel, size)
}

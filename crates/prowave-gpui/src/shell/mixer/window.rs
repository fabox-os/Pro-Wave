//! The Mixer in a window of its own (Window > Open Mixer): the same strips on the same
//! project, with its own scroll position, menus and keyboard.

use gpui::{
    div, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, Styled, Window,
};
use prowave_ui_kit::{dp, MenuHost, Metrics, Target, Theme, FONT_FAMILY};

use crate::shell::choices::Choice;
use crate::shell::layout::Layout;
use crate::shell::toolbars::Toolbar;
use crate::shell::{Look, PanelWindow, Scrolls, Shell};

/// What the panel is known by.
pub const MIXER_WINDOW: &str = "mixer";

/// The content of the floating Mixer.
pub struct MixerWindow {
    shell: Entity<Shell>,
    focus: FocusHandle,
    host: Entity<MenuHost>,
    scrolls: Scrolls,
    choice_targets: [Target; Choice::ALL.len()],
    toolbar_targets: [Target; Toolbar::ALL.len()],
}

impl MixerWindow {
    pub fn new(shell: Entity<Shell>, cx: &mut Context<Self>) -> Self {
        cx.observe(&shell, |_, _, cx| cx.notify()).detach();
        Self {
            shell,
            focus: cx.focus_handle(),
            host: cx.new(|_| MenuHost::default()),
            scrolls: Scrolls::default(),
            choice_targets: Default::default(),
            toolbar_targets: Default::default(),
        }
    }

    /// Where this window's menus open.
    pub fn menu_host(&self) -> &Entity<MenuHost> {
        &self.host
    }

    /// Scrolls the strips across, in points from the first.
    pub fn scroll_to(&mut self, across: f32, window: &Window) {
        let point = f32::from(window.rem_size()) / 16.0;
        let x = gpui::px(-across.max(0.0) * point);
        self.scrolls.mixer.set_offset(gpui::point(x, gpui::px(0.0)));
    }
}

impl Render for MixerWindow {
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
            true => window.viewport_size(),
            false => self.shell.read(cx).mixer_box(cx),
        };
        let (width, height) = (
            f32::from(size.width) / point,
            f32::from(size.height) / point,
        );
        let shell = self.shell.read(cx);
        let look = Look {
            theme,
            m,
            layout: Layout {
                main_w: width,
                inspector: false,
                pane_h: height,
                ..Layout::new(width, height, &m)
            },
            session: &shell.session,
            meters: &shell.meters,
            shell: self.shell.clone(),
            window: handle,
            point,
            scrolls: &self.scrolls,
            tracks: &shell.tracks,
            rename: shell.rename.as_ref(),
            editor_h: 0.0,
            targets: (&self.choice_targets, &self.toolbar_targets),
        };
        let content = super::content(&look, cx, width, height);
        let root = div()
            .flex()
            .flex_col()
            .w_full()
            .h(dp(height))
            .font_family(FONT_FAMILY)
            .text_size(dp(m.text))
            .line_height(dp(m.text * 1.3))
            .text_color(theme.text)
            .child(content);
        if !own {
            return root;
        }
        let (down, up) = (self.shell.clone(), self.shell.clone());
        root.track_focus(&self.focus)
            .capture_key_down(move |event, window, cx| {
                down.update(cx, |shell, cx| shell.key_going_down(event, window, cx));
            })
            .on_key_down(move |event, window, cx| {
                up.update(cx, |shell, cx| shell.key_coming_up(event, window, cx));
            })
            .child(self.host.clone())
    }
}

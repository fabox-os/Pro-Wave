//! The main window as Logic lays it out: control bar across the top, inspector on the left, the
//! Tracks area, and under it the Mixer or an editor. Empty: a new project with one audio track.

mod control_bar;
mod editor;
mod inspector;
mod layout;
mod mixer;
mod parts;
mod strip;
mod tracks;

use gpui::{div, Context, IntoElement, ParentElement, Render, Styled, Window};
use prowave_ui_kit::{dp, Metrics, Theme, FONT_FAMILY};

pub use layout::Layout;

/// What the bottom pane shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Mixer,
    Editor,
}

/// The main window's view.
pub struct Shell {
    pane: Pane,
}

impl Shell {
    pub fn new(pane: Pane) -> Self {
        Self { pane }
    }
}

/// What every part of the shell draws with.
#[derive(Clone, Copy)]
struct Look {
    theme: Theme,
    m: Metrics,
    layout: Layout,
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, m) = (*cx.global::<Theme>(), *cx.global::<Metrics>());
        let point = f32::from(window.rem_size()) / 16.0;
        let viewport = window.viewport_size();
        let layout = Layout::new(
            f32::from(viewport.width) / point,
            f32::from(viewport.height) / point,
            &m,
        );
        let look = Look { theme, m, layout };
        let pane = match self.pane {
            Pane::Mixer => mixer::mixer(&look),
            Pane::Editor => editor::editor(&look),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.split)
            .font_family(FONT_FAMILY)
            .text_size(dp(m.text))
            .line_height(dp(m.text * 1.3))
            .text_color(theme.text)
            .child(control_bar::control_bar(&look, self.pane))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .children(layout.inspector.then(|| inspector::inspector(&look)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(tracks::tracks(&look))
                            .child(pane),
                    ),
            )
    }
}

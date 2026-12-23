//! The main window as Logic lays it out: control bar across the top, inspector on the left, the
//! Tracks area, and under it the Mixer or an editor. A new project with one audio track, whose
//! controls work on the shell's own [`Demo`] state until the session is connected.

mod control_bar;
mod demo;
mod editor;
mod inspector;
mod layout;
mod mixer;
mod parts;
mod strip;
mod texts;
mod tracks;

use std::time::Duration;

use gpui::{
    div, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Task, Window,
};
use prowave_ui_kit::{dp, Button, Edit, Metrics, Theme, FONT_FAMILY};

pub use demo::{Channel, Demo, Insert, Param, Step, AUDIO, EFFECTS, MASTER, STEREO_OUT};
pub use layout::Layout;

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
}

impl Shell {
    pub fn new(pane: Pane, cx: &mut Context<Self>) -> Self {
        Self {
            demo: Demo::new(pane),
            focus: cx.focus_handle(),
            ticking: None,
        }
    }

    /// The shell in a window, with the keyboard focus.
    pub fn open(pane: Pane, window: &mut Window, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let shell = Self::new(pane, cx);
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
        let inspector = layout.inspector && self.demo.inspector;
        let look = Look {
            theme,
            m,
            // Without the inspector the Tracks area has its room.
            layout: Layout {
                main_w: if inspector {
                    layout.main_w
                } else {
                    f32::from(viewport.width) / point
                },
                inspector,
                ..layout
            },
            demo: &self.demo,
            shell: cx.entity(),
        };
        let pane = match self.demo.pane {
            Pane::Mixer => mixer::mixer(&look),
            Pane::Editor => editor::editor(&look),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .on_key_down(|event, window, cx| {
                let key = &event.keystroke;
                if key.key == "tab" && !key.modifiers.control && !key.modifiers.platform {
                    cx.stop_propagation();
                    if key.modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                }
            })
            .bg(theme.split)
            .font_family(FONT_FAMILY)
            .text_size(dp(m.text))
            .line_height(dp(m.text * 1.3))
            .text_color(theme.text)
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
                            .child(pane),
                    ),
            )
    }
}

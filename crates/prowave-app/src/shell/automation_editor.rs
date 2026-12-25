//! The Automation editor (the channel strip's automation menu, Track > Show Automation): the
//! lanes of one track in a window of its own, one at a time. A click adds a point, a drag moves
//! it, a double or right click removes it; a diamond bends a stretch. The editing is the
//! studio's.

mod paint;

use gpui::{
    canvas, div, Bounds, Context, DispatchPhase, Div, Entity, Hitbox, HitboxBehavior,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Point, Styled, Window,
};
use prowave_document::i18n::{tr, trf};
use prowave_document::model::{AutoMode, AutoTarget};
use prowave_studio::automation::{lane_label, set_mode, AutoEditor};
use prowave_studio::automation_editor::{self as editor, Plot};
use prowave_studio::native_popup::Item;
use prowave_ui_kit::{dp, Anchoring, Button, MenuButton, MenuSpec, Target, Theme};

use super::canvas::Canvas;
use super::choices::{self, say};
use super::parts::spacer;
use super::{Look, Shell};

/// The height of the drawing area, as in the egui app.
pub(super) const CANVAS_H: f32 = 190.0;
/// How far the pointer goes before a press becomes a drag.
const DRAG_FROM: f32 = 3.0;

/// A press on the drawing area until its release.
struct Press {
    /// In the drawing area's points.
    from: (f32, f32),
    moved: bool,
    clicks: usize,
    shift: bool,
}

/// What the editor keeps between frames besides the view state.
#[derive(Default)]
pub(super) struct State {
    press: Option<Press>,
    /// Where the pointer is over the drawing area.
    hover: Option<(f32, f32)>,
}

/// Which of the editor's lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum List {
    Mode,
    Parameter,
}

/// The track whose lanes the editor shows.
fn track(shell: &Shell) -> Option<usize> {
    let ti = shell.session.ui.mixer.auto_editor.track?;
    (ti < shell.session.project.tracks.len()).then_some(ti)
}

/// Where the drawing area of `width` points puts beats and values.
fn plot(ed: &AutoEditor, target: AutoTarget, width: f32) -> Plot {
    Plot {
        left: 0.0,
        top: 0.0,
        width: width.max(1.0),
        height: CANVAS_H,
        from: ed.from,
        span: ed.span.max(1.0),
        target,
    }
}

impl Shell {
    /// Closes the editor of a track that is gone and ends a drag whose window was closed.
    pub(super) fn follow_automation_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let gone = self.session.ui.mixer.auto_editor.track.is_some() && track(self).is_none();
        if gone {
            self.session.ui.mixer.auto_editor.close();
        }
        if let Some(ti) = track(self) {
            // As in the egui app: a parameter that is gone leaves the fader's lane shown.
            let t = &mut self.session.project.tracks[ti];
            t.auto.shown = editor::shown_target(t);
            let ed = &mut self.session.ui.mixer.auto_editor;
            ed.open_range(&self.session.project);
            return;
        }
        let ed = &mut self.session.ui.mixer.auto_editor;
        ed.drag = None;
        self.editor.hover = None;
        if self.editor.press.take().is_some() {
            self.drag_dropped(window, cx);
        }
    }

    fn open_editor_list(
        &mut self,
        list: List,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ti) = track(self) else {
            return;
        };
        let t = &self.session.project.tracks[ti];
        let shown = editor::shown_target(t);
        let (items, chosen): (Vec<Item<Listed>>, usize) = match list {
            List::Mode => (
                AutoMode::ALL
                    .iter()
                    .map(|&m| Item::Action {
                        text: tr(m.label()).to_string(),
                        enabled: true,
                        checked: m == t.auto.mode,
                        action: Listed::Mode(m),
                    })
                    .collect(),
                AutoMode::ALL
                    .iter()
                    .position(|&m| m == t.auto.mode)
                    .unwrap_or(0),
            ),
            List::Parameter => {
                let targets = editor::targets(t);
                let chosen = targets.iter().position(|&x| x == shown).unwrap_or(0);
                let items = targets
                    .into_iter()
                    .map(|x| Item::Action {
                        text: editor::target_text(t, x),
                        enabled: true,
                        checked: x == shown,
                        action: Listed::Target(x),
                    })
                    .collect();
                (items, chosen)
            }
        };
        let menu = choices::studio_menu(items);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Over(target, chosen));
        self.show(
            spec,
            move |shell, id, window, cx| {
                let Some(ti) = track(shell) else {
                    return;
                };
                let p = &mut shell.session.project;
                let beat = p.position_beats;
                match menu.action(id) {
                    Some(Listed::Mode(mode)) => set_mode(&mut p.tracks[ti], mode, beat),
                    Some(Listed::Target(x)) => p.tracks[ti].auto.shown = x,
                    None => return,
                }
                shell.acted(window, cx);
            },
            window,
            cx,
        );
    }

    fn editor_down(
        &mut self,
        event: &MouseDownEvent,
        at: (f32, f32),
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ti) = track(self) else {
            return;
        };
        let target = editor::shown_target(&self.session.project.tracks[ti]);
        match event.button {
            MouseButton::Left => {
                self.editor.press = Some(Press {
                    from: at,
                    moved: false,
                    clicks: event.click_count,
                    shift: event.modifiers.shift,
                });
                self.driver.dragging = true;
                self.tick(window, cx);
            }
            MouseButton::Right => {
                let plot = plot(&self.session.ui.mixer.auto_editor, target, width);
                plot.remove(&mut self.session.project, ti, at);
                self.acted(window, cx);
            }
            _ => {}
        }
    }

    fn editor_moved(
        &mut self,
        at: (f32, f32),
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(ti), Some(mut press)) = (track(self), self.editor.press.take()) else {
            return;
        };
        let target = editor::shown_target(&self.session.project.tracks[ti]);
        let plot = plot(&self.session.ui.mixer.auto_editor, target, width);
        let first = !press.moved && (at.0 - press.from.0).hypot(at.1 - press.from.1) >= DRAG_FROM;
        press.moved |= first;
        let (p, ed) = (
            &mut self.session.project,
            &mut self.session.ui.mixer.auto_editor,
        );
        if first {
            // What was grabbed is under where the button went down.
            ed.drag = plot.press(p, ti, press.from, press.shift);
        }
        if let Some(drag) = ed.drag.filter(|_| press.moved) {
            plot.drag(p, ti, drag, at);
        }
        self.editor.press = Some(press);
        self.editor.hover = Some(at);
        self.tick(window, cx);
    }

    fn editor_up(
        &mut self,
        at: (f32, f32),
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(press) = self.editor.press.take() else {
            return;
        };
        if let Some(ti) = track(self) {
            let target = editor::shown_target(&self.session.project.tracks[ti]);
            let plot = plot(&self.session.ui.mixer.auto_editor, target, width);
            let p = &mut self.session.project;
            if !press.moved {
                plot.click(p, ti, at);
                if press.clicks >= 2 {
                    plot.remove(p, ti, at);
                }
            }
            p.tracks[ti].auto.prune();
        }
        self.session.ui.mixer.auto_editor.drag = None;
        self.driver.dragging = false;
        self.acted(window, cx);
    }

    fn editor_pointer_at(&mut self, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        if self.editor.hover != at {
            self.editor.hover = at;
            cx.notify();
        }
    }
}

/// What the lists of the editor put into the track.
#[derive(Clone, Copy)]
enum Listed {
    Mode(AutoMode),
    Target(AutoTarget),
}

pub(super) fn content(look: &Look) -> Div {
    let body = div().flex().flex_col().gap(dp(6.0)).p(dp(8.0));
    let p = look.project();
    let Some(ti) = look.view().mixer.auto_editor.track else {
        return body;
    };
    let Some(t) = p.tracks.get(ti) else {
        return body;
    };
    let target = editor::shown_target(t);
    let list = |id: &'static str, label: &'static str, which: List, value: String, width: f32| {
        let shell = look.shell.clone();
        MenuButton::pop_up(id, value)
            .width(width)
            .label(say(label))
            .on_open(move |target, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.open_editor_list(which, target, window, cx);
                });
            })
    };
    let step =
        |id: &'static str, text: &'static str, label: &'static str, run: fn(&mut AutoEditor)| {
            let button = Button::new(id).text(text).label(say(label)).width(24.0);
            let zooms = matches!(id, "auto-zoom-in" | "auto-zoom-out");
            let button = if zooms {
                button.tooltip(say(label))
            } else {
                button
            };
            button.on_click(look.act(move |s| run(&mut s.ui.mixer.auto_editor)))
        };
    let clear = Button::new("auto-clear")
        .text(tr("Clear Lane"))
        .width(84.0)
        .on_click(look.act(move |s| {
            if let Some(t) = s.project.tracks.get_mut(ti) {
                editor::clear_lane(t, target);
            }
        }));
    let bar = div()
        .flex()
        .items_center()
        .gap(dp(4.0))
        .child(say("Mode"))
        .child(list(
            "auto-mode",
            "Mode",
            List::Mode,
            tr(t.auto.mode.label()).to_string(),
            72.0,
        ))
        .child(say("Parameter"))
        .child(list(
            "auto-parameter",
            "Parameter",
            List::Parameter,
            lane_label(t, target),
            170.0,
        ))
        .child(spacer())
        .child(step("auto-zoom-out", "−", "Zoom Out", AutoEditor::zoom_out))
        .child(step("auto-zoom-in", "+", "Zoom In", AutoEditor::zoom_in))
        .child(step("auto-back", "◀", "Back", AutoEditor::back))
        .child(step("auto-forward", "▶", "Forward", AutoEditor::forward))
        .child(clear);
    let count = t.auto.lane(target).len();
    body.child(bar).child(drawing(look)).child(
        div()
            .flex()
            .gap(dp(8.0))
            .child(
                div()
                    .debug_selector(|| "auto-count".to_string())
                    .child(trf("{} points", &[&count])),
            )
            .child(
                div()
                    .text_color(look.theme.text_dim)
                    .child(say("Shift-drag a diamond for two curve handles")),
            ),
    )
}

/// The drawing area of the lane shown, and its mouse.
fn drawing(look: &Look) -> Div {
    let shell = look.shell.clone();
    let picture = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds: Bounds<Pixels>, hitbox, window, cx| {
            let theme = *cx.global::<Theme>();
            let point = f32::from(window.rem_size()) / 16.0;
            let width = f32::from(bounds.size.width) / point;
            shell.update(cx, |shell, cx| {
                let mut c = Canvas::new(window, cx, bounds.origin);
                paint::lane(shell, &mut c, theme, width);
            });
            listen(&shell, hitbox, bounds.origin, width, window);
        },
    )
    .absolute()
    .size_full();
    div()
        .debug_selector(|| "auto-canvas".to_string())
        .relative()
        .flex_shrink_0()
        .h(dp(CANVAS_H))
        .overflow_hidden()
        .rounded(dp(3.0))
        .child(picture.into_any_element())
}

fn local(at: Point<Pixels>, origin: Point<Pixels>, window: &Window) -> (f32, f32) {
    let point = f32::from(window.rem_size()) / 16.0;
    (
        f32::from(at.x - origin.x) / point,
        f32::from(at.y - origin.y) / point,
    )
}

fn listen(
    shell: &Entity<Shell>,
    hitbox: Hitbox,
    origin: Point<Pixels>,
    width: f32,
    window: &mut Window,
) {
    let entity = shell.clone();
    let pressed = hitbox.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !pressed.is_hovered(window) {
            return;
        }
        let at = local(event.position, origin, window);
        window.prevent_default();
        entity.update(cx, |shell, cx| {
            shell.editor_down(event, at, width, window, cx)
        });
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let at = local(event.position, origin, window);
        let over = hitbox.is_hovered(window);
        entity.update(cx, |shell, cx| {
            if shell.editor.press.is_none() {
                shell.editor_pointer_at(over.then_some(at), cx);
            } else if event.pressed_button == Some(MouseButton::Left) {
                shell.editor_moved(at, width, window, cx);
            } else {
                shell.editor_up(at, width, window, cx);
            }
        });
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
            return;
        }
        if entity.read(cx).editor.press.is_some() {
            let at = local(event.position, origin, window);
            entity.update(cx, |shell, cx| shell.editor_up(at, width, window, cx));
        }
    });
}

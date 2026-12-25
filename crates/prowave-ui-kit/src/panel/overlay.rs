//! Panels drawn over the window that opened them.

use gpui::{
    anchored, canvas, div, point, px, App, Context, CursorStyle, DispatchPhase, Entity,
    InteractiveElement, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement,
    Pixels, Point, Render, Role, StatefulInteractiveElement, Styled, Window,
};

use super::window::tab;
use super::{Boxed, Build, Held, PanelEvent, Panels, Shown};
use crate::words::word;
use crate::{dp, icon, DpStyled, Icon, Metrics, Theme, FONT_FAMILY};

/// Height of a box's title bar, in points.
const TITLE_H: f32 = 22.0;
/// How far a new box is from the one before, in points.
const CASCADE: f32 = 24.0;

/// Builds the view of the box of the opening `serial` and gives it the focus.
pub(super) fn fill(
    panels: Entity<Panels>,
    serial: u64,
    build: Build,
    window: &mut Window,
    cx: &mut App,
) {
    let focus = panels.update(cx, |panels, _| {
        panels.by_serial(serial).and_then(|p| match &p.shown {
            Shown::Box(boxed) => Some(boxed.focus.clone()),
            Shown::Window(_) => None,
        })
    });
    let Some(focus) = focus else { return };
    // Before the view is built, so that it can take the focus for one of its fields.
    window.focus(&focus, cx);
    let view = build(window, cx);
    panels.update(cx, |panels, cx| {
        if let Some(Shown::Box(boxed)) = panels.by_serial(serial).map(|p| &mut p.shown) {
            boxed.view = Some(view);
        }
        cx.notify();
    });
}

impl Panels {
    fn boxed(&mut self, serial: u64) -> Option<&mut Boxed> {
        match &mut self.by_serial(serial)?.shown {
            Shown::Box(boxed) => Some(boxed),
            Shown::Window(_) => None,
        }
    }

    fn front(&mut self, serial: u64, cx: &mut Context<Self>) {
        if let Some(at) = self.open.iter().position(|p| p.serial == serial) {
            if at + 1 != self.open.len() {
                let panel = self.open.remove(at);
                self.open.push(panel);
                cx.notify();
            }
        }
    }

    fn take_hold(&mut self, serial: u64, resize: bool, from: Point<Pixels>) {
        let Some(boxed) = self.boxed(serial) else {
            return;
        };
        let was = if resize {
            boxed.size
        } else {
            boxed.at.unwrap_or_default()
        };
        self.held = Some(Held {
            serial,
            resize,
            from,
            was,
        });
    }

    fn drag_box(&mut self, to: Point<Pixels>, scale: f32, cx: &mut Context<Self>) {
        let Some(held) = self.held else { return };
        let by = to - held.from;
        let (dx, dy) = (f32::from(by.x) / scale, f32::from(by.y) / scale);
        let now = (held.was.0 + dx, held.was.1 + dy);
        let Some(panel) = self.by_serial(held.serial) else {
            return;
        };
        let min = panel.spec.min_size;
        if let Shown::Box(boxed) = &mut panel.shown {
            if held.resize {
                boxed.size = (now.0.max(min.0), now.1.max(min.1));
            } else {
                // Its title bar stays where it can be taken hold of.
                boxed.at = Some((now.0.max(40.0 - boxed.size.0), now.1.max(0.0)));
            }
            cx.notify();
        }
    }

    /// The close button of a box.
    fn dismiss(&mut self, serial: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.by_serial(serial) else {
            return;
        };
        let id = panel.spec.id.clone();
        self.close(&id, window, cx);
        cx.emit(PanelEvent::Closed(id));
    }
}

impl Render for Panels {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, m) = (*cx.global::<Theme>(), *cx.global::<Metrics>());
        let scale = f32::from(window.rem_size()) / 16.0;
        let viewport = window.viewport_size();
        let (width, height) = (
            f32::from(viewport.width) / scale,
            f32::from(viewport.height) / scale,
        );
        let mut layer = div().absolute().top_0().left_0().size_0();
        let mut index = 0.0;
        for panel in &mut self.open {
            let Shown::Box(boxed) = &mut panel.shown else {
                continue;
            };
            let size = boxed.size;
            let (x, y) = *boxed.at.get_or_insert_with(|| {
                let x = ((width - size.0) / 2.0).max(0.0) + CASCADE * index;
                let y = ((height - size.1 - TITLE_H) / 2.0).max(0.0) + CASCADE * index;
                (x.floor(), y.floor())
            });
            index += 1.0;
            let serial = panel.serial;
            let id = panel.spec.id.clone();
            let title = div()
                .id(("panel-title", serial))
                .debug_selector({
                    let id = id.clone();
                    move || format!("panel:{id}:title")
                })
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(dp(6.0))
                .px(dp(6.0))
                .h(dp(TITLE_H))
                .bg(theme.inspector_head)
                .border_b_dp(1.0)
                .border_color(theme.split)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |panels, event: &gpui::MouseDownEvent, window, _| {
                        window.prevent_default();
                        panels.take_hold(serial, false, event.position);
                    }),
                )
                .child(
                    div()
                        .id(("panel-close", serial))
                        .debug_selector({
                            let id = id.clone();
                            move || format!("panel:{id}:close")
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(dp(14.0))
                        .rounded(dp(7.0))
                        .bg(theme.button)
                        .role(Role::Button)
                        .aria_label(word("Close"))
                        .hover(move |style| style.bg(theme.record))
                        .child(icon(Icon::Close, 9.0, theme.text))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|_, _, window, cx| {
                                window.prevent_default();
                                cx.stop_propagation();
                            }),
                        )
                        .on_click(cx.listener(move |panels, _, window, cx| {
                            panels.dismiss(serial, window, cx);
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_center()
                        .child(panel.spec.title.clone()),
                );
            let grip = panel.spec.resizable.then(|| {
                div()
                    .id(("panel-grip", serial))
                    .debug_selector({
                        let id = id.clone();
                        move || format!("panel:{id}:resize")
                    })
                    .absolute()
                    .right_0()
                    .bottom_0()
                    .size(dp(12.0))
                    .cursor(CursorStyle::ResizeUpLeftDownRight)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |panels, event: &gpui::MouseDownEvent, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            panels.take_hold(serial, true, event.position);
                        }),
                    )
            });
            let frame = div()
                .id(("panel", serial))
                .debug_selector({
                    let id = id.clone();
                    move || format!("panel:{id}")
                })
                .flex()
                .flex_col()
                .w(dp(size.0))
                .h(dp(size.1 + TITLE_H))
                .overflow_hidden()
                .rounded(dp(m.radius + 2.0))
                .border_dp(1.0)
                .border_color(theme.menu_line)
                .bg(theme.mixer_bg)
                .shadow_lg()
                .occlude()
                .font_family(FONT_FAMILY)
                .text_size(dp(m.text))
                .line_height(dp(m.text * 1.3))
                .text_color(theme.text)
                .role(Role::Dialog)
                .aria_label(panel.spec.title.clone())
                .track_focus(&boxed.focus)
                .on_key_down(tab)
                .capture_any_mouse_down(cx.listener(move |panels, _, _, cx| {
                    panels.front(serial, cx);
                }))
                .child(title)
                .child(div().flex_1().min_h_0().children(boxed.view.clone()))
                .children(grip);
            // Its own stacking place, so that what is under it takes no pointer.
            layer = layer.child(
                anchored()
                    .position(point(px(x * scale), px(y * scale)))
                    .child(frame),
            );
        }
        if self.held.is_some() {
            let panels = cx.entity();
            layer = layer.child(
                canvas(
                    |_, _, _| (),
                    move |_, (), window, _| {
                        let moved = panels.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                            if phase != DispatchPhase::Capture {
                                return;
                            }
                            moved.update(cx, |panels, cx| {
                                if event.pressed_button == Some(MouseButton::Left) {
                                    panels.drag_box(event.position, scale, cx);
                                } else {
                                    panels.held = None;
                                }
                            });
                        });
                        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture {
                                panels.update(cx, |panels, cx| {
                                    panels.held = None;
                                    cx.notify();
                                });
                            }
                        });
                    },
                )
                .absolute()
                .size_0(),
            );
        }
        layer
    }
}

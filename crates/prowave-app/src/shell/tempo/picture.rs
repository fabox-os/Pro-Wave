//! The picture: the waveform, the beats over it with the bar numbers, the tempo curve under
//! it and the selection; and the pointer on them.

use std::time::Duration;

use gpui::{
    div, Bounds, Context, Div, InteractiveElement, MouseButton, ParentElement, Pixels, Styled,
    Window,
};
use prowave_studio::smart_tempo::audio_of;
use prowave_studio::smart_tempo_canvas::{self as studio, Click, Layout, CURVE_H, WAVE_H};
use prowave_studio::smart_tempo_editor::actions;
use prowave_ui_kit::{dp, scrollbar_at, ScrollAxis, Theme};

use super::super::canvas::{alpha, Area, Canvas, WHITE};
use super::super::Look;
use super::name_of;
use crate::shell::editors::{self, Mouse, On, Part, Press, Surface};
use crate::shell::Shell;

/// How long the file or the tracks in the picture are, in seconds.
fn secs(session: &prowave_studio::session::Session) -> Option<f64> {
    let e = &session.ui.tracks.tempo_editor;
    if e.multitrack {
        return Some(actions::strength_secs(&e.multi.strength));
    }
    let (t, r, _) = e.target.clone()?;
    let a = audio_of(&session.project, t, r)?;
    Some(a.file.duration_secs().max(1e-3))
}

/// The picture scrolled by `offset` points of its `width`. The dock and the window share the
/// editor, and so where it is scrolled.
fn lay(width: f32, offset: f32, secs: f64) -> Layout {
    Layout {
        left: -offset,
        top: 0.0,
        width,
        secs,
    }
}

impl Shell {
    /// The picture of `surface` as it is laid out, and the width seen.
    fn tempo_laid(&mut self, surface: Surface) -> Option<(Layout, f32)> {
        let canvas = self.editors.canvas(Part::Tempo, surface)?;
        let secs = secs(&self.session)?;
        let e = &mut self.session.ui.tracks.tempo_editor;
        let (width, offset) = e.view.fit(e.zoom, canvas.width, secs);
        Some((lay(width, offset, secs), canvas.width))
    }

    pub(in crate::shell) fn tempo_mouse(
        &mut self,
        surface: Surface,
        mouse: Mouse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match mouse {
            Mouse::Down {
                at, button, clicks, ..
            } => {
                if !matches!(button, MouseButton::Left | MouseButton::Right) {
                    return;
                }
                let press = Press {
                    part: Part::Tempo,
                    surface,
                    button,
                    origin: at,
                    last: at,
                    moved: false,
                    clicks,
                    on: On::Nothing,
                };
                if self.begin_press(press) {
                    cx.notify();
                }
            }
            Mouse::Move { at, pressed, .. } => {
                let started = self.editors.press.is_some_and(|p| p.moved);
                let held = self.move_press(Part::Tempo, surface, at, pressed, window, cx);
                let Some(press) = held.filter(|p| p.moved) else {
                    return;
                };
                let Some((layout, _)) = self.tempo_laid(surface) else {
                    return;
                };
                let e = &mut self.session.ui.tracks.tempo_editor;
                let multitrack = e.multitrack;
                let beats = if multitrack {
                    &mut e.multi.beats
                } else {
                    &mut e.found
                };
                if !started {
                    self.driver.dragging = true;
                    studio::drag_start(beats, &mut e.view, &layout, press.origin.0);
                }
                studio::drag_to(beats, &e.view, &layout, at.0);
                cx.notify();
            }
            Mouse::Up { at, button } => {
                let Some(press) = self.end_press(Part::Tempo, surface, button) else {
                    return;
                };
                self.driver.dragging = false;
                if let Some((layout, _)) = self.tempo_laid(surface) {
                    let num = usize::from(self.session.project.sig.0.max(1));
                    let e = &mut self.session.ui.tracks.tempo_editor;
                    let beats = if e.multitrack {
                        &mut e.multi.beats
                    } else {
                        &mut e.found
                    };
                    if !press.moved {
                        let click = Click {
                            secondary: button == MouseButton::Right,
                            double: button == MouseButton::Left && press.clicks >= 2,
                        };
                        studio::click(beats, &mut e.view, &layout, at.0, click, num);
                    }
                    e.view.drag = None;
                }
                self.acted(window, cx);
            }
            Mouse::Wheel { by, .. } => {
                let Some((layout, shown)) = self.tempo_laid(surface) else {
                    return;
                };
                let by = if by.0.abs() > 0.0 { by.0 } else { by.1 };
                let most = (layout.width - shown).max(0.0);
                let to = (-layout.left - by).clamp(0.0, most);
                let view = &mut self.session.ui.tracks.tempo_editor.view;
                view.scrolled(to, layout.width, layout.secs);
                cx.notify();
            }
        }
    }

    fn paint_tempo(&mut self, area: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let t = *cx.global::<Theme>();
        let point = f32::from(window.rem_size()) / 16.0;
        let size = (
            f32::from(area.size.width) / point,
            f32::from(area.size.height) / point,
        );
        let Some(secs) = secs(&self.session) else {
            return;
        };
        let e = &mut self.session.ui.tracks.tempo_editor;
        let (width, offset) = e.view.fit(e.zoom, size.0, secs);
        let layout = lay(width, offset, secs);
        let num = usize::from(self.session.project.sig.0.max(1));
        let e = &self.session.ui.tracks.tempo_editor;
        let mut canvas = Canvas::new(window, cx, area.origin);
        let c = &mut canvas;
        c.round(
            Area::new(0.0, 0.0, size.0, WAVE_H + CURVE_H),
            4.0,
            t.tempo_ground,
        );
        let (from, to) = (
            0.0f32.max(layout.left),
            size.0.min(layout.left + layout.width),
        );
        let mid = WAVE_H / 2.0;
        let h = WAVE_H * 0.45;
        let column = |c: &mut Canvas, picture: &dyn Fn(f32) -> Option<(f32, f32)>| {
            let mut x = from.floor();
            while x < to {
                let at = ((x - layout.left) / layout.width).max(0.0);
                if let Some((lo, hi)) = picture(at) {
                    let (top, bottom) = (mid - hi * h, mid - lo * h);
                    c.rect(
                        Area::new(x, top, 1.0, (bottom - top).max(1.0)),
                        t.tempo_wave,
                    );
                }
                x += 1.0;
            }
        };
        let beats = if e.multitrack {
            column(c, &actions::strength_picture(&e.multi.strength));
            &e.multi.beats
        } else {
            let peaks = e
                .target
                .as_ref()
                .and_then(|&(ti, ri, _)| audio_of(&self.session.project, ti, ri)?.peaks.get());
            let picture = |x: f32| {
                let peaks = peaks?;
                peaks.get((x * peaks.len() as f32) as usize).copied()
            };
            column(c, &picture);
            &e.found
        };
        for mark in layout.marks(beats, num, from, to) {
            let bar = mark.bar.is_some();
            let color = if bar {
                t.tempo_downbeat
            } else if !mark.upbeat {
                alpha(WHITE, 0.27)
            } else {
                alpha(WHITE, 0.12)
            };
            let w = if bar { 1.5 } else { 1.0 };
            c.rect(Area::new(mark.x - w / 2.0, 0.0, w, WAVE_H), color);
            if let Some(number) = mark.bar {
                c.text(mark.x + 3.0, 8.0, 10.0, color, &number.to_string());
            }
        }
        // The tempo curve, in a band under the waveform.
        if let Some(curve) = layout.curve(beats, from, to) {
            c.clip(Area::new(0.0, WAVE_H, size.0, CURVE_H), |c| {
                c.line(&curve.points, 1.5, t.tempo_curve);
            });
            let text = format!("{:.0}–{:.0} BPM", curve.low, curve.high);
            c.text(from + 4.0, WAVE_H + 8.0, 9.5, t.tempo_curve, &text);
        }
        if let Some((a, b)) = e.view.selection {
            let x = layout.x(a);
            let span = Area::new(x, 0.0, layout.x(b) - x, WAVE_H + CURVE_H);
            c.rect(span, alpha(WHITE, 0.18));
        }
        let waiting = !e.multitrack && e.waiting || e.multi.job.is_some();
        if waiting {
            self.schedule(Duration::from_millis(100), window, cx);
        }
    }
}

/// The picture with its scrollbar.
pub(super) fn area(look: &Look, surface: Surface) -> Div {
    let selector = name_of(surface, "picture");
    let canvas = editors::surface(
        look,
        Part::Tempo,
        surface,
        move |shell, area, window, cx| {
            shell.paint_tempo(area, window, cx);
        },
    );
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .child(
            div()
                .h(dp(WAVE_H + CURVE_H))
                .w_full()
                .overflow_hidden()
                .debug_selector(move || selector.to_string())
                .child(canvas),
        )
        .children(scrollbar(look, surface))
}

/// The scrollbar, when the picture is zoomed past what is seen.
fn scrollbar(look: &Look, surface: Surface) -> Option<Div> {
    let canvas = look.editors.canvas(Part::Tempo, surface)?;
    let secs = secs(look.session)?;
    let e = &look.view().tracks.tempo_editor;
    let mut view = e.view.clone();
    let (width, offset) = view.fit(e.zoom, canvas.width, secs);
    let most = width - canvas.width;
    if most <= 0.5 {
        return None;
    }
    let shell = look.shell.clone();
    let bar = scrollbar_at(
        name_of(surface, "scroll"),
        ScrollAxis::Horizontal,
        (canvas.width, most, offset.min(most)),
        move |to, _, cx| {
            shell.update(cx, |shell, cx| {
                let view = &mut shell.session.ui.tracks.tempo_editor.view;
                view.scrolled(to, width, secs);
                cx.notify();
            });
        },
    );
    Some(div().w_full().h(dp(look.m.scrollbar_w)).child(bar))
}

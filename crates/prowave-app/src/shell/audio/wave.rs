//! The waveform: its bar ruler, the trim edges, transient and Flex markers, the selection and
//! the anchor; and the pointer on them.

use std::time::Duration;

use gpui::{
    div, Bounds, Context, CursorStyle, Div, InteractiveElement, MouseButton, ParentElement, Pixels,
    Styled, Window,
};
use prowave_studio::audio_editor::{file_ops, View};
use prowave_studio::audio_editor_wave::{
    self as studio, bars, column, fit, Click, Wave, MIN_LENGTH, RULER_H,
};
use prowave_studio::flex_edit;
use prowave_ui_kit::{dp, scrollbar_at, ScrollAxis, Theme};

use super::super::canvas::{alpha, Area, Canvas, BLACK, WHITE};
use super::super::Look;
use super::{name_of, shown};
use crate::shell::editors::{self, Mouse, On, Part, Press, Surface};
use crate::shell::Shell;

/// The waveform of the region as it is laid out in a canvas, and its transients.
struct Laid {
    at: (usize, usize),
    view: Wave,
    list: Vec<(f64, f64)>,
    /// How far the file can be scrolled.
    most: f32,
}

/// Where the waveform of `total` seconds is in a canvas `width` by `height`.
fn lay(zoom: f32, scroll: f32, width: f32, height: f32, total: f64, bar: f32) -> (Wave, f32) {
    let (wide, pps) = fit(zoom, width, total);
    let most = (wide - width).max(0.0);
    let bottom = if most > 0.5 { height - bar } else { height };
    let view = Wave {
        left: -scroll.clamp(0.0, most),
        top: 0.0,
        bottom,
        width: wide,
        pps,
    };
    (view, most)
}

fn place(surface: Surface) -> usize {
    usize::from(surface == Surface::Window)
}

impl Shell {
    fn wave(&mut self, surface: Surface, (width, height): (f32, f32), bar: f32) -> Option<Laid> {
        let waker = self.waker();
        let scroll = self.editors.wave_scroll[place(surface)];
        let (p, s) = (&self.session.project, &mut self.session.ui);
        let at = shown(p, s, surface)?.ok()?;
        let total = flex_edit::audio_of(p, at.0, at.1)?
            .file
            .duration_secs()
            .max(MIN_LENGTH);
        let (view, most) = lay(s.audio_editor.zoom, scroll, width, height, total, bar);
        let list = if studio::shows_transients(s) {
            studio::transients(s, &waker, p, at)
        } else {
            Vec::new()
        };
        Some(Laid {
            at,
            view,
            list,
            most,
        })
    }

    fn laid_now(&mut self, surface: Surface, cx: &mut Context<Self>) -> Option<Laid> {
        let canvas = self.editors.canvas(Part::Wave, surface)?;
        let bar = cx.global::<prowave_ui_kit::Metrics>().scrollbar_w;
        self.wave(surface, (canvas.width, canvas.height), bar)
    }

    pub(in crate::shell) fn wave_mouse(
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
                    part: Part::Wave,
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
            Mouse::Move {
                at,
                pressed,
                hovered,
                ..
            } => {
                let started = self.editors.press.is_some_and(|p| p.moved);
                let held = self.move_press(Part::Wave, surface, at, pressed, window, cx);
                let Some(press) = held else {
                    self.wave_cursor(surface, hovered.then_some(at), cx);
                    return;
                };
                if !press.moved {
                    return;
                }
                let Some(laid) = self.laid_now(surface, cx) else {
                    return;
                };
                let (p, s) = (&mut self.session.project, &mut self.session.ui);
                if !started {
                    self.driver.dragging = true;
                    s.audio_editor.drag = None;
                    studio::drag_start(p, s, laid.at, &laid.view, &laid.list, press.origin);
                }
                studio::drag_to(p, s, laid.at, &laid.view, &laid.list, at.0);
                self.tick(window, cx);
            }
            Mouse::Up { at, button } => {
                let Some(press) = self.end_press(Part::Wave, surface, button) else {
                    return;
                };
                if press.moved {
                    studio::drag_end(&mut self.session.ui);
                } else if let Some(laid) = self.laid_now(surface, cx) {
                    let click = Click {
                        secondary: button == MouseButton::Right,
                        double: button == MouseButton::Left && press.clicks >= 2,
                    };
                    let (p, s) = (&mut self.session.project, &mut self.session.ui);
                    studio::click(p, s, laid.at, &laid.view, &laid.list, at, click);
                }
                self.driver.dragging = false;
                self.acted(window, cx);
            }
            Mouse::Wheel { by, .. } => {
                let Some(laid) = self.laid_now(surface, cx) else {
                    return;
                };
                let by = if by.0.abs() > 0.0 { by.0 } else { by.1 };
                let to = -laid.view.left - by;
                self.editors.wave_scroll[place(surface)] = to.clamp(0.0, laid.most);
                cx.notify();
            }
        }
    }

    /// The pointer is over a handle of the waveform: its shape says it can be dragged.
    fn wave_cursor(&mut self, surface: Surface, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        let over = at.and_then(|at| {
            let laid = self.laid_now(surface, cx)?;
            let (p, s) = (&self.session.project, &self.session.ui);
            studio::hit(p, s, laid.at, &laid.view, &laid.list, at)
        });
        let now = over.map(|_| (Part::Wave, surface, CursorStyle::ResizeLeftRight));
        let mine = self
            .editors
            .cursor
            .is_some_and(|c| (c.0, c.1) == (Part::Wave, surface));
        if now.is_some() != mine {
            self.editors.cursor = now;
            cx.notify();
        }
    }

    fn paint_wave(
        &mut self,
        surface: Surface,
        area: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let t = *cx.global::<Theme>();
        let bar = cx.global::<prowave_ui_kit::Metrics>().scrollbar_w;
        let point = f32::from(window.rem_size()) / 16.0;
        let size = (
            f32::from(area.size.width) / point,
            f32::from(area.size.height) / point,
        );
        let Some(laid) = self.wave(surface, size, bar) else {
            return;
        };
        self.editors.wave_scroll[place(surface)] = -laid.view.left;
        let (p, s) = (&self.session.project, &self.session.ui);
        let (ti, ri) = laid.at;
        let Some(a) = flex_edit::audio_of(p, ti, ri) else {
            return;
        };
        let view = &laid.view;
        let mut canvas = Canvas::new(window, cx, area.origin);
        let c = &mut canvas;
        let file = Area::new(view.left, 0.0, view.width, view.bottom);
        let seen = file.intersect(&Area::new(0.0, 0.0, size.0, size.1));
        let (from, to) = (seen.x, seen.right());
        let wave = Area::new(seen.x, RULER_H, seen.w, view.bottom - RULER_H);
        c.rect(Area::new(0.0, 0.0, size.0, size.1), t.toolbar);
        c.rect(wave, t.audio_bg);
        c.rect(Area::new(seen.x, 0.0, seen.w, RULER_H), t.audio_ruler);

        // The ruler: bars (and beats when there is room) of the song under the file.
        for line in bars(p, laid.at, view, from, to) {
            c.rect(Area::new(line.x, 0.0, 1.0, view.bottom), alpha(WHITE, 0.16));
            let number = line.number.to_string();
            c.text(line.x + 3.0, RULER_H / 2.0, 10.0, t.text_dim, &number);
            for x in line.beats {
                c.rect(Area::new(x, wave.y, 1.0, wave.h), t.audio_grid);
            }
        }

        // The waveform, as loud as the region gain makes it.
        let loading = a.peaks.get().is_none_or(Vec::is_empty);
        if let Some(peaks) = a.peaks.get().filter(|x| !x.is_empty()) {
            let gain = 10f32.powf(p.tracks[ti].regions[ri].params.gain_db / 20.0);
            let half = wave.h / 2.0 - 2.0;
            let mid = wave.y + wave.h / 2.0;
            let mut x = from.floor();
            while x < to {
                let (min, max) = column(peaks, view, x);
                let top = mid - (max * gain).min(1.0) * half;
                let bottom = mid - (min * gain).max(-1.0) * half + 1.0;
                c.rect(Area::new(x, top, 1.0, bottom - top), t.audio_wave);
                x += 1.0;
            }
        }

        // What the region does not play is dimmed; its edges can be dragged.
        let (start, len) = a.part();
        let sr = f64::from(a.file.sample_rate.max(1));
        let (play_from, play_to) = (view.x(start as f64 / sr), view.x((start + len) as f64 / sr));
        let left = Area::new(file.x, wave.y, play_from - file.x, wave.h);
        let right = Area::new(play_to, wave.y, file.right() - play_to, wave.h);
        for dim in [left, right] {
            if dim.w > 0.5 {
                c.rect(dim, alpha(BLACK, 0.6));
            }
        }
        for x in [play_from, play_to - 2.0] {
            c.rect(Area::new(x, wave.y, 2.0, wave.h), t.score_duration);
        }

        for &(_, at) in &laid.list {
            let x = view.x(at);
            if x >= from && x <= to {
                c.rect(Area::new(x, wave.y, 1.0, wave.h), alpha(WHITE, 0.43));
            }
        }
        let flex_view = s.audio_editor.view == View::FlexTime;
        if let Some(f) = a.flex.as_ref().filter(|_| flex_view) {
            let orange = t.tempo_downbeat;
            for m in &f.markers {
                let x = view.x(m.dst);
                if x < from - 5.0 || x > to + 5.0 {
                    continue;
                }
                c.rect(Area::new(x - 0.75, wave.y, 1.5, wave.h), orange);
                let tip = [(x - 5.0, wave.y), (x + 5.0, wave.y), (x, wave.y + 7.0)];
                c.polygon(&tip, orange);
            }
        }
        if let Some((a_from, a_to)) = s.audio_editor.selection_of(a) {
            let x = view.x(a_from);
            let w = (view.x(a_to) - x).max(1.0);
            c.rect(Area::new(x, wave.y, w, wave.h), alpha(WHITE, 0.18));
        }
        let x = view.x(file_ops::anchor(p, laid.at));
        let foot = view.bottom;
        c.polygon(
            &[(x, foot - 9.0), (x + 6.0, foot), (x - 6.0, foot)],
            t.tempo_downbeat,
        );
        if loading {
            self.schedule(Duration::from_millis(100), window, cx);
        }
    }
}

/// The waveform with its scrollbar.
pub(super) fn area(look: &Look, surface: Surface, at: (usize, usize)) -> Div {
    let selector = name_of(surface, "wave");
    let canvas = editors::surface(look, Part::Wave, surface, move |shell, area, window, cx| {
        shell.paint_wave(surface, area, window, cx);
    });
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .debug_selector(move || selector.to_string())
        .child(canvas)
        .children(scrollbar(look, surface, at))
}

/// The scrollbar, when the whole file is wider than what is seen.
fn scrollbar(look: &Look, surface: Surface, (t, r): (usize, usize)) -> Option<Div> {
    let canvas = look.editors.canvas(Part::Wave, surface)?;
    let total = flex_edit::audio_of(look.project(), t, r)?
        .file
        .duration_secs()
        .max(MIN_LENGTH);
    let zoom = look.view().audio_editor.zoom;
    let at = look.editors.wave_scroll[place(surface)];
    let (_, most) = lay(zoom, at, canvas.width, canvas.height, total, 0.0);
    if most <= 0.5 {
        return None;
    }
    let shell = look.shell.clone();
    let bar = scrollbar_at(
        name_of(surface, "scroll"),
        ScrollAxis::Horizontal,
        (canvas.width, most, at.min(most)),
        move |to, _, cx| {
            shell.update(cx, |shell, cx| {
                shell.editors.wave_scroll[place(surface)] = to;
                cx.notify();
            });
        },
    );
    Some(
        div()
            .absolute()
            .left_0()
            .bottom_0()
            .w_full()
            .h(dp(look.m.scrollbar_w))
            .child(bar),
    )
}

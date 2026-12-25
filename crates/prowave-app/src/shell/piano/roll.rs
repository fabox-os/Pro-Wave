//! The roll's element: the canvas with the keys, the ruler, the grid and the lane, and over it
//! the scrollbars.

use gpui::{
    canvas, div, Context, Div, HitboxBehavior, InteractiveElement, IntoElement, ParentElement,
    Pixels, Styled,
};
use prowave_studio::piano_roll::content::{self, Shown};
use prowave_ui_kit::{dp, scrollbar_at, ScrollAxis, Theme};

use super::super::canvas::Canvas;
use super::super::Look;
use super::{areas_of, on_surface, open, paint, pointer, shown, view_of, Surface};
use crate::shell::Shell;

/// The roll of `surface` with its scrollbars.
pub(super) fn area(look: &Look, surface: Surface) -> Div {
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .debug_selector(move || match surface {
            Surface::Dock => "piano-roll".to_string(),
            Surface::Window => "piano-roll-window".to_string(),
        })
        .child(roll(look, surface))
        .children(bars(look, surface).into_iter().flatten())
}

/// The painted part, which also hears the pointer.
fn roll(look: &Look, surface: Surface) -> impl IntoElement {
    let view = look.piano.view(surface);
    let (bounds, point) = (view.bounds.clone(), view.point.clone());
    let (resized, shell) = (look.shell.clone(), look.shell.clone());
    let m = look.m;
    canvas(
        move |area, window, cx| {
            point.set(f32::from(window.rem_size()) / 16.0);
            // The view follows its size: centring and fitting need it.
            if bounds.replace(area) != area {
                let shell = resized.clone();
                cx.defer(move |cx| {
                    shell.update(cx, |shell, cx| {
                        shell.prepare_piano(cx);
                        cx.notify();
                    });
                });
            }
            window.insert_hitbox(area, HitboxBehavior::Normal)
        },
        move |area, hitbox, window, cx| {
            let theme = *cx.global::<Theme>();
            shell.update(cx, |shell, cx| {
                let point = f32::from(window.rem_size()) / 16.0;
                let areas = areas_of(area, point, &m);
                let mut canvas = Canvas::new(window, cx, area.origin);
                paint::roll(&mut canvas, shell, surface, &areas, theme);
                let cursor = shell.roll_cursor(surface);
                window.set_cursor_style(cursor, &hitbox);
            });
            pointer::listen(&shell, surface, hitbox, area.origin, window);
        },
    )
    .size_full()
}

/// The two scrollbars, over their places in the roll.
fn bars(look: &Look, surface: Surface) -> Option<[Div; 2]> {
    let view = look.piano.view(surface);
    if !open(look.view(), surface) || view.bounds.get().size.width <= Pixels::ZERO {
        return None;
    }
    let Shown::Notes(t, r) = shown(look.project(), look.view(), surface) else {
        return None;
    };
    let areas = areas_of(view.bounds.get(), view.point.get(), &look.m);
    let v = view_of(look.view(), surface);
    let len = content::Region::new(look.project(), (t, r)).len_beats;
    let (w, h) = v.content(areas.grid.w, len);
    let bar = |id: &'static str, axis, at: prowave_studio::piano_roll::Area, values| {
        let shell = look.shell.clone();
        let scroll = scrollbar_at(id, axis, values, move |to, _, cx| {
            shell.update(cx, |shell, cx| {
                shell.piano_scroll(surface, axis, to, cx);
            });
        });
        div()
            .absolute()
            .left(dp(at.x))
            .top(dp(at.y))
            .w(dp(at.w))
            .h(dp(at.h))
            .child(scroll)
    };
    let horizontal = (areas.grid.w, (w - areas.grid.w).max(0.0), v.scroll_x);
    let vertical = (areas.grid.h, (h - areas.grid.h).max(0.0), v.scroll_y);
    let (h_id, v_id) = match surface {
        Surface::Dock => ("piano-h", "piano-v"),
        Surface::Window => ("piano-window-h", "piano-window-v"),
    };
    Some([
        bar(h_id, ScrollAxis::Horizontal, areas.hbar, horizontal),
        bar(v_id, ScrollAxis::Vertical, areas.vbar, vertical),
    ])
}

impl Shell {
    fn piano_scroll(
        &mut self,
        surface: Surface,
        axis: ScrollAxis,
        to: f32,
        cx: &mut Context<Self>,
    ) {
        on_surface(&mut self.session.ui, surface, |s| match axis {
            ScrollAxis::Horizontal => s.piano.scroll_x = to,
            ScrollAxis::Vertical => s.piano.scroll_y = to,
        });
        cx.notify();
    }
}

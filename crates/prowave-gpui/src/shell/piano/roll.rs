//! The roll's element: a view of its own, cached, holding the canvas with the keys, the ruler,
//! the grid and the lane, and over it the playhead and the scrollbars, which move without it.

use std::cell::Cell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use gpui::{
    canvas, div, AnyView, Bounds, Context, Div, HitboxBehavior, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, StyleRefinement, Styled, WeakEntity, Window,
};
use prowave_studio::piano_lane::LaneParam;
use prowave_studio::piano_roll::content::{self, Shown};
use prowave_studio::piano_roll::{Geo, Tool};
use prowave_studio::session::Session;
use prowave_studio::tracks_area::Snap;
use prowave_ui_kit::{dp, scrollbar_at, Metrics, ScrollAxis, Theme};

use super::super::canvas::{Area, Canvas};
use super::super::Look;
use super::{areas_of, on_surface, open, paint, pointer, shown, view_of, Surface};
use crate::shell::Shell;

/// The roll of one editor. It draws from the shell's session when told to.
pub(in crate::shell) struct RollView {
    shell: WeakEntity<Shell>,
    surface: Surface,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    point: Rc<Cell<f32>>,
}

impl RollView {
    pub(super) fn new(
        shell: WeakEntity<Shell>,
        surface: Surface,
        bounds: Rc<Cell<Bounds<Pixels>>>,
        point: Rc<Cell<f32>>,
    ) -> Self {
        Self {
            shell,
            surface,
            bounds,
            point,
        }
    }
}

impl Render for RollView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let shell = self.shell.clone();
        let (surface, bounds, point) = (self.surface, self.bounds.clone(), self.point.clone());
        let resized = shell.clone();
        canvas(
            move |area, window, cx| {
                point.set(f32::from(window.rem_size()) / 16.0);
                // The view follows its size: centring and fitting need it.
                if bounds.replace(area) != area {
                    let shell = resized.clone();
                    cx.defer(move |cx| {
                        // The shell may be gone.
                        let _ = shell.update(cx, |shell, cx| {
                            shell.prepare_piano(cx);
                            shell.redraw_piano(cx);
                            cx.notify();
                        });
                    });
                }
                window.insert_hitbox(area, HitboxBehavior::Normal)
            },
            move |area, hitbox, window, cx| {
                let Some(shell) = shell.upgrade() else {
                    return;
                };
                let theme = *cx.global::<Theme>();
                let m = *cx.global::<Metrics>();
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
}

/// What the roll shows, to tell whether a tick of the clock changed it.
#[derive(PartialEq)]
pub(super) struct Fingerprint {
    song_rev: u64,
    shown: Shown,
    scroll: (f32, f32),
    zoom: (f32, f32),
    chosen: u64,
    held: Option<u8>,
    tool: Tool,
    lane: LaneParam,
    snap: Snap,
    region_fx: (bool, bool, prowave_studio::piano_color::NoteColor),
}

impl Fingerprint {
    pub(super) fn of(session: &Session, surface: Surface) -> Self {
        let (p, s) = (&session.project, &session.ui);
        let v = view_of(s, surface);
        let mut chosen = std::collections::hash_map::DefaultHasher::new();
        s.piano.selected.hash(&mut chosen);
        Self {
            song_rev: p.song_rev,
            shown: shown(p, s, surface),
            scroll: (v.scroll_x, v.scroll_y),
            zoom: (v.beat_px, v.key_h),
            chosen: chosen.finish(),
            held: v.held,
            tool: v.tool,
            lane: v.lane.param,
            snap: s.tracks.snap,
            region_fx: (v.extras.show_fx, v.extras.show_handles, v.extras.color),
        }
    }
}

/// The roll of `surface`: the cached view with the playhead, the scrollbars and the velocity
/// written by the pointer over it.
pub(super) fn area(look: &Look, surface: Surface) -> Div {
    let roll = look
        .piano
        .view(surface)
        .roll
        .clone()
        .map(|roll| AnyView::from(roll).cached(StyleRefinement::default().size_full()));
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
        .children(roll)
        .child(playhead(look, surface))
        .children(bars(look, surface).into_iter().flatten())
}

/// The playhead's line over the grid and its head in the ruler.
fn playhead(look: &Look, surface: Surface) -> impl IntoElement {
    let shell = look.shell.clone();
    let m = look.m;
    canvas(
        |_, _, _| (),
        move |area, (), window, cx| {
            shell.update(cx, |shell, cx| {
                let (p, s) = (&shell.session.project, &shell.session.ui);
                let Shown::Notes(t, r) = shown(p, s, surface) else {
                    return;
                };
                let info = content::Region::new(p, (t, r));
                let point = f32::from(window.rem_size()) / 16.0;
                let areas = areas_of(area, point, &m);
                let geo = Geo::new(areas.grid, view_of(s, surface), 1.0);
                let x = geo.x_of(info.position as f32);
                if x < areas.grid.x || x > areas.grid.right() {
                    return;
                }
                let theme = *cx.global::<Theme>();
                // The colour of the Tracks area's playhead, red while recording.
                let color = if p.recording {
                    theme.record
                } else {
                    theme.playhead
                };
                let mut canvas = Canvas::new(window, cx, area.origin);
                let grid = areas.grid;
                canvas.rect(Area::new(x, grid.y, 1.0, grid.h), color);
                let top = areas.ruler.y + 2.0;
                let arrow = [(x - 5.0, top), (x + 5.0, top), (x, top + 8.0)];
                canvas.polygon(&arrow, color);
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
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
        self.redraw_piano(cx);
        cx.notify();
    }
}

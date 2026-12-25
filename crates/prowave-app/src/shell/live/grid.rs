//! The grid: a button for each scene over its column, a row for each track with its name and
//! stop button, and the cells, painted on one canvas that the pointer works on by place.

use gpui::{
    canvas, div, App, Context, Div, ExternalPaths, InteractiveElement, ParentElement, Pixels,
    Point, Styled, Window,
};
use prowave_document::i18n::{tr, trf};
use prowave_studio::live::cells;
use prowave_studio::live::look::{self, Look as Loop};
use prowave_ui_kit::{dp, scroll_area, Button, Icon, Pad, PadEvent, ScrollAxes, Theme};

use super::{stop_button, Look, Shell};
use crate::shell::browse::BrowserDrag;
use crate::shell::canvas::{alpha, colour, Area, Canvas, BLACK, WHITE};

const NAME_W: f32 = 128.0;
const CELL_W: f32 = 92.0;
const CELL_H: f32 = 40.0;
const HEAD_H: f32 = 22.0;
const GAP: f32 = 3.0;

fn cell_w(wide: bool) -> f32 {
    if wide {
        CELL_W * 2.0
    } else {
        CELL_W
    }
}

/// How wide the grid is with `scenes` columns.
pub(super) fn width(scenes: u8, wide: bool) -> f32 {
    NAME_W + f32::from(scenes) * (cell_w(wide) + GAP) + 2.0 * GAP
}

fn area(track: usize, scene: u8, w: f32) -> Area {
    let (x, y) = (f32::from(scene) * (w + GAP), track as f32 * (CELL_H + GAP));
    Area::new(x, y, w, CELL_H)
}

/// The cell at `(x, y)` points from the top left of the first one; `None` between cells and
/// past them.
fn cell_at((x, y): (f32, f32), tracks: usize, scenes: u8, w: f32) -> Option<(usize, u8)> {
    if x < 0.0 || y < 0.0 {
        return None;
    }
    let (track, scene) = ((y / (CELL_H + GAP)) as usize, (x / (w + GAP)) as usize);
    let scene = u8::try_from(scene).ok()?;
    (track < tracks && scene < scenes && area(track, scene, w).contains(x, y))
        .then_some((track, scene))
}

impl Shell {
    fn cell_in_grid(&self, at: (f32, f32)) -> Option<(usize, u8)> {
        let p = &self.session.project;
        let w = cell_w(self.session.ui.live.wide);
        cell_at(at, p.tracks.len(), cells::scenes(p), w)
    }

    /// The cell under a window position.
    pub(super) fn cell_under(&self, at: Point<Pixels>, window: &Window) -> Option<(usize, u8)> {
        let point = f32::from(window.rem_size()) / 16.0;
        let origin = self.tracks.live.cells.get().origin;
        let local = (
            f32::from(at.x - origin.x) / point,
            f32::from(at.y - origin.y) / point,
        );
        self.cell_in_grid(local)
    }

    fn grid_pointer(&mut self, event: PadEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            PadEvent::Down { at, .. } => {
                if let Some((track, scene)) = self.cell_in_grid(at) {
                    let (p, s) = (&mut self.session.project, &mut self.session.ui);
                    s.live.press(p, track, scene);
                    self.tick(window, cx);
                }
            }
            PadEvent::Up { .. } => {
                let (p, s) = (&self.session.project, &mut self.session.ui);
                s.live.release(p);
                self.acted(window, cx);
            }
            PadEvent::Secondary { at } => {
                if let Some(cell) = self.cell_in_grid(at) {
                    self.cell_menu(cell, window.mouse_position(), window, cx);
                }
            }
            PadEvent::Drag { .. } => {}
        }
    }
}

/// One cell with a loop in it.
fn filled(c: &mut Canvas, theme: Theme, at: Area, found: &Loop, blink: bool) {
    let face = found.color.map_or(theme.button_on, colour);
    let dim = if found.playing { 0.85 } else { 0.55 };
    c.round(at, 3.0, alpha(face, dim));
    c.clip(at, |c| {
        c.text(at.x + 5.0, at.y + 11.0, 11.0, WHITE, found.name);
        let mode = tr(found.mode.label());
        c.text(
            at.x + 5.0,
            at.bottom() - 11.0,
            10.0,
            alpha(WHITE, 0.6),
            mode,
        );
        if let Some(done) = found.progress {
            c.rect(Area::new(at.x, at.bottom() - 3.0, at.w * done, 3.0), WHITE);
        }
    });
    // A queued cell blinks until it takes over.
    let (width, edge) = if found.queued && blink {
        (2.0, gpui::rgb(0xffd040))
    } else if found.playing {
        (2.0, gpui::rgb(0x60e060))
    } else {
        (1.0, alpha(BLACK, 0.47))
    };
    c.outline(at, 3.0, width, edge);
}

fn paint(c: &mut Canvas, shell: &Shell, theme: Theme, seconds: f64) {
    let (p, s) = (&shell.session.project, &shell.session.ui);
    let w = cell_w(s.live.wide);
    let scenes = cells::scenes(p);
    let seen = c.seen();
    let blink = look::blink_on(seconds);
    for track in 0..p.tracks.len() {
        for scene in 0..scenes {
            let at = area(track, scene, w);
            if at.intersect(&seen).empty() {
                continue;
            }
            match look::look(p, &s.live, track, scene) {
                Some(found) => filled(c, theme, at, &found, blink),
                None => c.round(at, 3.0, theme.grid),
            }
            if scene == s.live.focus && track == p.selected_track {
                c.outline(at, 3.0, 1.5, WHITE);
            }
        }
    }
}

/// The cells: the painted canvas, the pointer's surface and the drops.
fn surface(look: &Look, width: f32, height: f32) -> Div {
    let shell = look.shell.clone();
    let seen = look.tracks.live.cells.clone();
    let painted = canvas(
        move |bounds, _, _| seen.set(bounds),
        move |bounds, (), window: &mut Window, cx: &mut App| {
            let theme = *cx.global::<Theme>();
            shell.update(cx, |shell, cx| {
                let seconds = shell.seconds(cx);
                paint(
                    &mut Canvas::new(window, cx, bounds.origin),
                    shell,
                    theme,
                    seconds,
                );
            });
        },
    )
    .size_full();
    let shell = look.shell.clone();
    let pad = Pad::new("live-cells").on_event(move |&event, window, cx| {
        shell.update(cx, |shell, cx| shell.grid_pointer(event, window, cx));
    });
    let (dragged, dropped) = (look.shell.clone(), look.shell.clone());
    div()
        .relative()
        .flex_shrink_0()
        .w(dp(width))
        .h(dp(height))
        .on_drop(move |drag: &BrowserDrag, window, cx| {
            cx.stop_propagation();
            dragged.update(cx, |shell, cx| shell.drop_on_cell(drag, window, cx));
        })
        .on_drop(move |paths: &ExternalPaths, window, cx| {
            cx.stop_propagation();
            dropped.update(cx, |shell, cx| shell.drop_files(paths.paths(), window, cx));
        })
        .child(painted)
        .child(pad)
}

/// The button over a column, which starts the scene.
fn scene_button(look: &Look, scene: u8, w: f32) -> Button {
    Button::new(("live-scene", usize::from(scene)))
        .icon(Icon::Play, 8.0)
        .text(trf("Scene {}", &[&(u32::from(scene) + 1)]))
        .width(w)
        .height(HEAD_H)
        .on(scene == look.view().live.focus)
        .on_click(look.act(move |s| {
            s.ui.live.focus = scene;
            s.ui.live.start_scene(&mut s.project, scene);
        }))
}

/// A track's name and its stop button.
fn name(look: &Look, track: usize) -> Div {
    let t = &look.project().tracks[track];
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(4.0))
        .w(dp(NAME_W))
        .h(dp(CELL_H))
        .pr(dp(2.0))
        .rounded(dp(3.0))
        .overflow_hidden()
        .bg(look.theme.header)
        .child(
            div()
                .flex_shrink_0()
                .w(dp(4.0))
                .h_full()
                .bg(colour(t.color)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(dp(12.0))
                .child(t.name.clone()),
        )
        .child(stop_button(look, track))
}

pub(super) fn grid(look: &Look, cx: &App) -> Div {
    let p = look.project();
    let wide = look.view().live.wide;
    let w = cell_w(wide);
    let scenes = cells::scenes(p);
    // Without a gap after the last column and row.
    let across = (f32::from(scenes) * (w + GAP) - GAP).max(0.0);
    let down = (p.tracks.len() as f32 * (CELL_H + GAP) - GAP).max(0.0);
    let head = div()
        .flex()
        .flex_shrink_0()
        .gap(dp(GAP))
        .child(div().flex_shrink_0().w(dp(NAME_W)))
        .children((0..scenes).map(|scene| scene_button(look, scene, w)));
    let names = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(GAP))
        .children((0..p.tracks.len()).map(|track| name(look, track)));
    let rows = div()
        .flex()
        .flex_shrink_0()
        .items_start()
        .gap(dp(GAP))
        .child(names)
        .child(surface(look, across, down));
    let hint = div()
        .text_color(look.theme.text_dim)
        .child(tr("Right-click a cell to add a loop.").to_string());
    let content = div()
        .flex()
        .flex_col()
        .gap(dp(GAP))
        .p(dp(GAP))
        .w(dp(width(scenes, wide)))
        .child(head)
        .child(rows)
        .child(hint);
    div().flex_1().min_h_0().child(scroll_area(
        "live-grid",
        &look.tracks.live.scroll,
        ScrollAxes::Both,
        content,
        cx,
    ))
}

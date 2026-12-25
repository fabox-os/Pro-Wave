//! The ruler over the lanes: bar, beat and division numbers, the selected region's stretch, the
//! cycle and punch ranges, the marker flags and the playhead, with what a press on each does.

use gpui::{
    canvas, div, Context, DispatchPhase, Entity, HitboxBehavior, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Rgba, SharedString,
    Styled, TextRun, Window,
};
use prowave_studio::punch::{self, Part};
use prowave_studio::ruler_marks::{ruler_marks, MarkLevel, BAR_FONT, BEAT_FONT, DIVISION_FONT};
use prowave_studio::whirlpool::{self, Grab};
use prowave_ui_kit::{Theme, FONT_FAMILY};

use super::geometry::Geo;
use super::pointer::DRAG_FROM;
use crate::shell::canvas::{alpha, colour, Area, Canvas, WHITE};
use crate::shell::Shell;

/// Half the width of the playhead head's grab zone.
const PLAYHEAD_GRAB: f32 = 8.0;
/// Height of a marker flag.
const FLAG_H: f32 = 13.0;

/// A drag on the ruler.
#[derive(Clone, Copy)]
pub(in crate::shell) enum RulerDrag {
    /// The playhead follows the pointer: by its head, or from a press below the cycle area.
    Locate,
    /// The cycle area: what the drag holds, where it began and whether it went anywhere.
    Cycle {
        grab: Grab,
        from: f32,
        moved: bool,
    },
    Punch {
        part: Part,
        last: f64,
    },
}

/// The sizes of the ruler's two bands.
#[derive(Clone, Copy)]
struct Bands {
    ruler: f32,
    markers: f32,
}

/// Where each marker's flag is, in the song's points: its left edge and width.
fn flags(c: &mut Canvas, shell: &Shell, geo: &Geo) -> Vec<(f32, f32, usize)> {
    let p = &shell.session.project;
    let mut out = Vec::new();
    for (i, m) in p.markers.iter().enumerate() {
        let x = geo.x_of(m.beat);
        // Up to the next marker at most, so that flags never cover one another.
        let next = p
            .markers
            .get(i + 1)
            .map_or(f32::INFINITY, |n| geo.x_of(n.beat));
        let width = (c.width_of(&m.name, 9.5) + 8.0)
            .min(next - x - 1.0)
            .max(3.0);
        out.push((x, width, i));
    }
    out
}

fn paint(c: &mut Canvas, shell: &Shell, theme: Theme, bands: Bands) {
    let geo = Geo::new(&shell.session);
    let p = &shell.session.project;
    let v = &shell.session.ui.tracks;
    let seen = c.seen();
    c.rect(Area::new(seen.x, 0.0, seen.w, bands.ruler), theme.ruler);
    c.rect(
        Area::new(seen.x, bands.ruler, seen.w, bands.markers),
        theme.marker_lane,
    );
    // The stretch of the ruler over the selected region turns gold, as in Logic.
    let selection = v
        .selected
        .and_then(|(t, r)| p.tracks.get(t)?.regions.get(r))
        .map(|r| (p.region_start_beats(r), p.region_end_beats(r)));
    if let Some((start, end)) = selection {
        let x = geo.x_of(start);
        c.rect(
            Area::new(x, 0.0, geo.x_of(end) - x, bands.ruler),
            theme.ruler_selection,
        );
    }
    if p.cycle {
        let x = geo.x_of(p.cycle_start);
        let width = geo.x_of(p.cycle_end) - x;
        c.round(
            Area::new(x, 2.0, width, bands.ruler - 3.0),
            2.0,
            theme.solo_on,
        );
    }
    marks(c, shell, theme, bands, &geo, selection);
    if let Some((start, end)) = punch::range(p) {
        let red = Rgba {
            r: 208.0 / 255.0,
            g: 58.0 / 255.0,
            b: 48.0 / 255.0,
            a: 1.0,
        };
        let (x, to) = (geo.x_of(start), geo.x_of(end));
        let lower = bands.ruler / 2.0;
        c.round(
            Area::new(x, lower + 1.0, to - x, lower - 2.0),
            1.0,
            alpha(red, 0.75),
        );
        for edge in [x, to] {
            c.rect(Area::new(edge - 0.75, lower, 1.5, lower), red);
        }
    }
    let playhead = geo.x_of(p.position_beats);
    let line = if p.recording {
        theme.record
    } else {
        theme.playhead
    };
    c.layer(|c| {
        if v.scroll_x <= playhead + PLAYHEAD_GRAB {
            c.rect(
                Area::new(playhead - 0.5, bands.ruler, 1.0, bands.markers),
                line,
            );
        }
    });
    if shell.session.ui.view.markers {
        let shown = flags(c, shell, &geo);
        c.layer(|c| {
            for &(x, width, i) in &shown {
                let flag = Area::new(
                    x,
                    bands.ruler + (bands.markers - FLAG_H) / 2.0,
                    width,
                    FLAG_H,
                );
                if flag.intersect(&seen).empty() {
                    continue;
                }
                let m = &p.markers[i];
                c.round(flag, 2.0, colour(m.color));
                c.clip(flag.intersect(&seen), |c| {
                    c.text(flag.x + 4.0, flag.y + flag.h / 2.0, 9.5, WHITE, &m.name);
                });
            }
        });
    }
    c.layer(|c| {
        // The head: a triangle pointing down at the line.
        let (x, y) = (playhead, bands.ruler);
        c.polygon(
            &[(x - 5.5, y - 8.0), (x + 5.5, y - 8.0), (x, y + 1.0)],
            line,
        );
    });
}

/// The numbers and their lines.
fn marks(
    c: &mut Canvas,
    shell: &Shell,
    theme: Theme,
    bands: Bands,
    geo: &Geo,
    selection: Option<(f64, f64)>,
) {
    let p = &shell.session.project;
    let seen = c.seen();
    let bars = p.bars_in(
        geo.beat_of(seen.x - 100.0),
        geo.beat_of(seen.right() + 100.0),
    );
    let system = c.window.text_system().clone();
    let point = c.point;
    let width = move |text: &str, size: f32| {
        let run = TextRun {
            len: text.len(),
            font: gpui::font(FONT_FAMILY),
            color: WHITE.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text = SharedString::from(text.to_string());
        let line = system.shape_line(text, gpui::px(size * point), &[run], None);
        f32::from(line.width) / point
    };
    let bottom = bands.ruler;
    for mark in ruler_marks(&bars, geo.ppb, &width) {
        let x = geo.x_of(mark.beat);
        if x < seen.x - 60.0 || x > seen.right() {
            continue;
        }
        let beat = mark.beat;
        let in_cycle = p.cycle && beat >= p.cycle_start && beat < p.cycle_end;
        let in_selection = selection.is_some_and(|(s0, s1)| beat >= s0 && beat < s1);
        let ink = if in_cycle {
            theme.solo_ink
        } else if in_selection {
            WHITE
        } else {
            theme.ruler_text
        };
        // (top of the line, line strength, font size, number strength)
        let (top, strength, font, text) = match (mark.level, mark.label.is_some()) {
            (MarkLevel::Bar, true) => (2.0, 0.7, BAR_FONT, 1.0),
            (MarkLevel::Bar, false) => (bottom - 6.0, 0.6, BAR_FONT, 1.0),
            (MarkLevel::Beat, true) => (bottom - 8.0, 0.5, BEAT_FONT, 0.75),
            (MarkLevel::Beat, false) => (bottom - 4.0, 0.45, BEAT_FONT, 0.75),
            (MarkLevel::Division, true) => (bottom - 5.0, 0.4, DIVISION_FONT, 0.55),
            (MarkLevel::Division, false) => (bottom - 2.5, 0.35, DIVISION_FONT, 0.55),
        };
        c.rect(Area::new(x, top, 1.0, bottom - top), alpha(ink, strength));
        if let Some(label) = mark.label {
            c.text(x + 3.0, bottom / 2.0 - 1.0, font, alpha(ink, text), &label);
        }
    }
}

/// The ruler and the marker lane, as wide as the lanes and scrolled with them.
pub(super) fn ruler(
    shell: Entity<Shell>,
    scrolled: f32,
    (ruler_h, marker_h): (f32, f32),
) -> impl IntoElement {
    let bands = Bands {
        ruler: ruler_h,
        markers: marker_h,
    };
    let picture = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            let theme = *cx.global::<Theme>();
            let point = f32::from(window.rem_size()) / 16.0;
            let origin = bounds.origin - gpui::point(gpui::px(scrolled * point), Pixels::ZERO);
            shell.update(cx, |shell, cx| {
                paint(&mut Canvas::new(window, cx, origin), shell, theme, bands);
            });
            listen(&shell, hitbox, origin, bands, window);
        },
    )
    .size_full();
    div().size_full().child(picture)
}

fn listen(
    shell: &Entity<Shell>,
    hitbox: gpui::Hitbox,
    origin: Point<Pixels>,
    bands: Bands,
    window: &mut Window,
) {
    let at = move |position: Point<Pixels>, window: &Window| {
        let point = f32::from(window.rem_size()) / 16.0;
        (
            f32::from(position.x - origin.x) / point,
            f32::from(position.y - origin.y) / point,
        )
    };
    let entity = shell.clone();
    let pressed = hitbox.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble
            || event.button != MouseButton::Left
            || !pressed.is_hovered(window)
        {
            return;
        }
        let point = at(event.position, window);
        entity.update(cx, |shell, cx| {
            shell.ruler_down(point, (bands.ruler, bands.markers), window, cx);
        });
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || entity.read(cx).tracks.ruler.is_none() {
            return;
        }
        let point = at(event.position, window);
        let held = event.pressed_button == Some(MouseButton::Left);
        entity.update(cx, |shell, cx| {
            if held {
                shell.ruler_moved(point.0, window, cx);
            } else {
                shell.ruler_up(window, cx);
            }
        });
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
            return;
        }
        if entity.read(cx).tracks.ruler.is_some() {
            entity.update(cx, |shell, cx| shell.ruler_up(window, cx));
        }
    });
}

impl Shell {
    fn ruler_down(
        &mut self,
        (x, y): (f32, f32),
        (ruler_h, _): (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let geo = Geo::new(&self.session);
        let grid = self.grid(&geo);
        let snap = |b: f64| grid.snap(b);
        let p = &mut self.session.project;
        let beat = geo.beat_of(x);
        let head = (x - geo.x_of(p.position_beats)).abs() <= PLAYHEAD_GRAB;
        let punched = punch::range(p).and_then(|(start, end)| {
            let (a, b) = (geo.x_of(start), geo.x_of(end));
            if (x - a).abs() <= punch::EDGE {
                Some(Part::In)
            } else if (x - b).abs() <= punch::EDGE {
                Some(Part::Out)
            } else {
                (x > a && x < b).then_some(Part::Move)
            }
        });
        let drag = if head && y < ruler_h {
            RulerDrag::Locate
        } else if y >= ruler_h {
            // A marker's flag takes the playhead to the marker.
            let marker = p
                .markers
                .iter()
                .rev()
                .find(|m| geo.x_of(m.beat) <= x)
                .filter(|m| self.session.ui.view.markers && x - geo.x_of(m.beat) <= 60.0)
                .map(|m| m.beat);
            p.position_beats = marker.unwrap_or(beat);
            RulerDrag::Locate
        } else if y < ruler_h / 2.0 {
            let (x0, x1) = (geo.x_of(p.cycle_start), geo.x_of(p.cycle_end));
            RulerDrag::Cycle {
                grab: whirlpool::grab_at(p, x, beat, x0, x1, &snap),
                from: x,
                moved: false,
            }
        } else if let Some(part) = punched {
            RulerDrag::Punch { part, last: beat }
        } else {
            p.position_beats = beat;
            RulerDrag::Locate
        };
        self.tracks.ruler = Some(drag);
        self.driver.dragging = true;
        self.tick(window, cx);
    }

    fn ruler_moved(&mut self, x: f32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.tracks.ruler else {
            return;
        };
        let geo = Geo::new(&self.session);
        let grid = self.grid(&geo);
        let snap = |b: f64| grid.snap(b);
        let beat = geo.beat_of(x);
        let p = &mut self.session.project;
        self.tracks.ruler = Some(match drag {
            RulerDrag::Locate => {
                p.position_beats = beat;
                drag
            }
            RulerDrag::Cycle { grab, from, moved } => {
                let moved = moved || (x - from).abs() >= DRAG_FROM;
                if moved {
                    whirlpool::apply_drag(p, grab, beat, &snap);
                }
                RulerDrag::Cycle { grab, from, moved }
            }
            RulerDrag::Punch { part, last } => {
                punch::drag(p, part, snap(beat), beat - last);
                RulerDrag::Punch { part, last: beat }
            }
        });
        self.tick(window, cx);
    }

    fn ruler_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A click in the cycle area turns Cycle on and off.
        if let Some(RulerDrag::Cycle { moved: false, .. }) = self.tracks.ruler.take() {
            let p = &mut self.session.project;
            p.cycle = !p.cycle;
        }
        self.driver.dragging = false;
        self.acted(window, cx);
    }
}

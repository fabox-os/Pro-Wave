//! Flex Pitch: Scale Quantize, the settings of the selected note and the notes on a pitch
//! grid; and the same grid in the Flex Editor window.

use gpui::{
    div, Bounds, Context, Div, InteractiveElement, MouseButton, ParentElement, Pixels, Rgba,
    SharedString, Styled, Window,
};
use prowave_document::i18n::{tr, trf};
use prowave_document::model::Project;
use prowave_engine::{DetectedNote, PitchShift};
use prowave_studio::crest::{self, Grid, NoteDrag, ROW_H};
use prowave_studio::flex_edit;
use prowave_studio::ViewState;
use prowave_ui_kit::{dp, scrollbar_at, ScrollAxis, Theme};

use super::super::canvas::{alpha, Area, Canvas, WHITE};
use super::super::Look;
use super::{name_of, shown};
use crate::shell::editors::{self, Mouse, On, Part, Press, Surface};
use crate::shell::Shell;

pub(super) type At = (usize, usize);

/// The name and selector of a control of the grid of `part` and `surface`.
fn grid_name(part: Part, surface: Surface, name: &str) -> SharedString {
    match part {
        Part::Flex => SharedString::from(format!("flex-{name}")),
        _ => name_of(surface, &format!("pitch-{name}")),
    }
}

/// Which of the kept scrolls the grid of `part` and `surface` has.
fn place(part: Part, surface: Surface) -> usize {
    match (part, surface) {
        (Part::Flex, _) => 2,
        (_, Surface::Window) => 1,
        _ => 0,
    }
}

/// The region the grid of `part` and `surface` shows.
fn region(p: &Project, s: &ViewState, part: Part, surface: Surface) -> Option<At> {
    match part {
        Part::Flex => crest::target(p, s).filter(|_| s.crest.open),
        _ => shown(p, s, surface)?.ok(),
    }
}

/// The notes heard in region `at`, or why there are none yet: `None` while they are being
/// found.
pub(super) fn notes(
    p: &Project,
    s: &ViewState,
    at: At,
) -> Result<Vec<DetectedNote>, Option<String>> {
    let Some(a) = flex_edit::audio_of(p, at.0, at.1) else {
        return Err(None);
    };
    match s.crest.notes_of(at, flex_edit::recording_path(a)) {
        Some(Ok(notes)) => Ok(crest::placed_notes(notes, a.flex.as_ref())),
        Some(Err(e)) => Err(Some(e.clone())),
        None => Err(None),
    }
}

/// The grid as it is laid out in a canvas.
struct Laid {
    at: At,
    notes: Vec<DetectedNote>,
    shifts: Vec<PitchShift>,
    grid: Grid,
    /// How far it is scrolled, and how far it can be.
    scroll: (f32, f32),
    most: (f32, f32),
}

impl Laid {
    /// The bar of note `i` in the canvas, at the pitch `m`.
    fn bar(&self, i: usize, m: f32) -> Area {
        let a = self.grid.note(&self.notes[i], m);
        Area::new(a.x - self.scroll.0, a.y - self.scroll.1, a.w, a.h)
    }

    fn now(&self, i: usize) -> f32 {
        crest::pitch_now(&self.shifts, &self.notes[i])
    }

    /// The note under `(x, y)`, the last drawn first.
    fn hit(&self, (x, y): (f32, f32)) -> Option<usize> {
        (0..self.notes.len())
            .rev()
            .find(|&i| self.bar(i, self.now(i)).contains(x, y))
    }
}

fn lay(
    p: &Project,
    s: &ViewState,
    (part, surface): (Part, Surface),
    (width, height): (f32, f32),
    scroll: (f32, f32),
) -> Option<Laid> {
    let at = region(p, s, part, surface)?;
    let notes = notes(p, s, at).ok().filter(|n| !n.is_empty())?;
    let a = flex_edit::audio_of(p, at.0, at.1)?;
    let shifts = a.flex.as_ref().map(|f| f.pitch.clone()).unwrap_or_default();
    let zoom = if part == Part::Flex {
        0.0
    } else {
        s.audio_editor.zoom
    };
    let end = notes.iter().map(|n| n.end).fold(1.0, f64::max);
    let wide = if zoom > 0.0 {
        ((end * f64::from(zoom)) as f32).clamp(width, 100_000.0)
    } else {
        width - 12.0
    };
    let grid = Grid::new(&notes, &shifts, wide);
    let most = ((wide - width).max(0.0), (grid.height() - height).max(0.0));
    let scroll = (scroll.0.clamp(0.0, most.0), scroll.1.clamp(0.0, most.1));
    Some(Laid {
        at,
        notes,
        shifts,
        grid,
        scroll,
        most,
    })
}

impl Shell {
    fn pitch_laid(&mut self, part: Part, surface: Surface) -> Option<Laid> {
        let canvas = self.editors.canvas(part, surface)?;
        let size = (canvas.width, canvas.height);
        let scroll = self.editors.pitch_scroll[place(part, surface)];
        let (p, s) = (&self.session.project, &self.session.ui);
        lay(p, s, (part, surface), size, scroll)
    }

    /// The window height, in points, of the point `y` points down a canvas.
    fn window_y(&self, part: Part, surface: Surface, y: f32) -> f32 {
        match self.editors.canvas(part, surface) {
            Some(c) => f32::from(c.origin.y) / c.point + y,
            None => y,
        }
    }

    pub(in crate::shell) fn pitch_mouse(
        &mut self,
        part: Part,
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
                let Some(laid) = self.pitch_laid(part, surface) else {
                    return;
                };
                let Some(i) = laid.hit(at) else {
                    return;
                };
                let press = Press {
                    part,
                    surface,
                    button,
                    origin: at,
                    last: at,
                    moved: false,
                    clicks,
                    on: On::Note(i),
                };
                if !self.begin_press(press) || button != MouseButton::Left {
                    return;
                }
                self.driver.dragging = true;
                // The drag is measured down the window: the bar above may grow with the
                // settings of the note.
                let y = self.window_y(part, surface, at.1);
                let s = &mut self.session.ui;
                if part == Part::Pitch {
                    s.audio_editor.selected_note = Some(i);
                }
                s.crest.put_drag(Some(NoteDrag {
                    id: i as u64,
                    y,
                    pitch: laid.now(i),
                }));
                self.tick(window, cx);
            }
            Mouse::Move {
                at,
                pressed,
                hovered,
                ..
            } => {
                let held = self.move_press(part, surface, at, pressed, window, cx);
                let Some(press) = held else {
                    self.pitch_hovered(part, surface, hovered.then_some(at), cx);
                    return;
                };
                let (On::Note(i), true, MouseButton::Left) = (press.on, press.moved, press.button)
                else {
                    return;
                };
                let y = self.window_y(part, surface, at.1);
                let Some(laid) = self.pitch_laid(part, surface) else {
                    return;
                };
                let Some(drag) = self.session.ui.crest.drag else {
                    return;
                };
                let Some(note) = laid.notes.get(i) else {
                    return;
                };
                let p = &mut self.session.project;
                if crest::apply(p, laid.at, note, drag.pitch_at(y) - note.pitch) {
                    p.song_rev += 1;
                    self.tick(window, cx);
                }
            }
            Mouse::Up { button, .. } => {
                let Some(press) = self.end_press(part, surface, button) else {
                    return;
                };
                self.session.ui.crest.put_drag(None);
                if let (On::Note(i), false) = (press.on, press.moved) {
                    self.note_clicked(part, surface, i, press);
                }
                self.driver.dragging = false;
                self.acted(window, cx);
            }
            Mouse::Wheel { by, shift, .. } => {
                let Some(laid) = self.pitch_laid(part, surface) else {
                    return;
                };
                let by = if shift && by.0 == 0.0 {
                    (by.1, 0.0)
                } else {
                    by
                };
                self.editors.pitch_scroll[place(part, surface)] = (
                    (laid.scroll.0 - by.0).clamp(0.0, laid.most.0),
                    (laid.scroll.1 - by.1).clamp(0.0, laid.most.1),
                );
                cx.notify();
            }
        }
    }

    /// A click on note `i` that moved nothing: a double-click puts it on the nearest note of
    /// the key, a right-click takes its change away.
    fn note_clicked(&mut self, part: Part, surface: Surface, i: usize, press: Press) {
        let Some(laid) = self.pitch_laid(part, surface) else {
            return;
        };
        let Some(note) = laid.notes.get(i) else {
            return;
        };
        let p = &mut self.session.project;
        let changed = match press.button {
            MouseButton::Right => crest::apply(p, laid.at, note, 0.0),
            MouseButton::Left if press.clicks >= 2 => {
                let fifths = prowave_studio::score::fifths(p.key);
                crest::snap(p, laid.at, note, laid.now(i), fifths)
            }
            _ => false,
        };
        if changed {
            p.song_rev += 1;
        }
    }

    /// The note under the pointer is lit.
    fn pitch_hovered(
        &mut self,
        part: Part,
        surface: Surface,
        at: Option<(f32, f32)>,
        cx: &mut Context<Self>,
    ) {
        let mine = self
            .editors
            .over
            .filter(|o| (o.0, o.1) == (part, surface))
            .map(|o| o.2);
        if at.is_none() && mine.is_none() {
            return;
        }
        let Some(laid) = self.pitch_laid(part, surface) else {
            return;
        };
        if at.and_then(|at| laid.hit(at)) != mine.and_then(|at| laid.hit(at)) {
            self.editors.over = at.map(|at| (part, surface, at));
            cx.notify();
        }
    }

    fn paint_pitch(
        &mut self,
        part: Part,
        surface: Surface,
        area: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let t = *cx.global::<Theme>();
        let point = f32::from(window.rem_size()) / 16.0;
        let size = (
            f32::from(area.size.width) / point,
            f32::from(area.size.height) / point,
        );
        let scroll = self.editors.pitch_scroll[place(part, surface)];
        let (p, s) = (&self.session.project, &self.session.ui);
        let Some(laid) = lay(p, s, (part, surface), size, scroll) else {
            return;
        };
        self.editors.pitch_scroll[place(part, surface)] = laid.scroll;
        let selected = (part == Part::Pitch)
            .then_some(s.audio_editor.selected_note)
            .flatten();
        let lit = self
            .editors
            .over
            .filter(|o| (o.0, o.1) == (part, surface))
            .and_then(|o| laid.hit(o.2));
        let mut canvas = Canvas::new(window, cx, area.origin);
        let c = &mut canvas;
        c.rect(Area::new(0.0, 0.0, size.0, size.1), t.pitch_row);
        let grid = &laid.grid;
        for m in grid.low..=grid.high {
            let y = grid.row_bottom(m) - laid.scroll.1;
            if y < 0.0 || y - ROW_H > size.1 {
                continue;
            }
            if grid.black(m) {
                c.rect(Area::new(0.0, y - ROW_H, size.0, ROW_H), t.pitch_row_black);
            }
            c.rect(Area::new(0.0, y - 1.0, size.0, 1.0), alpha(WHITE, 0.05));
            if m.rem_euclid(12) == 0 {
                let name = crest::note_name(m);
                c.text(3.0, y - ROW_H / 2.0, 10.0, t.text_dim, &name);
            }
        }
        for (i, n) in laid.notes.iter().enumerate() {
            let now = laid.now(i);
            let at = laid.bar(i, now);
            if at.right() < 0.0 || at.x > size.0 {
                continue;
            }
            if (now - n.pitch).abs() > 0.01 {
                // Where it was, as a faint outline.
                c.outline(laid.bar(i, n.pitch), 2.0, 1.0, alpha(WHITE, 0.24));
            }
            let shade = 0.8 + 0.5 * n.level.clamp(0.0, 1.0);
            let mut color = if selected == Some(i) {
                t.pitch_note_selected
            } else {
                scaled(t.pitch_note, shade)
            };
            if lit == Some(i) {
                color = scaled(color, 1.25);
            }
            c.round(at, 2.0, color);
            c.outline(at, 2.0, 1.0, alpha(t.pitch_note_selected, 0.7));
            if selected == Some(i) {
                c.outline(at.shrunk(-1.5, -1.5), 3.0, 1.5, WHITE);
            }
        }
    }
}

fn scaled(c: Rgba, by: f32) -> Rgba {
    Rgba {
        r: (c.r * by).min(1.0),
        g: (c.g * by).min(1.0),
        b: (c.b * by).min(1.0),
        a: c.a,
    }
}

/// The grid of `part` with its scrollbars, or why there is none.
pub(super) fn grid_area(look: &Look, part: Part, surface: Surface) -> Div {
    let (p, s) = (look.project(), look.view());
    let Some(at) = region(p, s, part, surface) else {
        return note_line(
            tr("Flex: this region has no recorded audio").to_string(),
            look,
        );
    };
    let found = match notes(p, s, at) {
        Ok(notes) => notes,
        Err(Some(e)) => return note_line(trf("Flex: {}", &[&e]), look),
        Err(None) => return note_line(tr("Flex: analysing…").to_string(), look),
    };
    if found.is_empty() {
        return note_line(tr("no notes with a clear pitch found").to_string(), look);
    }
    let selector = grid_name(part, surface, "grid");
    let canvas = editors::surface(look, part, surface, move |shell, area, window, cx| {
        shell.paint_pitch(part, surface, area, window, cx);
    });
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .debug_selector(move || selector.to_string())
                .child(canvas)
                .children(scrollbars(look, part, surface)),
        )
        .child(
            div()
                .flex_shrink_0()
                .px(dp(8.0))
                .py(dp(2.0))
                .child(trf("Notes: {}", &[&found.len()])),
        )
}

/// A line that stands where the grid would be.
fn note_line(text: String, look: &Look) -> Div {
    div()
        .debug_selector(|| "editor-message".to_string())
        .flex()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .text_color(look.theme.text_dim)
        .child(text)
}

fn scrollbars(look: &Look, part: Part, surface: Surface) -> Vec<Div> {
    let Some(canvas) = look.editors.canvas(part, surface) else {
        return Vec::new();
    };
    let size = (canvas.width, canvas.height);
    let scroll = look.editors.pitch_scroll[place(part, surface)];
    let (p, s) = (look.project(), look.view());
    let Some(laid) = lay(p, s, (part, surface), size, scroll) else {
        return Vec::new();
    };
    let thick = look.m.scrollbar_w;
    let mut out = Vec::new();
    for (axis, name, view, most, at) in [
        (
            ScrollAxis::Horizontal,
            "scroll-x",
            size.0,
            laid.most.0,
            laid.scroll.0,
        ),
        (
            ScrollAxis::Vertical,
            "scroll-y",
            size.1,
            laid.most.1,
            laid.scroll.1,
        ),
    ] {
        if most <= 0.5 {
            continue;
        }
        let shell = look.shell.clone();
        let across = matches!(axis, ScrollAxis::Horizontal);
        let id = grid_name(part, surface, name);
        let scrollbar = scrollbar_at(id, axis, (view, most, at), move |to, _, cx| {
            shell.update(cx, |shell, cx| {
                let kept = &mut shell.editors.pitch_scroll[place(part, surface)];
                if across {
                    kept.0 = to;
                } else {
                    kept.1 = to;
                }
                cx.notify();
            });
        });
        let holder = div().absolute().child(scrollbar);
        out.push(match across {
            true => holder.left_0().bottom_0().w_full().h(dp(thick)),
            false => holder.top_0().right_0().h_full().w(dp(thick)),
        });
    }
    out
}

/// The Flex Editor window's grid.
pub(in crate::shell) fn flex(look: &Look) -> Div {
    let id = "flex-editor";
    div()
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .bg(look.theme.toolbar)
        .child(grid_area(look, Part::Flex, Surface::Window))
}

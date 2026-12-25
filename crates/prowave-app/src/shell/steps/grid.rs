//! The painted grid: the rows' names, their steps and value lanes, the beat lines, the
//! playhead and the selection.

use gpui::{div, Bounds, Context, Div, InteractiveElement, ParentElement, Pixels, Rgba, Styled};
use prowave_document::pattern::{part_of, parts, PatternParams};
use prowave_studio::keys::command::Scope;
use prowave_studio::piano_roll::Area as Rect;
use prowave_studio::step_editor::grid::{
    beat_lines, level, playing, selected, step_of, value_text, Geometry, Tone, SUB_H, SUB_MODES,
};
use prowave_studio::step_editor::{drum_name, edit, is_drum_track, EditMode};
use prowave_ui_kit::{dp, scrollbar_at, tooltip, ScrollAxis, Theme};

use super::super::canvas::{alpha, Area, Canvas, WHITE};
use super::super::choices::say;
use super::super::Look;
use super::{name_of, on_surface, shown, view_of, Content, LABEL_W, ROW_H};
use crate::shell::editors::Surface;
use crate::shell::editors::{self, Part};
use crate::shell::Shell;

/// The room over the first row, in points.
const TOP: f32 = 4.0;

/// The pattern of the editor of `surface` laid out in a canvas `width` by `height`.
pub(super) struct Layout {
    pub at: (usize, usize),
    pub pat: PatternParams,
    pub geo: Geometry,
    /// How far the rows can be scrolled down.
    pub overflow: f32,
}

impl Shell {
    /// The rows of the Step Sequencer of `surface` as they are laid out, scrolled within
    /// reach.
    pub(super) fn step_layout(&mut self, surface: Surface) -> Option<Layout> {
        let canvas = self.editors.canvas(Part::Steps, surface)?;
        self.lay_steps(surface, canvas.width, canvas.height)
    }

    fn lay_steps(&mut self, surface: Surface, width: f32, height: f32) -> Option<Layout> {
        let (p, s) = (&self.session.project, &mut self.session.ui);
        let Some(Content::Pattern(t, r)) = shown(p, s, surface) else {
            return None;
        };
        let pat = edit::pattern_of(p, (t, r))?;
        let mut geo = Geometry::new(&pat, width - LABEL_W, ROW_H);
        let overflow = (geo.height() - height + 8.0).max(0.0);
        let scroll = on_surface(s, surface, |s| {
            s.steps.scroll_y = s.steps.scroll_y.clamp(0.0, overflow);
            s.steps.scroll_y
        });
        geo.left = LABEL_W;
        geo.top = TOP - scroll;
        Some(Layout {
            at: (t, r),
            pat,
            geo,
            overflow,
        })
    }

    fn paint_steps(
        &mut self,
        surface: Surface,
        area: Bounds<Pixels>,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let theme = *cx.global::<Theme>();
        let mut canvas = Canvas::new(window, cx, area.origin);
        let (w, h) = (
            f32::from(area.size.width) / canvas.point,
            f32::from(area.size.height) / canvas.point,
        );
        let Some(layout) = self.lay_steps(surface, w, h) else {
            return;
        };
        let (p, s) = (&self.session.project, &self.session.ui);
        let view = view_of(s, surface);
        let drums = is_drum_track(&p.tracks[layout.at.0]);
        let c = &mut canvas;
        c.rect(Area::new(0.0, 0.0, w, h), theme.step_bg);
        let painter = Painter {
            layout: &layout,
            theme,
            drums,
            mode: view.mode,
            height: h,
        };
        for r in 0..layout.pat.rows.len() {
            painter.row(c, r);
        }
        let origin = p.region_start_beats(&p.tracks[layout.at.0].regions[layout.at.1]);
        painter.lines(c, &beat_lines(p, origin, &layout.pat, layout.geo.steps));
        for (r, k) in playing(p, layout.at, &layout.pat, layout.geo.steps) {
            c.rect(area_of(layout.geo.cell(r, k)), alpha(WHITE, 0.09));
        }
        if s.key_commands.memory.focus == Some(Scope::Steps) {
            painter.selection(c, selected(s));
        }
        let cursor = s.key_commands.memory.step.row;
        for r in 0..layout.pat.rows.len() {
            painter.name(c, p, r, r == cursor);
        }
    }
}

fn area_of(a: Rect) -> Area {
    Area::new(a.x, a.y, a.w.max(0.0), a.h.max(0.0))
}

/// What the rows are painted with.
struct Painter<'a> {
    layout: &'a Layout,
    theme: Theme,
    /// The track plays a drum kit: each piece has its colour.
    drums: bool,
    mode: EditMode,
    height: f32,
}

impl Painter<'_> {
    /// The colours of a step of `pitch` that is on and of one that is off.
    fn hues(&self, pitch: u8) -> (Rgba, Rgba) {
        let t = &self.theme;
        if !self.drums || drum_name(pitch).is_none() {
            return (t.step_note, t.step_note_off);
        }
        match part_of(pitch) {
            parts::KICK => (t.step_kick, t.step_kick_off),
            parts::SNARE | parts::PERCUSSION => (t.step_snare, t.step_snare_off),
            parts::HIHAT | parts::CYMBALS => (t.step_hat, t.step_hat_off),
            _ => (t.step_tom, t.step_tom_off),
        }
    }

    /// Whether any of row `r` is in view.
    fn seen(&self, r: usize) -> bool {
        self.layout.geo.row_bottom(r) > 0.0 && self.layout.geo.row_top(r) < self.height
    }

    fn row(&self, c: &mut Canvas, r: usize) {
        if !self.seen(r) {
            return;
        }
        let (pat, geo) = (&self.layout.pat, &self.layout.geo);
        let row = &pat.rows[r];
        let (on, off) = self.hues(row.pitch);
        for k in 0..geo.steps {
            let cell = area_of(geo.cell(r, k)).shrunk(1.0, 1.0);
            let step = step_of(pat, r, k);
            // Beats are shaded in turn; outside the loop a step is darker.
            let face = match (step.looped, step.even_beat) {
                (false, _) => alpha(off, 0.45),
                (true, true) => off,
                (true, false) => alpha(off, 0.75),
            };
            c.round(cell, 2.0, face);
            if step.skipped {
                let ink = alpha(WHITE, 0.4);
                c.line(&[(cell.x, cell.y), (cell.right(), cell.bottom())], 1.0, ink);
                c.line(&[(cell.x, cell.bottom()), (cell.right(), cell.y)], 1.0, ink);
            }
            if step.offset_mark {
                let dot = Area::new(cell.x + 2.5, cell.y + 1.5, 5.0, 5.0);
                c.round(dot, 2.5, self.theme.tempo_downbeat);
            }
            if !step.on {
                continue;
            }
            let (full, tone) = level(self.mode, row, k, pat.gate);
            let mut color = match tone {
                Tone::Velocity(_) => on,
                Tone::Value => self.theme.step_value,
                Tone::Usual => alpha(self.theme.step_value, 0.6),
            };
            if !step.sounds {
                color = alpha(color, color.a * 0.4);
            }
            let h = (cell.h * full).max(3.0);
            c.round(Area::new(cell.x, cell.bottom() - h, cell.w, h), 2.0, color);
            // What the step also does, in every mode: a bar at the left for a tie, the repeat
            // count, a stripe on top when it does not always play.
            if row.tie[k] {
                let join = Area::new(cell.x - 2.0, cell.y + 3.0, 5.0, cell.h - 6.0);
                c.round(join, 1.0, WHITE);
            }
            if row.repeat[k] > 1 {
                let text = format!("×{}", row.repeat[k]);
                c.text_right(cell.right() - 3.0, cell.y + 7.0, 10.0, WHITE, &text);
            }
            if let Some(text) = value_text(self.mode, row, k) {
                let width = c.width_of(&text, 10.0);
                let x = cell.x + (cell.w - width) / 2.0;
                c.text(x, cell.y + cell.h / 2.0, 10.0, WHITE, &text);
            }
            if row.chance[k] < 100 {
                let w = cell.w * f32::from(row.chance[k]) / 100.0;
                c.rect(Area::new(cell.x, cell.y, w, 3.0), self.theme.step_hat);
            }
        }
        if geo.open(r) {
            self.lanes(c, r, on);
        }
    }

    /// The value lanes under row `r`.
    fn lanes(&self, c: &mut Canvas, r: usize, on: Rgba) {
        let (pat, geo) = (&self.layout.pat, &self.layout.geo);
        let row = &pat.rows[r];
        for (i, sub) in SUB_MODES.into_iter().enumerate() {
            for k in 0..geo.steps {
                let cell = area_of(geo.sub_cell(r, i, k)).shrunk(1.0, 1.0);
                c.round(cell, 1.0, alpha(WHITE, 0.05));
                if row.steps[k] == 0 {
                    continue;
                }
                let (full, tone) = level(sub, row, k, pat.gate);
                let color = match tone {
                    Tone::Velocity(_) => on,
                    Tone::Value => self.theme.step_value,
                    Tone::Usual => alpha(self.theme.step_value, 0.6),
                };
                let h = (cell.h * full).max(1.0);
                c.round(Area::new(cell.x, cell.bottom() - h, cell.w, h), 1.0, color);
            }
        }
    }

    /// Beat lines, stronger at the bars.
    fn lines(&self, c: &mut Canvas, lines: &[(usize, bool)]) {
        let geo = &self.layout.geo;
        for &(k, bar) in lines {
            let x = geo.left + k as f32 * geo.cw;
            let (ink, width) = if bar { (0.45, 1.5) } else { (0.18, 1.0) };
            c.rect(Area::new(x, 0.0, width, self.height), alpha(WHITE, ink));
        }
    }

    fn selection(&self, c: &mut Canvas, ((r0, r1), (k0, k1)): ((usize, usize), (usize, usize))) {
        let geo = &self.layout.geo;
        let last = self.layout.pat.rows.len().saturating_sub(1);
        if k0 >= geo.steps {
            return;
        }
        for r in r0..=r1.min(last) {
            let (a, b) = (geo.cell(r, k0), geo.cell(r, k1.min(geo.steps - 1)));
            let span = Area::new(a.x, a.y, b.right() - a.x, a.h);
            c.outline(span.shrunk(1.0, 1.0), 2.0, 1.5, WHITE);
        }
    }

    /// The name of row `r`, its marks and the names of its value lanes.
    fn name(&self, c: &mut Canvas, p: &prowave_document::model::Project, r: usize, cursor: bool) {
        if !self.seen(r) {
            return;
        }
        let (pat, geo, t) = (&self.layout.pat, &self.layout.geo, &self.theme);
        let row = &pat.rows[r];
        let top = geo.row_top(r);
        let label = Area::new(0.0, top, LABEL_W - 4.0, ROW_H - 1.0);
        c.round(
            label,
            3.0,
            if cursor { t.step_selected } else { t.step_name },
        );
        // A stripe of the row's colour, as Logic marks its row headers.
        let (on, _) = self.hues(row.pitch);
        c.rect(Area::new(0.0, top + 2.0, 3.0, ROW_H - 5.0), on);
        let ink = if pat.row_sounds(row) {
            t.text
        } else {
            t.text_dim
        };
        let tags = edit::row_tags(row);
        let room = label.w - 14.0 - c.width_of(&tags, 9.0);
        let name = edit::row_text(p, self.layout.at.0, row);
        c.clip(Area::new(8.0, top, room.max(0.0), ROW_H), |c| {
            c.text(8.0, top + ROW_H / 2.0, 12.0, ink, &name);
        });
        c.text_right(
            label.right() - 4.0,
            top + ROW_H / 2.0,
            9.0,
            t.tempo_downbeat,
            &tags,
        );
        if geo.open(r) {
            for (i, sub) in SUB_MODES.into_iter().enumerate() {
                let y = top + ROW_H + (i as f32 + 0.5) * SUB_H;
                c.text(16.0, y, 9.0, t.text_dim, sub.name());
            }
        }
    }
}

/// The grid with its scrollbar.
pub(super) fn area(look: &Look, surface: Surface) -> Div {
    let selector = name_of(surface, "grid");
    let canvas = editors::surface(
        look,
        Part::Steps,
        surface,
        move |shell, area, window, cx| {
            shell.paint_steps(surface, area, window, cx);
        },
    );
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .debug_selector(move || selector.to_string())
        .child(canvas)
        .children(scrollbar(look, surface))
        .children(tip(look, surface))
}

/// The scrollbar, when the rows do not fit.
fn scrollbar(look: &Look, surface: Surface) -> Option<Div> {
    let canvas = look.editors.canvas(Part::Steps, surface)?;
    let (p, s) = (look.project(), look.view());
    let Some(Content::Pattern(t, r)) = shown(p, s, surface) else {
        return None;
    };
    let pat = edit::pattern_of(p, (t, r))?;
    let height = Geometry::new(&pat, canvas.width - LABEL_W, ROW_H).height();
    let most = height - canvas.height + 8.0;
    if most <= 0.0 {
        return None;
    }
    let at = view_of(s, surface).scroll_y;
    let shell = look.shell.clone();
    let id = name_of(surface, "scroll");
    let bar = scrollbar_at(
        id,
        ScrollAxis::Vertical,
        (canvas.height, most, at.clamp(0.0, most)),
        move |to, _, cx| {
            shell.update(cx, |shell, cx| {
                on_surface(&mut shell.session.ui, surface, |s| s.steps.scroll_y = to);
                cx.notify();
            });
        },
    );
    Some(
        div()
            .absolute()
            .top_0()
            .right_0()
            .h_full()
            .w(dp(look.m.scrollbar_w))
            .child(bar),
    )
}

/// The tooltip of the row name the pointer is over.
fn tip(look: &Look, surface: Surface) -> Option<gpui::Stateful<Div>> {
    use gpui::StatefulInteractiveElement;
    let layout_row = match look.editors.over {
        Some((Part::Steps, at, (x, y))) if at == surface && x < LABEL_W => Some(y),
        _ => None,
    }?;
    let canvas = look.editors.canvas(Part::Steps, surface)?;
    let (p, s) = (look.project(), look.view());
    let Some(Content::Pattern(t, r)) = shown(p, s, surface) else {
        return None;
    };
    let pat = edit::pattern_of(p, (t, r))?;
    let geo = Geometry::new(&pat, canvas.width - LABEL_W, ROW_H);
    let scroll = view_of(s, surface).scroll_y;
    let y = layout_row - TOP + scroll;
    let row = (0..pat.rows.len()).find(|&r| y >= geo.row_top(r) && y < geo.row_top(r) + ROW_H)?;
    Some(
        div()
            .id(("step-row-tip", row))
            .absolute()
            .left_0()
            .top(dp(geo.row_top(row) + TOP - scroll))
            .w(dp(LABEL_W - 4.0))
            .h(dp(ROW_H - 1.0))
            .tooltip(tooltip(say(
                "Drag to change the pitch; right-click to delete the row",
            ))),
    )
}

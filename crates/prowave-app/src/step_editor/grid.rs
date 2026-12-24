//! The interface of [`prowave_studio::step_editor::grid`]: paints the grid and the row names
//! and hands the pointer over them to the studio.
pub(crate) use prowave_studio::step_editor::grid::*;

use super::{LABEL_W, ROW_H};
use crate::egui_edge::ToColor32;
use crate::i18n::tr;
use crate::keys::command::Scope;
use crate::model::Project;
use crate::pattern::PatternParams;
use crate::piano_color::velocity_color;
use crate::piano_roll::Area;
use crate::widgets::{context_menu, TEXT, TEXT_DIM};
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Rect, Sense, Stroke, StrokeKind, Ui};
use prowave_studio::step_editor::edit;
use prowave_studio::step_editor::pointer::{pointer, Pointer};

fn rect(a: Area) -> Rect {
    Rect::from_min_max(pos2(a.x, a.y), pos2(a.right(), a.bottom()))
}

/// The colour of a step's bar.
fn color(tone: Tone) -> Color32 {
    let blue = Color32::from_rgb(0x3c, 0xa8, 0xd8);
    match tone {
        Tone::Velocity(vel) => velocity_color(vel).color32(),
        Tone::Value => blue,
        Tone::Usual => blue.gamma_multiply(0.6),
    }
}

fn draw_row(g: &Painter, geo: &Geometry, pat: &PatternParams, r: usize, mode: super::EditMode) {
    let row = &pat.rows[r];
    for k in 0..geo.steps {
        let c = rect(geo.cell(r, k)).shrink(1.0);
        let step = step_of(pat, r, k);
        let shade: u8 = if step.even_beat { 0x38 } else { 0x30 };
        let shade = if step.looped { shade } else { 0x24 };
        g.rect_filled(c, 2.0, Color32::from_gray(shade));
        if step.skipped {
            let ink = Stroke::new(1.0, Color32::from_gray(0x80));
            g.line_segment([c.left_top(), c.right_bottom()], ink);
            g.line_segment([c.left_bottom(), c.right_top()], ink);
        }
        if step.offset_mark {
            let tip = pos2(c.left() + 5.0, c.top() + 4.0);
            g.circle_filled(tip, 2.5, Color32::from_rgb(0xff, 0xc0, 0x40));
        }
        if !step.on {
            continue;
        }
        let (full, tone) = level(mode, row, k, pat.gate);
        let mut color = color(tone);
        if !step.sounds {
            color = color.gamma_multiply(0.4);
        }
        let h = (c.height() * full).max(3.0);
        let bar = Rect::from_min_max(pos2(c.left(), c.bottom() - h), c.max);
        g.rect_filled(bar, 2.0, color);
        // What the step also does, in every mode: a bar at the left for a tie, the repeat
        // count, a stripe on top when it does not always play.
        if row.tie[k] {
            let join = Rect::from_min_max(
                pos2(c.left() - 2.0, c.top() + 3.0),
                pos2(c.left() + 3.0, c.bottom() - 3.0),
            );
            g.rect_filled(join, 1.0, Color32::WHITE);
        }
        if row.repeat[k] > 1 {
            g.text(
                c.right_top() + vec2(-3.0, 1.0),
                Align2::RIGHT_TOP,
                format!("×{}", row.repeat[k]),
                FontId::proportional(10.0),
                Color32::WHITE,
            );
        }
        if let Some(text) = value_text(mode, row, k) {
            g.text(
                c.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(10.0),
                Color32::WHITE,
            );
        }
        if row.chance[k] < 100 {
            let w = c.width() * f32::from(row.chance[k]) / 100.0;
            g.rect_filled(
                Rect::from_min_size(c.min, vec2(w, 3.0)),
                0.0,
                Color32::from_rgb(0x3c, 0xd8, 0xe8),
            );
        }
    }
    if geo.open(r) {
        for (i, sub) in SUB_MODES.into_iter().enumerate() {
            for k in 0..geo.steps {
                let c = rect(geo.sub_cell(r, i, k)).shrink2(vec2(1.0, 1.0));
                g.rect_filled(c, 1.0, Color32::from_gray(0x28));
                if row.steps[k] == 0 {
                    continue;
                }
                let (full, tone) = level(sub, row, k, pat.gate);
                let w = (c.height() * full).max(1.0);
                let bar = Rect::from_min_max(pos2(c.left(), c.bottom() - w), c.max);
                g.rect_filled(bar, 1.0, color(tone));
            }
        }
    }
}

/// Draws the grid and applies the pointer to `pat`. Returns whether `pat` changed.
pub(super) fn show(
    ui: &mut Ui,
    p: &Project,
    s: &mut UiState,
    (ti, ri): (usize, usize),
    area: Rect,
    pat: &mut PatternParams,
) -> bool {
    let grid = Rect::from_min_max(pos2(area.left() + LABEL_W, area.top()), area.max);
    let mut geo = Geometry::new(pat, grid.width(), ROW_H);
    let v = &mut s.steps;
    let overflow = (geo.height() - area.height() + 8.0).max(0.0);
    if ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|pt| area.contains(pt))
    {
        v.scroll_y -= ui.input(|i| i.smooth_scroll_delta.y);
    }
    v.scroll_y = v.scroll_y.clamp(0.0, overflow);
    geo.left = grid.left();
    geo.top = area.top() + 4.0 - v.scroll_y;
    let mode = v.mode;
    let g = ui.painter_at(area);
    let origin = p.region_start_beats(&p.tracks[ti].regions[ri]);
    for r in 0..pat.rows.len() {
        draw_row(&g, &geo, pat, r, mode);
    }
    // Beat lines, stronger at the bars.
    for (k, bar_line) in beat_lines(p, origin, pat, geo.steps) {
        let x = geo.left + k as f32 * geo.cw;
        let (a, b) = if bar_line { (0xa0, 1.5) } else { (0x58, 1.0) };
        g.line_segment(
            [pos2(x, area.top()), pos2(x, area.bottom())],
            Stroke::new(b, Color32::from_gray(a)),
        );
    }
    // The playhead: each row's own step.
    for (r, k) in playing(p, (ti, ri), pat, geo.steps) {
        g.rect_filled(rect(geo.cell(r, k)), 0.0, Color32::from_white_alpha(22));
    }
    if s.key_commands.memory.focus == Some(Scope::Steps) {
        let ((r0, r1), (k0, k1)) = selected(s);
        let ring = Stroke::new(1.5, Color32::WHITE);
        for r in r0..=r1.min(pat.rows.len().saturating_sub(1)) {
            if k0 < geo.steps {
                let span = rect(geo.cell(r, k0)).union(rect(geo.cell(r, k1.min(geo.steps - 1))));
                g.rect_stroke(span, 2.0, ring, StrokeKind::Inside);
            }
        }
    }
    let changed = grid_pointer(ui, s, (ti, ri), &geo, grid, pat);
    labels(ui, p, s, (ti, ri), area, &geo, pat) || changed
}

fn grid_pointer(
    ui: &mut Ui,
    s: &mut UiState,
    (ti, ri): (usize, usize),
    geo: &Geometry,
    grid: Rect,
    pat: &mut PatternParams,
) -> bool {
    let resp = ui.interact(
        grid,
        ui.scope_id().with(("pattern_grid", ti, ri)),
        Sense::click_and_drag(),
    );
    let input = ui.input(|i| Pointer {
        at: i.pointer.interact_pos().map(|pt| (pt.x, pt.y)),
        pressed: i.pointer.primary_pressed(),
        down: i.pointer.primary_down(),
        sec_pressed: i.pointer.secondary_pressed(),
        sec_down: i.pointer.secondary_down(),
        shift: i.modifiers.shift,
        hovered: resp.hovered(),
    });
    pointer(s, input, geo, pat)
}

/// The rows' names: drag to change the pitch, right-click to delete the row.
#[allow(clippy::too_many_arguments)]
fn labels(
    ui: &mut Ui,
    p: &Project,
    s: &mut UiState,
    (ti, ri): (usize, usize),
    area: Rect,
    geo: &Geometry,
    pat: &mut PatternParams,
) -> bool {
    let g = ui.painter_at(area);
    let mut changed = false;
    let mut sounding = None;
    let mut delete = None;
    let selected_row = s.key_commands.memory.step.row;
    for r in 0..pat.rows.len() {
        let top = geo.row_top(r);
        if top + ROW_H < area.top() || top > area.bottom() {
            continue;
        }
        let label = Rect::from_min_size(pos2(area.left(), top), vec2(LABEL_W - 4.0, ROW_H - 1.0));
        let row = &pat.rows[r];
        let fill = if r == selected_row { 0x58 } else { 0x44 };
        g.rect_filled(label, 3.0, Color32::from_gray(fill));
        let ink = if pat.row_sounds(row) { TEXT } else { TEXT_DIM };
        g.text(
            label.left_center() + vec2(8.0, 0.0),
            Align2::LEFT_CENTER,
            edit::row_text(p, ti, row),
            FontId::proportional(12.0),
            ink,
        );
        g.text(
            label.right_center() - vec2(4.0, 0.0),
            Align2::RIGHT_CENTER,
            edit::row_tags(row),
            FontId::proportional(9.0),
            Color32::from_rgb(0xff, 0xc0, 0x40),
        );
        if geo.open(r) {
            for (i, sub) in SUB_MODES.into_iter().enumerate() {
                g.text(
                    pos2(area.left() + 16.0, top + ROW_H + (i as f32 + 0.5) * SUB_H),
                    Align2::LEFT_CENTER,
                    sub.name(),
                    FontId::proportional(9.0),
                    TEXT_DIM,
                );
            }
        }
        let resp = ui
            .interact(
                label.intersect(area),
                ui.scope_id().with(("pattern_row", ti, ri, r)),
                Sense::click_and_drag(),
            )
            .on_hover_text(tr(
                "Drag to change the pitch; right-click to delete the row",
            ));
        if resp.clicked() || resp.drag_started() {
            edit::pick_row(s, r);
        }
        if resp.drag_started() {
            s.steps.pitch_drag = 0.0;
        }
        if resp.dragged() {
            changed |= edit::drag_row(s, &mut pat.rows[r], resp.drag_delta().y);
        }
        if resp.is_pointer_button_down_on() {
            sounding = Some(pat.rows[r].pitch);
        }
        context_menu(&resp, |ui| {
            if ui.button(tr("Delete Row")).clicked() {
                delete = Some(r);
                ui.close();
            }
        });
    }
    edit::hold(s, ti, sounding);
    if let Some(r) = delete {
        if r < pat.rows.len() {
            pat.rows.remove(r);
            changed = true;
        }
    }
    changed
}

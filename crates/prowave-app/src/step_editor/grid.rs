//! The pattern grid: a row of steps for each pitch (with its value lanes when they are shown),
//! the playhead, the selection and the pointer's gestures.
use super::values::EditMode;
use super::{row_label, velocity_at, LABEL_W, ROW_H};
use crate::egui_edge::ToColor32;
use crate::i18n::tr;
use crate::keys::command::Scope;
use crate::model::Project;
use crate::pattern::{PatternParams, PatternRow, DEFAULT_VELOCITY};
use crate::piano_color::velocity_color;
use crate::piano_roll::Audition;
use crate::widgets::{context_menu, TEXT, TEXT_DIM};
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Rect, Sense, Stroke, StrokeKind, Ui};

/// The height of one value lane under a row.
pub(super) const SUB_H: f32 = 14.0;
/// The values shown in lanes under a row.
pub(super) const SUB_MODES: [EditMode; 4] = [
    EditMode::Velocity,
    EditMode::Gate,
    EditMode::Note,
    EditMode::Chance,
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Gesture {
    /// Switching steps on as the pointer crosses them.
    Paint,
    /// Switching steps off.
    Erase,
    /// Pressed on a step that is on: a drag sets its velocity, a click switches it off.
    Velocity {
        row: usize,
        step: usize,
        from_y: f32,
        moved: bool,
    },
    /// Dragging a step's value by height, in its row (`sub`: in a value lane).
    Value {
        row: usize,
        step: usize,
        mode: EditMode,
        sub: Option<usize>,
    },
}

/// Where the rows are on screen.
pub(super) struct Geometry {
    pub(super) grid: Rect,
    top: f32,
    cw: f32,
    /// Each row's top (from the first) and whether it shows its value lanes.
    rows: Vec<(f32, bool)>,
    pub(super) steps: usize,
}

impl Geometry {
    pub(super) fn cell(&self, r: usize, k: usize) -> Rect {
        Rect::from_min_size(
            pos2(
                self.grid.left() + k as f32 * self.cw,
                self.top + self.rows[r].0,
            ),
            vec2(self.cw, ROW_H),
        )
    }

    pub(super) fn sub_cell(&self, r: usize, sub: usize, k: usize) -> Rect {
        let cell = self.cell(r, k);
        Rect::from_min_size(
            pos2(cell.left(), cell.bottom() + sub as f32 * SUB_H),
            vec2(self.cw, SUB_H),
        )
    }

    /// The row, lane and step under `at`.
    pub(super) fn hit(&self, at: egui::Pos2) -> Option<(usize, Option<usize>, usize)> {
        let k = ((at.x - self.grid.left()) / self.cw).floor();
        if k < 0.0 || k as usize >= self.steps {
            return None;
        }
        let y = at.y - self.top;
        self.rows.iter().enumerate().find_map(|(r, &(top, open))| {
            if y >= top && y < top + ROW_H {
                return Some((r, None, k as usize));
            }
            let sub = ((y - top - ROW_H) / SUB_H).floor();
            (open && sub >= 0.0 && (sub as usize) < SUB_MODES.len()).then_some((
                r,
                Some(sub as usize),
                k as usize,
            ))
        })
    }

    fn height(&self) -> f32 {
        self.rows.last().map_or(0.0, |&(top, open)| {
            top + ROW_H
                + if open {
                    SUB_MODES.len() as f32 * SUB_H
                } else {
                    0.0
                }
        })
    }
}

/// The value of `mode` that the height of the pointer in `cell` stands for.
pub(super) fn value_at(mode: EditMode, y: f32, cell: Rect) -> i32 {
    let t = ((cell.bottom() - y) / cell.height()).clamp(0.0, 1.0);
    let (lo, hi) = mode.range();
    match mode {
        EditMode::Velocity => i32::from(velocity_at(y, cell)),
        EditMode::Gate => ((t * 100.0).round() as i32).max(5),
        EditMode::OnOff | EditMode::Tie | EditMode::Skip => 1,
        _ => lo + (t * (hi - lo) as f32).round() as i32,
    }
}

/// How full a step is drawn in `mode`, 0 to 1, and its colour.
fn level(mode: EditMode, row: &PatternRow, k: usize, gate: f32) -> (f32, Color32) {
    let vel = row.steps[k];
    let blue = Color32::from_rgb(0x3c, 0xa8, 0xd8);
    let (lo, hi) = mode.range();
    let fraction = |v: i32| (v - lo) as f32 / (hi - lo).max(1) as f32;
    match mode {
        EditMode::Chance => (fraction(i32::from(row.chance[k])), blue),
        EditMode::Gate => match row.opts.gate_at(k) {
            0 => (gate, blue.gamma_multiply(0.6)),
            percent => (f32::from(percent) / 100.0, blue),
        },
        EditMode::Note => (fraction(i32::from(row.opts.note_at(k))), blue),
        EditMode::Octave => (fraction(i32::from(row.opts.octave_at(k))), blue),
        _ => (f32::from(vel) / 127.0, velocity_color(vel).color32()),
    }
}

fn value_text(mode: EditMode, row: &PatternRow, k: usize) -> Option<String> {
    let offset = |v: i8| (v != 0).then(|| format!("{v:+}"));
    match mode {
        EditMode::Note => offset(row.opts.note_at(k)),
        EditMode::Octave => offset(row.opts.octave_at(k)),
        _ => None,
    }
}

fn draw_row(g: &Painter, geo: &Geometry, pat: &PatternParams, r: usize, mode: EditMode) {
    let row = &pat.rows[r];
    let per_beat = row.opts.rate.unwrap_or(pat.rate).per_beat().max(1);
    let range = row.opts.loop_range(pat.steps);
    let sounds = pat.row_sounds(row);
    for k in 0..geo.steps {
        let c = geo.cell(r, k).shrink(1.0);
        let shade: u8 = if (k / per_beat).is_multiple_of(2) {
            0x38
        } else {
            0x30
        };
        let shade = if range.contains(&k) { shade } else { 0x24 };
        g.rect_filled(c, 2.0, Color32::from_gray(shade));
        if row.opts.skipped(k) {
            let ink = Stroke::new(1.0, Color32::from_gray(0x80));
            g.line_segment([c.left_top(), c.right_bottom()], ink);
            g.line_segment([c.left_bottom(), c.right_top()], ink);
        }
        if range.len() > 1
            && row.opts.offset > 0
            && k == range.start + row.opts.offset % range.len()
        {
            let tip = pos2(c.left() + 5.0, c.top() + 4.0);
            g.circle_filled(tip, 2.5, Color32::from_rgb(0xff, 0xc0, 0x40));
        }
        if row.steps[k] == 0 {
            continue;
        }
        let (full, mut color) = level(mode, row, k, pat.gate);
        if !sounds || !range.contains(&k) {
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
    if geo.rows[r].1 {
        for (i, sub) in SUB_MODES.into_iter().enumerate() {
            for k in 0..geo.steps {
                let c = geo.sub_cell(r, i, k).shrink2(vec2(1.0, 1.0));
                g.rect_filled(c, 1.0, Color32::from_gray(0x28));
                if row.steps[k] == 0 {
                    continue;
                }
                let (full, color) = level(sub, row, k, pat.gate);
                let w = (c.height() * full).max(1.0);
                let bar = Rect::from_min_max(pos2(c.left(), c.bottom() - w), c.max);
                g.rect_filled(bar, 1.0, color);
            }
        }
    }
}

/// The steps selected: from the anchor to the cursor, or the cursor alone.
pub(crate) fn selected(s: &UiState) -> ((usize, usize), (usize, usize)) {
    let at = s.key_commands.memory.step;
    let from = s.key_commands.memory.step_anchor.unwrap_or(at);
    (
        (from.row.min(at.row), from.row.max(at.row)),
        (from.step.min(at.step), from.step.max(at.step)),
    )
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
    let steps = pat.steps.clamp(1, crate::pattern::MAX_STEPS);
    let cw = ((grid.width() - 12.0) / steps as f32).clamp(10.0, 64.0);
    let mut y = 0.0;
    let rows = pat
        .rows
        .iter()
        .map(|row| {
            let top = y;
            y += ROW_H
                + if row.opts.subrows {
                    SUB_MODES.len() as f32 * SUB_H
                } else {
                    0.0
                };
            (top, row.opts.subrows)
        })
        .collect();
    let mut geo = Geometry {
        grid,
        top: 0.0,
        cw,
        rows,
        steps,
    };
    let v = &mut s.steps;
    let overflow = (geo.height() - area.height() + 8.0).max(0.0);
    if ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|pt| area.contains(pt))
    {
        v.scroll_y -= ui.input(|i| i.smooth_scroll_delta.y);
    }
    v.scroll_y = v.scroll_y.clamp(0.0, overflow);
    geo.top = area.top() + 4.0 - v.scroll_y;
    let mode = v.mode;
    let g = ui.painter_at(area);
    let (origin, len_beats) = {
        let r = &p.tracks[ti].regions[ri];
        (p.region_start_beats(r), p.region_len_beats(r))
    };
    for r in 0..pat.rows.len() {
        draw_row(&g, &geo, pat, r, mode);
    }
    // Beat lines, stronger at the bars.
    let bar_len = p.bar_len_at(origin);
    let per_beat = pat.rate.per_beat().max(1);
    for k in 0..=steps {
        let x = grid.left() + k as f32 * cw;
        let at = k as f64 * pat.rate.beats() / bar_len.max(1e-9);
        let bar_line = (at - at.round()).abs() < 1e-6;
        if bar_line || k % per_beat == 0 {
            let (a, b) = if bar_line { (0xa0, 1.5) } else { (0x58, 1.0) };
            g.line_segment(
                [pos2(x, area.top()), pos2(x, area.bottom())],
                Stroke::new(b, Color32::from_gray(a)),
            );
        }
    }
    // The playhead: each row's own step.
    let now = p.position_beats - origin;
    if now >= 0.0 && now < len_beats {
        for (r, row) in pat.rows.iter().enumerate() {
            if let Some(k) = pat.row_step_at(row, now).filter(|&k| k < steps) {
                g.rect_filled(geo.cell(r, k), 0.0, Color32::from_white_alpha(22));
            }
        }
    }
    if s.key_commands.memory.focus == Some(Scope::Steps) {
        let ((r0, r1), (k0, k1)) = selected(s);
        let ring = Stroke::new(1.5, Color32::WHITE);
        for r in r0..=r1.min(pat.rows.len().saturating_sub(1)) {
            if k0 < steps {
                let span = geo.cell(r, k0).union(geo.cell(r, k1.min(steps - 1)));
                g.rect_stroke(span, 2.0, ring, StrokeKind::Inside);
            }
        }
    }
    let changed = super::pointer::pointer(ui, s, (ti, ri), &geo, pat);
    labels(ui, p, s, (ti, ri), area, &geo, pat) || changed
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
    let drums = super::is_drum_track(&p.tracks[ti]);
    let kit = p.tracks[ti].drums.as_ref();
    let g = ui.painter_at(area);
    let mut changed = false;
    let mut sounding = None;
    let mut delete = None;
    let selected_row = s.key_commands.memory.step.row;
    for r in 0..pat.rows.len() {
        let top = geo.top + geo.rows[r].0;
        if top + ROW_H < area.top() || top > area.bottom() {
            continue;
        }
        let label = Rect::from_min_size(pos2(area.left(), top), vec2(LABEL_W - 4.0, ROW_H - 1.0));
        let row = &pat.rows[r];
        let fill = if r == selected_row { 0x58 } else { 0x44 };
        g.rect_filled(label, 3.0, Color32::from_gray(fill));
        let name = if row.opts.name.is_empty() {
            row_label(row.pitch, drums, kit)
        } else {
            row.opts.name.clone()
        };
        let ink = if pat.row_sounds(row) { TEXT } else { TEXT_DIM };
        g.text(
            label.left_center() + vec2(8.0, 0.0),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(12.0),
            ink,
        );
        let tags: String = [
            row.opts.mute.then_some("M".to_string()),
            row.opts.solo.then_some("S".to_string()),
            row.opts.rate.map(|r| r.name().to_string()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
        g.text(
            label.right_center() - vec2(4.0, 0.0),
            Align2::RIGHT_CENTER,
            tags,
            FontId::proportional(9.0),
            Color32::from_rgb(0xff, 0xc0, 0x40),
        );
        if geo.rows[r].1 {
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
            s.key_commands.memory.step.row = r;
            s.key_commands.memory.step_anchor = None;
        }
        if resp.drag_started() {
            s.steps.pitch_drag = 0.0;
        }
        if resp.dragged() {
            s.steps.pitch_drag -= resp.drag_delta().y;
            let by = (s.steps.pitch_drag / 8.0).trunc();
            if by != 0.0 {
                s.steps.pitch_drag -= by * 8.0;
                let pitch = (i32::from(pat.rows[r].pitch) + by as i32).clamp(0, 127);
                pat.rows[r].pitch = pitch as u8;
                changed = true;
            }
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
    if sounding != s.steps.held {
        if let Some(old) = s.steps.held {
            s.audition.push(Audition::Off { pitch: old });
        }
        if let Some(pitch) = sounding {
            s.audition.push(Audition::On {
                pitch,
                vel: DEFAULT_VELOCITY,
                track: ti.min(usize::from(u16::MAX)) as u16,
            });
        }
        s.steps.held = sounding;
    }
    if let Some(r) = delete {
        if r < pat.rows.len() {
            pat.rows.remove(r);
            changed = true;
        }
    }
    changed
}

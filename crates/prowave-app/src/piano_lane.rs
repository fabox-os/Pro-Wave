//! The interface of [`prowave_studio::piano_lane`].
pub(crate) use prowave_studio::piano_lane::*;

use crate::i18n::tr;
use crate::model::{Control, Note, PITCH_BEND};
use crate::piano_ops;
use crate::widgets::TEXT_DIM;
use egui::{pos2, Align2, Color32, FontId, Id, Painter, Pos2, Rect, Sense, Stroke, Ui};
use prowave_studio::piano_roll::Area;

const ROW: Color32 = Color32::from_rgb(26, 26, 26);
const LINE: Color32 = Color32::from_rgb(115, 197, 113);
const DOT: Color32 = Color32::from_rgb(131, 218, 127);
const SELECTED: Color32 = Color32::from_rgb(0xe4, 0xff, 0xb0);

/// The names of the named controllers, for the translation test.
#[cfg(test)]
pub fn all_texts() -> impl Iterator<Item = &'static str> {
    NAMED.into_iter().filter_map(controller_name)
}

fn area(r: Rect) -> Area {
    Area::new(r.left(), r.top(), r.width(), r.height())
}

/// The entries of the popup that picks the lane's parameter.
pub fn menu(ui: &mut Ui, used: &[bool; 256], param: &mut LaneParam) {
    let mut item = |ui: &mut Ui, value: LaneParam| {
        // A parameter the region has events of is marked.
        let has = matches!(value, LaneParam::Control(n) if used[usize::from(n)]);
        let label = if has {
            format!("• {}", name(value))
        } else {
            name(value)
        };
        if ui.selectable_label(*param == value, label).clicked() {
            *param = value;
            ui.close();
        }
    };
    item(ui, LaneParam::Velocity);
    ui.separator();
    for num in NAMED {
        item(ui, LaneParam::Control(num));
    }
    ui.separator();
    ui.menu_button(tr("All Controllers"), |ui| {
        egui::ScrollArea::vertical()
            .max_height(360.0)
            .show(ui, |ui| {
                for num in 0..CONTROLLERS {
                    item(ui, LaneParam::Control(num));
                }
            });
    });
}

/// What the lane edits.
pub struct Target<'a> {
    pub notes: &'a mut [Note],
    pub controls: &'a mut Vec<Control>,
    pub selected: &'a mut Vec<usize>,
    /// The region's length in beats.
    pub len: f32,
}

/// Handles the pointer in the lane. Returns true when the region changed.
pub fn edit(
    ui: &Ui,
    rect: Rect,
    axis: Axis,
    state: &mut LaneState,
    t: Target,
    step: f32,
    id: Id,
) -> bool {
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let (down, right, hover, origin) = ui.input(|i| {
        (
            i.pointer.primary_down(),
            i.pointer.secondary_down(),
            i.pointer.hover_pos(),
            i.pointer.press_origin(),
        )
    });
    let mut changed = false;
    let lane = area(rect);
    match state.param {
        LaneParam::Velocity => {
            state.drawing = None;
            if resp.drag_started() || resp.clicked() {
                if let Some(pt) = origin.or(resp.interact_pointer_pos()) {
                    velocity_press(state, t.notes, t.selected, axis, pt.x);
                }
            }
            if state.vel_drag.is_some() {
                if let (true, Some(pt)) = (down || resp.clicked(), hover) {
                    changed |= velocity_to(state, t.notes, t.selected, lane, pt.y);
                }
                if !down {
                    state.vel_drag = None;
                }
            }
        }
        LaneParam::Control(num) => {
            state.vel_drag = None;
            let at = |pt: Pos2| control_point(num, axis, lane, t.len, (pt.x, pt.y));
            let inside = hover.filter(|p| rect.contains(*p));
            // The right button rubs events out.
            if right && !down {
                if let (Some(pt), true) = (inside, resp.contains_pointer()) {
                    changed |= erase_at(t.controls, num, axis, pt.x);
                }
            }
            if resp.drag_started() && down {
                state.drawing = origin.map(at);
            }
            if let (true, Some(pt)) = (down, hover) {
                changed |= draw_to(state, t.controls, num, at(pt), step);
            }
            if resp.clicked() {
                if let Some(pt) = resp.interact_pointer_pos() {
                    let p = at(pt);
                    piano_ops::draw_controls(t.controls, num, p, p, step);
                    changed = true;
                }
            }
            if !down {
                state.drawing = None;
            }
        }
    }
    changed
}

/// Draws the lane and its label. `bars` are the bar lines, in beats from the region's start.
#[allow(clippy::too_many_arguments)] // the pieces of the Piano Roll's layout
pub fn draw(
    g: &Painter,
    label: Rect,
    rect: Rect,
    axis: Axis,
    param: LaneParam,
    notes: &[Note],
    controls: &[Control],
    selected: &[usize],
    bars: &[(f64, u32)],
) {
    g.rect_filled(label, 0.0, Color32::from_gray(0x2c));
    let title = match param {
        LaneParam::Velocity => tr("Velocity").to_string(),
        _ => name(param),
    };
    let font = FontId::proportional(10.5);
    let title = crate::mixer::elide(g, &title, &font, label.width() - 4.0);
    g.text(label.center(), Align2::CENTER_CENTER, title, font, TEXT_DIM);
    // A small arrow: the label is the popup that picks what the lane shows.
    let c = label.center() + egui::vec2(0.0, 13.0);
    g.add(egui::Shape::convex_polygon(
        vec![
            c + egui::vec2(-4.0, -2.0),
            c + egui::vec2(4.0, -2.0),
            c + egui::vec2(0.0, 3.0),
        ],
        TEXT_DIM,
        Stroke::NONE,
    ));
    g.rect_filled(rect, 0.0, ROW);
    for f in [0.25f32, 0.5, 0.75] {
        let y = rect.bottom() - f * rect.height();
        g.line_segment(
            [pos2(rect.left(), y), pos2(rect.right(), y)],
            Stroke::new(1.0, Color32::from_gray(0x36)),
        );
    }
    for &(rel, _) in bars {
        let x = axis.x(rel as f32);
        g.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(1.0, Color32::from_gray(0x44)),
        );
    }
    let g = g.with_clip_rect(rect);
    match param {
        LaneParam::Velocity => {
            for (i, n) in notes.iter().enumerate() {
                let x = axis.x(n.start);
                if x < rect.left() - 4.0 || x > rect.right() + 4.0 {
                    continue;
                }
                let top = y_of(area(rect), u16::from(n.vel), 127);
                let color = if selected.contains(&i) {
                    SELECTED
                } else {
                    LINE
                };
                // Logic shows each note's velocity as a dot with a line along the note.
                let end = axis.x(n.start + n.len).max(x + 2.0);
                g.line_segment([pos2(x, top), pos2(end, top)], Stroke::new(1.5, color));
                g.circle_filled(pos2(x, top), 2.5, DOT);
            }
        }
        LaneParam::Control(num) => {
            let most = piano_ops::most(num);
            // Pitch bend is drawn from its centre.
            let zero = y_of(area(rect), if num == PITCH_BEND { 8192 } else { 0 }, most);
            let mut events: Vec<&Control> = controls
                .iter()
                .filter(|c| c.num == num && c.chan == 0)
                .collect();
            events.sort_by(|a, b| a.start.total_cmp(&b.start));
            for (k, c) in events.iter().enumerate() {
                let x = axis.x(c.start);
                let next = events.get(k + 1).map_or(rect.right(), |n| axis.x(n.start));
                if next < rect.left() || x > rect.right() {
                    continue;
                }
                let y = y_of(area(rect), c.val, most);
                let held = Rect::from_two_pos(pos2(x, y), pos2(next, zero));
                g.rect_filled(held, 0.0, LINE.gamma_multiply(0.25));
                g.line_segment([pos2(x, y), pos2(next, y)], Stroke::new(1.5, LINE));
                g.circle_filled(pos2(x, y), 2.0, DOT);
            }
        }
    }
}

//! The interface of [`prowave_studio::piano_handles`].
pub(crate) use prowave_studio::piano_handles::*;

use crate::model::Note;
use crate::piano_lane::Axis;
use egui::{pos2, Color32, CursorIcon, Id, Painter, Rect, Sense, Stroke, StrokeKind, Ui};
use prowave_studio::piano_roll::Area;

const COLOR: Color32 = Color32::from_rgb(0xf0, 0x96, 0x20);

/// Draws the handles in `strip` (above the grid) and drags them. Returns true when the notes
/// changed.
#[allow(clippy::too_many_arguments)] // the pieces of the Piano Roll's layout
pub fn show(
    ui: &Ui,
    g: &Painter,
    strip: Rect,
    axis: Axis,
    state: &mut Handles,
    notes: &mut [Note],
    sel: &[usize],
    step: f32,
    id: Id,
) -> bool {
    let Some((t0, t1)) = span(notes, sel) else {
        state.drag = None;
        return false;
    };
    let (x0, x1) = (axis.x(t0), axis.x(t1));
    let area = Area::new(strip.left(), strip.top(), strip.width(), strip.height());
    let part_rect = |part| {
        let a = part_area(area, (x0, x1), part);
        Rect::from_min_max(pos2(a.x, a.y), pos2(a.right(), a.bottom()))
    };
    let mut changed = false;
    for part in [Part::Body, Part::Start, Part::End] {
        let r = part_rect(part).intersect(strip);
        if !r.is_positive() {
            continue;
        }
        let resp = ui.interact(r, id.with(part as u8), Sense::drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(if part == Part::Body {
                CursorIcon::Grab
            } else {
                CursorIcon::ResizeHorizontal
            });
        }
        if resp.drag_started() {
            if let Some(pt) = ui.input(|i| i.pointer.press_origin()) {
                state.begin(notes, sel, part, axis.beat(pt.x));
            }
        }
    }
    let (down, hover) = ui.input(|i| (i.pointer.primary_down(), i.pointer.hover_pos()));
    if state.drag.is_some() {
        if let Some(pt) = hover {
            changed = state.drag_to(notes, axis.beat(pt.x), step);
        }
        if !down {
            state.drag = None;
        }
    }
    let g = g.with_clip_rect(strip);
    g.rect_filled(part_rect(Part::Body), 0.0, COLOR.gamma_multiply(0.45));
    for part in [Part::Start, Part::End] {
        g.rect_filled(part_rect(part), 2.0, COLOR);
        g.rect_stroke(
            part_rect(part),
            2.0,
            Stroke::new(1.0, Color32::BLACK),
            StrokeKind::Inside,
        );
    }
    changed
}

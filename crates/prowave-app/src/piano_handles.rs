//! The interface of [`prowave_studio::piano_handles`].
pub(crate) use prowave_studio::piano_handles::*;

use crate::model::Note;
use crate::piano_lane::Axis;
use egui::{pos2, vec2, Color32, CursorIcon, Id, Painter, Rect, Sense, Stroke, StrokeKind, Ui};

const COLOR: Color32 = Color32::from_rgb(0xf0, 0x96, 0x20);
const HANDLE_W: f32 = 9.0;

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
    let part_rect = |part| {
        let (left, width) = match part {
            Part::Start => (x0 - HANDLE_W / 2.0, HANDLE_W),
            Part::End => (x1 - HANDLE_W / 2.0, HANDLE_W),
            Part::Body => (x0 + HANDLE_W / 2.0, (x1 - x0 - HANDLE_W).max(0.0)),
        };
        Rect::from_min_size(
            pos2(left, strip.top() + 2.0),
            vec2(width, strip.height() - 4.0),
        )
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
                let orig = sel
                    .iter()
                    .filter_map(|&i| notes.get(i).map(|n| (i, n.start, n.len)))
                    .collect();
                state.drag = Some((part, orig, axis.beat(pt.x)));
            }
        }
    }
    let (down, hover) = ui.input(|i| (i.pointer.primary_down(), i.pointer.hover_pos()));
    if let Some((part, orig, grabbed)) = &state.drag {
        if let Some(pt) = hover {
            apply(notes, *part, orig, *grabbed, axis.beat(pt.x), step);
            changed = true;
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

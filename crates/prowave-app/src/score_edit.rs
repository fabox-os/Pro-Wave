//! Editing a note's length in the Score: the duration bar of the selected note, whose end is
//! dragged (Logic Pro: Duration Bars), and the Length popup.
use crate::i18n::tr;
use crate::model::Note;
use crate::piano_roll::Area;
use crate::score::pointer_of::bar_areas;
pub use crate::score::pointer_of::{length_text, length_to, LENGTHS};
use egui::{pos2, vec2, Color32, CursorIcon, Id, Painter, Rect, Sense, Ui};

const BAR: Color32 = Color32::from_rgb(0x5c, 0xc8, 0x5c);

/// The Length popup of the selected note. Returns true when it changed the length.
pub fn length_popup(ui: &mut Ui, note: &mut Note) -> bool {
    let shown = length_text(note.len);
    let mut changed = false;
    ui.label(tr("Length:"));
    egui::ComboBox::from_id_salt("score_length")
        .selected_text(shown)
        .width(64.0)
        .show_ui(ui, |ui| {
            for (label, value) in LENGTHS {
                let on = (note.len - value).abs() < 1e-3;
                if ui.selectable_label(on, label).clicked() && !on {
                    note.len = value;
                    changed = true;
                }
            }
        });
    changed
}

/// Draws the duration bar of `note` from `x0` to `x1` at height `y` and drags its end.
/// `beat_at` reads a position. Returns true when the length changed.
#[allow(clippy::too_many_arguments)] // where the Score puts the note
pub fn duration_bar(
    ui: &Ui,
    g: &Painter,
    note: &mut Note,
    x0: f32,
    x1: f32,
    y: f32,
    beat_at: impl Fn(f32) -> f32,
    id: Id,
) -> bool {
    let rect = |a: Area| Rect::from_min_size(pos2(a.x, a.y), vec2(a.w, a.h));
    let (bar, handle) = bar_areas(x0, x1, y);
    let (bar, handle) = (rect(bar), rect(handle));
    g.rect_filled(bar, 1.5, BAR);
    let resp = ui.interact(handle, id, Sense::drag());
    g.rect_filled(handle.shrink2(vec2(2.0, 1.0)), 1.0, BAR);
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    if let (true, Some(pt)) = (resp.dragged(), resp.interact_pointer_pos()) {
        let len = length_to(note.start, beat_at(pt.x));
        if (len - note.len).abs() > 1e-4 {
            note.len = len;
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_length_is_whole_sixteenths() {
        assert_eq!(length_to(1.0, 2.1), 1.0);
        assert_eq!(length_to(1.0, 2.2), 1.25);
        assert_eq!(length_to(1.0, 0.0), 0.25);
    }
}

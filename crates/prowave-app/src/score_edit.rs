//! Editing a note's length in the Score: the duration bar of the selected note, whose end is
//! dragged (Logic Pro: Duration Bars), and the Length popup.
use crate::i18n::tr;
use crate::model::Note;
use egui::{pos2, vec2, Color32, CursorIcon, Id, Painter, Rect, Sense, Ui};

const BAR: Color32 = Color32::from_rgb(0x5c, 0xc8, 0x5c);

/// The note values the Length popup offers, in quarter notes.
pub const LENGTHS: [(&str, f32); 8] = [
    ("1/1", 4.0),
    ("1/2.", 3.0),
    ("1/2", 2.0),
    ("1/4.", 1.5),
    ("1/4", 1.0),
    ("1/8.", 0.75),
    ("1/8", 0.5),
    ("1/16", 0.25),
];

/// A length dragged to beat `to` for a note starting at `start`: whole sixteenths, at least one.
pub fn length_to(start: f32, to: f32) -> f32 {
    ((to - start) * 4.0).round().max(1.0) / 4.0
}

/// The Length popup of the selected note. Returns true when it changed the length.
pub fn length_popup(ui: &mut Ui, note: &mut Note) -> bool {
    let shown = LENGTHS
        .iter()
        .find(|(_, v)| (note.len - v).abs() < 1e-3)
        .map_or_else(|| format!("{:.2}", note.len), |(l, _)| (*l).to_string());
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
    let bar = Rect::from_min_max(pos2(x0, y + 6.0), pos2(x1.max(x0 + 4.0), y + 9.0));
    g.rect_filled(bar, 1.5, BAR);
    let handle = Rect::from_center_size(pos2(bar.right(), bar.center().y), vec2(8.0, 10.0));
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

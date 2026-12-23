//! The interface of [`prowave_studio::event_type`].
pub(crate) use prowave_studio::event_type::*;

use crate::event_edit::At;
use crate::model::Project;
use egui::{Key, Rect, Ui};

/// The text field over the cell. Returns false when typing is over: Enter or a click elsewhere
/// commits, Esc leaves the value.
pub fn field(
    ui: &mut Ui,
    p: &mut Project,
    typing: &mut Typing,
    cell: Rect,
    selected: &[At],
    end_positions: bool,
) -> bool {
    let id = egui::Id::unique(("event_list", "typing"));
    let edit = egui::TextEdit::singleline(&mut typing.text)
        .id(id)
        .font(egui::FontId::monospace(11.0))
        .char_limit(32)
        .desired_width(cell.width());
    let resp = ui.put(cell, edit);
    if std::mem::take(&mut typing.fresh) {
        resp.request_focus();
        return true;
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        return false;
    }
    if resp.lost_focus() {
        if commit(p, typing, selected, end_positions) {
            p.song_rev += 1;
        }
        return false;
    }
    resp.has_focus()
}

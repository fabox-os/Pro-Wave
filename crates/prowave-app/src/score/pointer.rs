//! The pointer in the Score: what egui reports, handed to the studio.
use super::pointer_of as studio;
use crate::model::Project;
use crate::UiState;
use egui::{Rect, Sense, Ui};

/// Applies the pointer and the Delete key to the notes drawn.
pub(super) fn edit(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    (ti, ri): (usize, usize),
    score: Rect,
    t: &studio::Targets,
) {
    let resp = ui.interact(score, ui.scope_id().with(("score", ti, ri)), Sense::click());
    // The selected note's duration bar lies over the staff, so it takes the pointer first.
    if let Some(bar) = t.duration_bar(p, s.score.selected) {
        let ((rt, rr), i) = bar.at;
        if let Some(note) = p.tracks[rt].regions[rr].notes.get_mut(i) {
            let id = ui.scope_id().with(("score_length", rt, rr));
            let painter = ui.painter_at(score);
            let beat_at = |x: f32| bar.beat_at(x);
            if crate::score_edit::duration_bar(
                ui, &painter, note, bar.x, bar.end, bar.y, beat_at, id,
            ) {
                p.song_rev += 1;
            }
        }
    }
    let hovered = ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|pt| score.contains(pt));
    let delete = hovered
        && !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace));
    if delete && studio::delete_selected(p, s) {
        return;
    }
    let Some(pt) = resp.interact_pointer_pos() else {
        return;
    };
    if resp.secondary_clicked() {
        studio::secondary_click(p, s, t, (pt.x, pt.y));
    } else if resp.clicked() {
        studio::click(p, s, t, (pt.x, pt.y), ui.input(|i| i.time));
    }
}

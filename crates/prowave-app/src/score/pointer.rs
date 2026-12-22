//! The pointer in the Score: selecting, adding and deleting notes and signs.
use super::view::Staves;
use super::{fifths, pitch_in_key, staff_of, HALF};
use crate::model::{Note, Project};
use crate::UiState;
use egui::{Pos2, Rect, Sense, Ui};

/// A note head on screen.
pub(super) struct NoteTarget {
    pub region: (usize, usize),
    pub note: usize,
    pub at: Pos2,
    /// Where the region's beat `from` is.
    pub x0: f32,
    pub from: f32,
}

/// A grand staff on screen.
pub(super) struct RowTarget {
    pub rect: Rect,
    pub region: (usize, usize),
    /// Where beat 0 of the region is.
    pub x0: f32,
    /// The last beat of the region on this row.
    pub to: f32,
    pub lay: Staves,
}

pub(super) struct Targets {
    pub heads: Vec<NoteTarget>,
    pub rows: Vec<RowTarget>,
    pub signs: Vec<(Rect, (usize, usize), usize)>,
    pub beat_px: f32,
}

/// Applies the pointer and the Delete key to the notes drawn.
pub(super) fn edit(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    (ti, ri): (usize, usize),
    score: Rect,
    t: &Targets,
) {
    let near = |pt: Pos2| {
        t.heads
            .iter()
            .find(|h| (h.at.x - pt.x).abs() < 8.0 && (h.at.y - pt.y).abs() < HALF + 1.0)
    };
    let resp = ui.interact(score, ui.scope_id().with(("score", ti, ri)), Sense::click());
    // The selected note's duration bar lies over the staff, so it takes the pointer first.
    let selected = s.score.selected;
    if let Some(head) = selected.and_then(|sel| t.heads.iter().find(|h| (h.region, h.note) == sel))
    {
        let (rt, rr) = head.region;
        if let Some(note) = p.tracks[rt].regions[rr].notes.get_mut(head.note) {
            let x_of = |beat: f32| head.x0 + (beat - head.from) * t.beat_px;
            let end = x_of(note.start + note.len);
            let id = ui.scope_id().with(("score_length", rt, rr));
            let beat_at = |x: f32| head.from + (x - head.x0) / t.beat_px;
            let painter = ui.painter_at(score);
            let (x, y) = (head.at.x, head.at.y);
            if crate::score_edit::duration_bar(ui, &painter, note, x, end, y, beat_at, id) {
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
    if let (true, Some((at, i))) = (delete, selected) {
        if remove_note(p, at, i) {
            s.score.selected = None;
        }
        return;
    }
    let Some(pt) = resp.interact_pointer_pos() else {
        return;
    };
    if resp.secondary_clicked() {
        if let Some(h) = near(pt) {
            if remove_note(p, h.region, h.note) {
                s.score.selected = None;
            }
        } else if let Some(&(_, (rt, rr), i)) = t.signs.iter().find(|x| x.0.contains(pt)) {
            let signs = &mut p.tracks[rt].regions[rr].extra.signs;
            if i < signs.len() {
                signs.remove(i);
            }
        }
    } else if resp.clicked() {
        if let Some(h) = near(pt) {
            s.score.selected = Some((h.region, h.note));
            return;
        }
        let Some(row) = t.rows.iter().find(|r| r.rect.contains(pt)) else {
            s.score.selected = None;
            return;
        };
        let beat = (pt.x - row.x0) / t.beat_px;
        let (rt, rr) = row.region;
        let len = p.region_len_beats(&p.tracks[rt].regions[rr]);
        if beat < 0.0 || f64::from(beat) >= len || beat >= row.to {
            s.score.selected = None;
            return;
        }
        let (staff, step) = row.lay.step_at(pt.y);
        let pitch = pitch_in_key(step, fifths(p.key));
        // On the staff it was clicked on, not past the other one's middle C.
        if staff_of(pitch) == staff || pitch == 60 {
            let start = (beat * 2.0).round() / 2.0;
            p.tracks[rt].regions[rr].notes.push(Note {
                start,
                len: 1.0,
                pitch,
                vel: 100,
                ..Default::default()
            });
            let added = p.tracks[rt].regions[rr].notes.len() - 1;
            s.score.selected = Some(((rt, rr), added));
            p.song_rev += 1;
            s.audition.push(crate::piano_roll::Audition::On {
                pitch,
                vel: 100,
                track: rt.min(usize::from(u16::MAX)) as u16,
            });
            s.score_heard = Some((pitch, ui.input(|i| i.time) + 0.3));
        }
    }
}

fn remove_note(p: &mut Project, (t, r): (usize, usize), i: usize) -> bool {
    let notes = &mut p.tracks[t].regions[r].notes;
    let there = i < notes.len();
    if there {
        notes.remove(i);
        p.song_rev += 1;
    }
    there
}

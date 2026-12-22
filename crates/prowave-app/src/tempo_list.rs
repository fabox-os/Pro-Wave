//! The List Editors' Tempo and Signature tabs (Logic: Tempo List and Signature List): one row
//! per change. The + adds one at the playhead, a double-click types a value, dragging a value
//! changes it, and Del removes the selected change (the first one stays).
use egui::{pos2, vec2, Align2, Color32, FontId, Key, Rect, Sense, Stroke, Ui};

use crate::event_list::{position_in, ROW_H};
use crate::event_type::parse_position;
use crate::i18n::tr;
use crate::model::Project;
use crate::widgets::{TEXT, TEXT_DIM};

/// Pixels of dragging that change a value by one step.
const DRAG_PX: f32 = 4.0;
/// The cells' left edges: position, value and curve.
const CELLS: [f32; 3] = [12.0, 150.0, 250.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Tempo,
    Signature,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cell {
    Position,
    Value,
}

#[derive(Default)]
pub struct ChangeList {
    selected: Option<usize>,
    /// The row and cell being typed into, its text, and whether it is yet to be drawn.
    typing: Option<(usize, Cell, String, bool)>,
    /// Pixels dragged and not yet turned into a step.
    rest: f32,
    scroll: f32,
}

/// Where row `i` starts, in beats, and its value as shown.
fn row(p: &Project, kind: Kind, i: usize) -> Option<(f64, String)> {
    match kind {
        Kind::Tempo => {
            let t = *p.tempo_points().get(i)?;
            Some((t.beat, format!("{:.4}", t.bpm)))
        }
        Kind::Signature => {
            let (bar, num, den) = signature(p, i)?;
            Some((p.bar_to_beats(f64::from(bar - 1)), format!("{num}/{den}")))
        }
    }
}

/// Signature row `i`: the 1-based bar it starts at and the signature.
fn signature(p: &Project, i: usize) -> Option<(u32, u8, u8)> {
    match i.checked_sub(1) {
        None => Some((1, p.sig.0, p.sig.1)),
        Some(i) => p.sig_changes.get(i).map(|c| (c.bar, c.num, c.den)),
    }
}

fn count(p: &Project, kind: Kind) -> usize {
    match kind {
        Kind::Tempo => p.tempo_changes.len() + 1,
        Kind::Signature => p.sig_changes.len() + 1,
    }
}

/// Sets the tempo of point `i` (0 is the song's start tempo).
fn set_tempo(p: &mut Project, i: usize, bpm: f32) -> bool {
    if !bpm.is_finite() {
        return false;
    }
    let bpm = bpm.clamp(crate::model::MIN_BPM, crate::model::MAX_BPM);
    let slot = match i.checked_sub(1) {
        None => Some(&mut p.tempo),
        Some(i) => p.tempo_changes.get_mut(i).map(|t| &mut t.bpm),
    };
    let Some(slot) = slot.filter(|s| **s != bpm) else {
        return false;
    };
    *slot = bpm;
    p.song_rev += 1;
    true
}

/// Adds a change at the playhead and returns its row.
fn add(p: &mut Project, kind: Kind) -> Option<usize> {
    let beat = p.position_beats.max(0.0);
    match kind {
        Kind::Tempo => {
            let bpm = p.tempo_at(beat);
            let i = p.add_tempo_change(beat, bpm);
            p.song_rev += 1;
            Some(if i == usize::MAX { 0 } else { i + 1 })
        }
        Kind::Signature => {
            let bar = p.beats_to_bar(beat).floor() as u32 + 1;
            let now = (0..count(p, kind))
                .filter_map(|i| signature(p, i))
                .take_while(|s| s.0 <= bar)
                .last()?;
            if now.0 != bar {
                p.set_signature_from(bar, (now.1, now.2));
            }
            (0..count(p, kind)).find(|&i| signature(p, i).is_some_and(|s| s.0 == bar))
        }
    }
}

fn delete(p: &mut Project, kind: Kind, i: usize) -> bool {
    let Some(at) = i.checked_sub(1) else {
        return false;
    };
    match kind {
        Kind::Tempo => {
            if at >= p.tempo_changes.len() {
                return false;
            }
            p.tempo_changes.remove(at);
            p.song_rev += 1;
            true
        }
        Kind::Signature => match signature(p, i) {
            Some((bar, ..)) => p.remove_signature_at(bar),
            None => false,
        },
    }
}

/// "3/4" as a signature.
fn parse_signature(text: &str) -> Option<(u8, u8)> {
    let (num, den) = text.split_once('/')?;
    let num = num.trim().parse().ok().filter(|n| (1..=99).contains(n))?;
    let den = den.trim().parse().ok()?;
    [1, 2, 4, 8, 16, 32].contains(&den).then_some((num, den))
}

/// Applies typed text to a cell of row `i`; returns the row the change is in afterwards.
fn commit(p: &mut Project, kind: Kind, i: usize, cell: Cell, text: &str) -> Option<usize> {
    match (kind, cell) {
        (Kind::Tempo, Cell::Value) => {
            set_tempo(p, i, text.trim().replace(',', ".").parse().ok()?);
            Some(i)
        }
        (Kind::Tempo, Cell::Position) => {
            let beat = parse_position(p, text)?;
            let point = *p.tempo_changes.get(i.checked_sub(1)?)?;
            if beat <= 0.0 {
                return None;
            }
            p.tempo_changes.remove(i - 1);
            let at = p.add_tempo_change(beat, point.bpm);
            if let Some(moved) = p.tempo_changes.get_mut(at) {
                moved.ramp = point.ramp;
            }
            p.song_rev += 1;
            Some(at + 1)
        }
        (Kind::Signature, Cell::Value) => {
            let bar = signature(p, i)?.0;
            p.set_signature_from(bar, parse_signature(text)?);
            Some(i)
        }
        (Kind::Signature, Cell::Position) => {
            let (old, num, den) = signature(p, i).filter(|_| i > 0)?;
            // A bar number, or a position whose bar is taken.
            let bar = p.beats_to_bar(parse_position(p, text)?).floor() as u32 + 1;
            if bar < 2 || bar == old {
                return None;
            }
            p.remove_signature_at(old);
            p.set_signature_from(bar, (num, den));
            (0..count(p, kind)).find(|&i| signature(p, i).is_some_and(|s| s.0 == bar))
        }
    }
}

/// One step of dragging a row's value.
fn nudge(p: &mut Project, kind: Kind, i: usize, steps: i32) {
    match kind {
        Kind::Tempo => {
            if let Some(t) = p.tempo_points().get(i) {
                set_tempo(p, i, (t.bpm.round() + steps as f32).max(1.0));
            }
        }
        Kind::Signature => {
            if let Some((bar, num, den)) = signature(p, i) {
                let num = (i32::from(num) + steps).clamp(1, 99) as u8;
                p.set_signature_from(bar, (num, den));
            }
        }
    }
}

/// Draws the tab from `top` down.
pub fn show(ui: &mut Ui, p: &mut Project, list: &mut ChangeList, kind: Kind, area: Rect, top: f32) {
    let g = ui.painter_at(area);
    let id = |part: &str, i: usize| egui::Id::unique(("change_list", part, i));
    let left = area.left();
    let font = FontId::proportional(11.5);

    // The add button and the column titles.
    let plus = pos2(left + 16.0, top + 14.0);
    let pressed = ui
        .interact(
            Rect::from_center_size(plus, vec2(20.0, 20.0)),
            id("add", 0),
            Sense::click(),
        )
        .on_hover_text(tr("Add a change at the playhead"))
        .clicked();
    if pressed {
        list.selected = add(p, kind);
    }
    let stroke = Stroke::new(1.4, Color32::from_gray(0xc8));
    g.line_segment([plus + vec2(-5.0, 0.0), plus + vec2(5.0, 0.0)], stroke);
    g.line_segment([plus + vec2(0.0, -5.0), plus + vec2(0.0, 5.0)], stroke);
    let value_title = match kind {
        Kind::Tempo => tr("Tempo"),
        Kind::Signature => tr("Signature"),
    };
    let mut titles = vec![(CELLS[0], tr("Position")), (CELLS[1], value_title)];
    if kind == Kind::Tempo {
        titles.push((CELLS[2], tr("Curve")));
    }
    for (x, title) in titles {
        g.text(
            pos2(left + x, top + 38.0),
            Align2::LEFT_CENTER,
            title,
            font.clone(),
            TEXT_DIM,
        );
    }

    let rows = Rect::from_min_max(pos2(left, top + 48.0), area.max);
    let n = count(p, kind);
    let most = (n as f32 * ROW_H - rows.height() + ROW_H).max(0.0);
    if ui.rect_contains_pointer(rows) {
        list.scroll -= ui.input(|i| i.smooth_scroll_delta.y);
    }
    list.scroll = list.scroll.clamp(0.0, most);
    list.selected = list.selected.filter(|&i| i < n);
    let gl = ui.painter_at(rows);
    let mut typed = None;
    for i in 0..n {
        let Some((beats, value)) = row(p, kind, i) else {
            break;
        };
        let y = rows.top() + i as f32 * ROW_H - list.scroll;
        if y + ROW_H < rows.top() || y > rows.bottom() {
            continue;
        }
        let line = Rect::from_min_size(pos2(left, y), vec2(area.width(), ROW_H));
        if list.selected == Some(i) {
            gl.rect_filled(line, 0.0, Color32::from_rgb(42, 66, 110));
        }
        let ([bar, beat, div], tick) = position_in(p, beats);
        let position = format!("{bar} {beat} {div} {tick}");
        let text = |x: f32, text: &str| {
            gl.text(
                pos2(left + x, y + ROW_H / 2.0),
                Align2::LEFT_CENTER,
                text,
                FontId::monospace(11.0),
                TEXT,
            );
        };
        for (cell, x, width, shown) in [
            (Cell::Position, CELLS[0], 130.0, position),
            (Cell::Value, CELLS[1], 90.0, value),
        ] {
            let r = Rect::from_min_size(pos2(left + x, y), vec2(width, ROW_H));
            let part = match cell {
                Cell::Position => "position",
                Cell::Value => "value",
            };
            let resp = ui.interact(r.intersect(rows), id(part, i), Sense::click_and_drag());
            if resp.clicked() || resp.drag_started() {
                list.selected = Some(i);
                list.rest = 0.0;
            }
            if resp.double_clicked() {
                list.typing = Some((i, cell, shown.clone(), true));
            }
            if cell == Cell::Value && resp.dragged() {
                list.rest -= resp.drag_delta().y;
                let steps = (list.rest / DRAG_PX).trunc();
                list.rest -= steps * DRAG_PX;
                if steps != 0.0 {
                    nudge(p, kind, i, steps as i32);
                }
            }
            match &mut list.typing {
                Some((at, what, text, fresh)) if *at == i && *what == cell => {
                    let edit = egui::TextEdit::singleline(text)
                        .id(id("typing", 0))
                        .font(FontId::monospace(11.0))
                        .char_limit(32)
                        .desired_width(width - 8.0);
                    let field = ui.put(r, edit);
                    if std::mem::take(fresh) {
                        field.request_focus();
                    } else if ui.input(|i| i.key_pressed(Key::Escape)) {
                        typed = Some(None);
                    } else if field.lost_focus() {
                        typed = Some(Some((i, cell, text.clone())));
                    }
                }
                _ => text(x, &shown),
            }
        }
        // The last point has nothing to curve towards.
        if kind == Kind::Tempo && i + 1 < n {
            let ramp = p.tempo_points().get(i).is_some_and(|t| t.ramp);
            let r = Rect::from_min_size(pos2(left + CELLS[2], y), vec2(60.0, ROW_H));
            let resp = ui.interact(r.intersect(rows), id("curve", i), Sense::click());
            if resp.clicked() {
                p.set_tempo_ramp(i, !ramp);
                p.song_rev += 1;
            }
            text(CELLS[2], if ramp { tr("Ramp") } else { tr("Step") });
        }
    }
    if let Some(done) = typed {
        list.typing = None;
        if let Some((i, cell, text)) = done {
            list.selected = commit(p, kind, i, cell, &text).or(list.selected);
        }
    }
    let delete_pressed = ui.rect_contains_pointer(rows)
        && !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace));
    if let Some(i) = list.selected.filter(|_| delete_pressed) {
        if delete(p, kind, i) {
            list.selected = None;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn tempo_changes_are_added_typed_dragged_and_deleted() {
        let mut p = Project::empty();
        p.position_beats = 8.0;
        let i = add(&mut p, Kind::Tempo).unwrap();
        assert_eq!((i, count(&p, Kind::Tempo)), (1, 2));
        assert_eq!(commit(&mut p, Kind::Tempo, i, Cell::Value, "90,5"), Some(1));
        assert_eq!(p.tempo_changes[0].bpm, 90.5);
        nudge(&mut p, Kind::Tempo, 1, 2);
        assert_eq!(p.tempo_changes[0].bpm, 93.0);
        assert_eq!(
            commit(&mut p, Kind::Tempo, 1, Cell::Position, "2 1"),
            Some(1)
        );
        assert_eq!(p.tempo_changes[0].beat, 4.0);
        assert_eq!(commit(&mut p, Kind::Tempo, 0, Cell::Position, "2 1"), None);
        assert_eq!(commit(&mut p, Kind::Tempo, 1, Cell::Value, "fast"), None);
        assert!(!delete(&mut p, Kind::Tempo, 0), "the start tempo stays");
        assert!(delete(&mut p, Kind::Tempo, 1) && p.tempo_changes.is_empty());
    }

    #[test]
    fn signature_changes_are_added_typed_moved_and_deleted() {
        let mut p = Project::empty();
        p.position_beats = 8.0;
        let i = add(&mut p, Kind::Signature).unwrap();
        assert_eq!(signature(&p, i), Some((3, 4, 4)));
        assert_eq!(
            commit(&mut p, Kind::Signature, i, Cell::Value, "7/8"),
            Some(1)
        );
        assert_eq!(signature(&p, 1), Some((3, 7, 8)));
        assert_eq!(commit(&mut p, Kind::Signature, 1, Cell::Value, "7/9"), None);
        assert_eq!(
            commit(&mut p, Kind::Signature, 1, Cell::Position, "5"),
            Some(1)
        );
        assert_eq!(signature(&p, 1), Some((5, 7, 8)));
        assert_eq!(
            commit(&mut p, Kind::Signature, 0, Cell::Position, "5"),
            None
        );
        nudge(&mut p, Kind::Signature, 0, -1);
        assert_eq!(p.sig, (3, 4));
        assert!(!delete(&mut p, Kind::Signature, 0));
        assert!(delete(&mut p, Kind::Signature, 1) && p.sig_changes.is_empty());
    }
}

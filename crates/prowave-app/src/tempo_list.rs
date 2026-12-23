//! The interface of [`prowave_studio::tempo_list`].
pub(crate) use prowave_studio::tempo_list::*;

use crate::event_list::{position_in, ROW_H};
use crate::i18n::tr;
use crate::model::Project;
use crate::widgets::{TEXT, TEXT_DIM};
use egui::{pos2, vec2, Align2, Color32, FontId, Key, Rect, Sense, Stroke, Ui};

/// Pixels of dragging that change a value by one step.
const DRAG_PX: f32 = 4.0;
/// The cells' left edges: position, value and curve.
const CELLS: [f32; 3] = [12.0, 150.0, 250.0];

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

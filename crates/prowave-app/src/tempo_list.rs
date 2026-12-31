//! The tempo list: the Tempo tab of the List Editors (Logic: Tempo List). It lists every tempo
//! point of the Tempo track — the start tempo first — with its position, tempo and curve type.
//! The `+` button adds a tempo change at the playhead (with the tempo in effect there) and
//! starts editing it; a double-click (or right-click > Edit Tempo…) on a tempo edits it in
//! place; right-click set the point's curve (Step or Linear, to the next point) or deletes the
//! change — the first point is the start tempo and cannot be deleted. A click on a row moves
//! the playhead to that point, and the point in effect at the playhead is drawn selected.
use crate::event_list::{position_in, ROW_H};
use crate::i18n::tr;
use crate::model::{Project, MAX_BPM, MIN_BPM};
use crate::widgets::{BLUE, TEXT, TEXT_DIM};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};

const HEAD_BG: Color32 = Color32::from_rgb(45, 45, 45);
const ROW_ALT: Color32 = Color32::from_rgb(38, 38, 38);
/// The columns, from the list's left: the right edge of the position, the left edges of the
/// tempo and of the curve.
const COL_POS: f32 = 104.0;
const COL_TEMPO: f32 = 116.0;
const COL_CURVE: f32 = 236.0;

/// The tempo being edited: its point index and the text so far.
fn edit_id() -> egui::Id {
    egui::Id::unique("tempo_list_edit")
}

/// The text of a position: bar, beat, division and tick.
fn position_text(p: &Project, beats: f64) -> String {
    let ([bar, beat, div], tick) = position_in(p, beats);
    format!("{bar} {beat} {div} {tick}")
}

/// A tempo as the list shows it: whole numbers without a decimal point.
fn tempo_text(bpm: f32) -> String {
    if (bpm.fract()).abs() < 0.05 {
        format!("{bpm:.0}")
    } else {
        format!("{bpm:.1}")
    }
}

/// The point in effect at `beats`: the last point at or before it.
fn point_at(p: &Project, beats: f64) -> usize {
    let points = p.tempo_points();
    points
        .partition_point(|t| t.beat <= beats + 1e-9)
        .saturating_sub(1)
}

/// Sets point `i`'s tempo (0 is the start tempo).
fn set_bpm(p: &mut Project, i: usize, bpm: f32) {
    let bpm = bpm.clamp(MIN_BPM, MAX_BPM);
    if i == 0 {
        p.tempo = bpm;
    } else if let Some(t) = p.tempo_changes.get_mut(i - 1) {
        t.bpm = bpm;
    }
}

/// The header's `+` button: a tempo change at the playhead, then editing it. Returns whether
/// one was added (the point index to edit, if the playhead is past the start).
fn add_at_playhead(p: &mut Project) -> usize {
    let at = p.position_beats.max(0.0);
    let bpm = p.tempo_at(at);
    let change = p.add_tempo_change(at, bpm);
    if change == usize::MAX {
        0
    } else {
        change + 1
    }
}

/// Draws the list below the tabs, in `area` from `top` down.
pub fn show(ui: &mut Ui, p: &mut Project, area: Rect, top: f32) {
    let g = ui.painter_at(area);
    let head = Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), ROW_H + 6.0));
    g.rect_filled(head, 0.0, HEAD_BG);
    let font = FontId::proportional(11.5);
    g.text(
        pos2(area.left() + COL_POS, head.center().y),
        Align2::RIGHT_CENTER,
        tr("Position"),
        font.clone(),
        TEXT_DIM,
    );
    g.text(
        pos2(area.left() + COL_TEMPO, head.center().y),
        Align2::LEFT_CENTER,
        tr("Tempo"),
        font.clone(),
        TEXT_DIM,
    );
    g.text(
        pos2(area.left() + COL_CURVE, head.center().y),
        Align2::LEFT_CENTER,
        tr("Curve"),
        font.clone(),
        TEXT_DIM,
    );

    let points = p.tempo_points();
    let here = point_at(p, p.position_beats);
    let mut editing: Option<(usize, String)> = ui.ctx().data(|d| d.get_temp(edit_id()));
    let mut jump = None;
    let mut start_edit = None;
    let mut delete = None;
    let mut set_curve: Option<(usize, bool)> = None;
    let mut add = false;

    // The Create button, at the header's right (Logic's `+`).
    let create =
        Rect::from_center_size(pos2(head.right() - 20.0, head.center().y), vec2(22.0, 18.0));
    if ui
        .interact(create, egui::Id::unique("tempo_list_add"), Sense::click())
        .on_hover_text(tr("Add Tempo Change"))
        .clicked()
    {
        add = true;
    }
    let st = Stroke::new(1.4, TEXT);
    let c = create.center();
    g.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], st);
    g.line_segment([c + vec2(0.0, -5.0), c + vec2(0.0, 5.0)], st);

    for (i, t) in points.iter().enumerate() {
        let y = head.bottom() + i as f32 * ROW_H;
        let row = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), ROW_H));
        if row.top() > area.bottom() {
            break;
        }
        let selected = here == i;
        g.rect_filled(
            row,
            0.0,
            if selected {
                BLUE
            } else if i % 2 == 1 {
                ROW_ALT
            } else {
                Color32::TRANSPARENT
            },
        );
        g.text(
            pos2(area.left() + COL_POS, row.center().y),
            Align2::RIGHT_CENTER,
            position_text(p, t.beat),
            font.clone(),
            TEXT,
        );
        let editing_this = editing.as_ref().is_some_and(|(r, _)| *r == i);
        if !editing_this {
            g.text(
                pos2(area.left() + COL_TEMPO, row.center().y),
                Align2::LEFT_CENTER,
                tempo_text(t.bpm),
                font.clone(),
                TEXT,
            );
        }
        let curve = if i + 1 < points.len() {
            if t.ramp {
                tr("Linear").to_string()
            } else {
                tr("Step").to_string()
            }
        } else {
            "—".to_string()
        };
        g.text(
            pos2(area.left() + COL_CURVE, row.center().y),
            Align2::LEFT_CENTER,
            curve,
            font.clone(),
            TEXT_DIM,
        );
        let resp = ui.interact(row, egui::Id::unique(("tempo_row", i)), Sense::click());
        // A double-click on the tempo value edits it; elsewhere on the row it only jumps.
        let tempo_cell = Rect::from_min_size(
            pos2(area.left() + COL_TEMPO - 4.0, row.top()),
            vec2(90.0, ROW_H),
        );
        if resp.double_clicked() {
            if resp
                .interact_pointer_pos()
                .is_some_and(|pt| tempo_cell.contains(pt))
            {
                start_edit = Some(i);
            }
        } else if resp.clicked() {
            jump = Some(i);
        }
        let last = i + 1 >= points.len();
        resp.context_menu(|ui| {
            if ui.button(tr("Edit Tempo…")).clicked() {
                start_edit = Some(i);
                ui.close();
            }
            if !last {
                if ui
                    .selectable_label(!t.ramp, format!("{}: {}", tr("Curve"), tr("Step")))
                    .clicked()
                {
                    set_curve = Some((i, false));
                    ui.close();
                }
                if ui
                    .selectable_label(t.ramp, format!("{}: {}", tr("Curve"), tr("Linear")))
                    .clicked()
                {
                    set_curve = Some((i, true));
                    ui.close();
                }
            }
            if i > 0 {
                ui.separator();
                if ui.button(tr("Delete Tempo Change")).clicked() {
                    delete = Some(i);
                    ui.close();
                }
            }
        });
    }

    if add {
        let i = add_at_playhead(p);
        editing = Some((i, tempo_text(p.tempo_points()[i].bpm)));
    }
    if let Some(i) = jump {
        p.position_beats = p.tempo_points()[i].beat;
    }
    if let Some(i) = start_edit {
        editing = Some((i, tempo_text(p.tempo_points()[i].bpm)));
    }
    if let Some((i, ramp)) = set_curve {
        p.set_tempo_ramp(i, ramp);
    }
    if let Some(i) = delete {
        if i > 0 && i <= p.tempo_changes.len() {
            p.tempo_changes.remove(i - 1);
            p.tidy_tempo();
        }
        editing = None;
    }

    // The tempo being edited: a text field over its row.
    if let Some((i, mut text)) = editing.take() {
        let points = p.tempo_points();
        if i < points.len() {
            let row = Rect::from_min_size(
                pos2(
                    area.left() + COL_TEMPO - 2.0,
                    head.bottom() + i as f32 * ROW_H,
                ),
                vec2(90.0, ROW_H),
            );
            let edit = ui.put(
                row,
                egui::TextEdit::singleline(&mut text).font(FontId::proportional(11.5)),
            );
            edit.request_focus();
            let (enter, escape) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Enter),
                    i.key_pressed(egui::Key::Escape),
                )
            });
            if enter || (edit.lost_focus() && !escape) {
                if let Ok(bpm) = text.trim().parse::<f32>() {
                    if bpm.is_finite() {
                        set_bpm(p, i, bpm);
                    }
                }
            } else if !escape {
                editing = Some((i, text));
            }
        }
    }
    ui.ctx().data_mut(|d| match editing {
        Some(r) => {
            d.insert_temp(edit_id(), r);
        }
        None => d.remove::<(usize, String)>(edit_id()),
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn project() -> Project {
        let mut p = Project::empty();
        p.tempo = 120.0;
        p.add_tempo_change(16.0, 90.0);
        p.add_tempo_change(32.0, 140.0);
        p.set_tempo_ramp(1, true);
        p
    }

    #[test]
    fn tempos_read_as_their_position_and_value() {
        let p = project();
        assert_eq!(position_text(&p, 0.0), "1 1 1 1");
        assert_eq!(position_text(&p, 16.0), "5 1 1 1");
        assert_eq!(tempo_text(120.0), "120");
        assert_eq!(tempo_text(90.5), "90.5");
        assert_eq!(point_at(&p, 0.0), 0);
        assert_eq!(point_at(&p, 15.9), 0);
        assert_eq!(point_at(&p, 16.0), 1);
        assert_eq!(point_at(&p, 100.0), 2);
    }

    #[test]
    fn editing_and_deleting_a_point_and_adding_at_the_playhead() {
        let mut p = project();
        // Edit the second point, and the start tempo through point 0.
        set_bpm(&mut p, 1, 95.0);
        assert_eq!(p.tempo_changes[0].bpm, 95.0);
        set_bpm(&mut p, 0, 2000.0);
        assert_eq!(p.tempo, MAX_BPM, "clamped to Logic's range");
        // The curve toggle.
        p.set_tempo_ramp(1, false);
        assert!(!p.tempo_changes[0].ramp);
        p.set_tempo_ramp(1, true);
        assert!(p.tempo_changes[0].ramp);
        // Add at the playhead: the tempo in effect there, then edit it afresh.
        p.position_beats = 24.0;
        let expect = p.tempo_at(24.0);
        let i = add_at_playhead(&mut p);
        assert_eq!(i, 2);
        assert_eq!(p.tempo_changes[1].beat, 24.0);
        assert_eq!(p.tempo_changes[1].bpm, expect);
        // Delete it again, as the list's menu does.
        p.tempo_changes.remove(i - 1);
        p.tidy_tempo();
        assert_eq!(p.tempo_changes.len(), 2);
        assert_eq!(p.tempo_points().len(), 3);
    }

    #[test]
    fn a_click_moves_the_playhead_to_the_point() {
        let mut p = project();
        let ctx = egui::Context::default();
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(330.0, 400.0));
        let row_y = ROW_H + 6.0 + ROW_H + ROW_H / 2.0;
        let run = |events: Vec<egui::Event>, p: &mut Project| {
            let input = egui::RawInput {
                screen_rect: Some(area),
                events,
                ..egui::RawInput::default()
            };
            let mut out = ctx.run_ui(input, |ui| show(ui, p, area, 0.0));
            out.textures_delta.clear();
        };
        run(vec![], &mut p);
        let at = pos2(40.0, row_y);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run(vec![egui::Event::PointerMoved(at)], &mut p);
        run(vec![button(true)], &mut p);
        run(vec![button(false)], &mut p);
        assert_eq!(p.position_beats, 16.0, "the second point's beat");
    }
}

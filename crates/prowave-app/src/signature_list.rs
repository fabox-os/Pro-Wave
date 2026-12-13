//! The signature list: the Signature tab of the List Editors (Logic: Signature List). It lists
//! every time signature change of the song — the first bar's signature first — with its position
//! and value. The `+` button creates a signature change at the playhead's bar and opens its
//! editor; a double-click (or right-click > Edit Signature…) on a value edits the numerator and
//! denominator; right-click deletes a change — bar 1's signature is the song's own and cannot be
//! deleted. A click on a row moves the playhead to that bar, and the signature in effect at the
//! playhead is drawn selected.
use crate::event_list::{position_in, ROW_H};
use crate::i18n::tr;
use crate::model::{Project, SIGNATURE_DENOMINATORS};
use crate::widgets::{BLUE, TEXT, TEXT_DIM};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};

const HEAD_BG: Color32 = Color32::from_rgb(45, 45, 45);
const ROW_ALT: Color32 = Color32::from_rgb(38, 38, 38);
/// The columns, from the list's left: the right edge of the position, the left edges of the
/// type and of the value.
const COL_POS: f32 = 104.0;
const COL_TYPE: f32 = 116.0;
const COL_VALUE: f32 = 236.0;

/// One row: the 1-based bar it starts at and its signature. Bar 1 is the song's own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Row {
    bar: u32,
    num: u8,
    den: u8,
}

fn rows(p: &Project) -> Vec<Row> {
    std::iter::once(Row {
        bar: 1,
        num: p.sig.0,
        den: p.sig.1,
    })
    .chain(p.sig_changes.iter().map(|c| Row {
        bar: c.bar,
        num: c.num,
        den: c.den,
    }))
    .collect()
}

/// The signature being edited: its 1-based bar.
fn edit_id() -> egui::Id {
    egui::Id::unique("signature_list_edit")
}

/// The text of a position given in beats: bar, beat, division and tick.
fn position_text(p: &Project, beats: f64) -> String {
    let ([bar, beat, div], tick) = position_in(p, beats);
    format!("{bar} {beat} {div} {tick}")
}

/// The row in effect at `beats`: the last row whose bar has started.
fn row_at(p: &Project, beats: f64) -> usize {
    let bar0 = p.beats_to_bar(beats).floor().max(0.0) as u32;
    rows(p)
        .partition_point(|r| r.bar - 1 <= bar0)
        .saturating_sub(1)
}

/// The beats a 1-based `bar` starts at.
fn bar_beats(p: &Project, bar: u32) -> f64 {
    p.bar_to_beats((bar - 1) as f64)
}

/// Creates a signature change at the playhead's bar (or edits the one already there) and
/// returns its bar.
fn add_at_playhead(p: &mut Project) -> u32 {
    let bar = (p.beats_to_bar(p.position_beats).floor().max(0.0) as u32) + 1;
    let sig = p.signature_of_bar(bar - 1);
    p.set_signature_from(bar, sig);
    bar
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
        pos2(area.left() + COL_TYPE, head.center().y),
        Align2::LEFT_CENTER,
        tr("Type"),
        font.clone(),
        TEXT_DIM,
    );
    g.text(
        pos2(area.left() + COL_VALUE, head.center().y),
        Align2::LEFT_CENTER,
        tr("Value"),
        font.clone(),
        TEXT_DIM,
    );

    let list = rows(p);
    let here = row_at(p, p.position_beats);
    let mut jump = None;
    let mut edit_bar: Option<u32> = ui.ctx().data(|d| d.get_temp(edit_id()));
    let mut delete = None;
    let mut add = false;

    // The Create button, at the header's right (Logic's `+`).
    let create =
        Rect::from_center_size(pos2(head.right() - 20.0, head.center().y), vec2(22.0, 18.0));
    if ui
        .interact(
            create,
            egui::Id::unique("signature_list_add"),
            Sense::click(),
        )
        .on_hover_text(tr("Add Signature Change"))
        .clicked()
    {
        add = true;
    }
    let st = Stroke::new(1.4, TEXT);
    let c = create.center();
    g.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], st);
    g.line_segment([c + vec2(0.0, -5.0), c + vec2(0.0, 5.0)], st);

    for (i, r) in list.iter().enumerate() {
        let y = head.bottom() + i as f32 * ROW_H;
        let row = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), ROW_H));
        if row.top() > area.bottom() {
            break;
        }
        g.rect_filled(
            row,
            0.0,
            if here == i {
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
            position_text(p, bar_beats(p, r.bar)),
            font.clone(),
            TEXT,
        );
        g.text(
            pos2(area.left() + COL_TYPE, row.center().y),
            Align2::LEFT_CENTER,
            tr("Time"),
            font.clone(),
            TEXT_DIM,
        );
        g.text(
            pos2(area.left() + COL_VALUE, row.center().y),
            Align2::LEFT_CENTER,
            format!("{}/{}", r.num, r.den),
            font.clone(),
            TEXT,
        );
        let resp = ui.interact(row, egui::Id::unique(("signature_row", i)), Sense::click());
        if resp.double_clicked() {
            let value_cell = Rect::from_min_size(
                pos2(area.left() + COL_VALUE - 4.0, row.top()),
                vec2(90.0, ROW_H),
            );
            if resp
                .interact_pointer_pos()
                .is_some_and(|pt| value_cell.contains(pt))
            {
                edit_bar = Some(r.bar);
            }
        } else if resp.clicked() {
            jump = Some(r.bar);
        }
        resp.context_menu(|ui| {
            if ui.button(tr("Edit Signature…")).clicked() {
                edit_bar = Some(r.bar);
                ui.close();
            }
            if r.bar > 1 {
                ui.separator();
                if ui.button(tr("Delete Signature Change")).clicked() {
                    delete = Some(r.bar);
                    ui.close();
                }
            }
        });
    }

    if add {
        edit_bar = Some(add_at_playhead(p));
    }
    if let Some(bar) = jump {
        p.position_beats = bar_beats(p, bar);
    }
    if let Some(bar) = delete {
        p.remove_signature_at(bar);
        if edit_bar == Some(bar) {
            edit_bar = None;
        }
    }

    // The signature being edited: numerator and denominator under its row.
    if let Some(bar) = edit_bar {
        let (num, den) = p.signature_of_bar(bar - 1);
        let (mut new_num, mut new_den) = (num, den);
        let y = head.bottom()
            + rows(p).iter().position(|r| r.bar == bar).unwrap_or(0) as f32 * ROW_H;
        let mut close = false;
        let area = egui::Area::new(egui::Id::unique("signature_list_editor"))
            .fixed_pos(pos2(area.left() + COL_VALUE - 4.0, y + ROW_H + 2.0))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut new_num).range(1..=99).speed(0.1));
                        ui.label("/");
                        for d in SIGNATURE_DENOMINATORS {
                            if ui.selectable_label(new_den == d, d.to_string()).clicked() {
                                new_den = d;
                            }
                        }
                        if ui.button("OK").clicked() {
                            close = true;
                        }
                    });
                });
            });
        let (escape, enter) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Enter),
            )
        });
        let clicked_away = ui.input(|i| i.pointer.any_pressed())
            && !ui
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|pt| area.response.rect.contains(pt));
        if (new_num, new_den) != (num, den) {
            p.set_signature_from(bar, (new_num, new_den));
        }
        if close || escape || enter || clicked_away {
            edit_bar = None;
        }
    }
    ui.ctx().data_mut(|d| match edit_bar {
        Some(bar) => {
            d.insert_temp(edit_id(), bar);
        }
        None => d.remove::<u32>(edit_id()),
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn project() -> Project {
        let mut p = Project::empty();
        p.sig = (4, 4);
        p.set_signature_from(9, (3, 4));
        p.set_signature_from(17, (6, 8));
        p
    }

    #[test]
    fn rows_start_with_the_songs_signature_and_the_matching_one_is_selected() {
        let p = project();
        let list = rows(&p);
        assert_eq!(list.len(), 3);
        assert_eq!(
            list[0],
            Row {
                bar: 1,
                num: 4,
                den: 4
            }
        );
        assert_eq!(
            list[1],
            Row {
                bar: 9,
                num: 3,
                den: 4
            }
        );
        assert_eq!(row_at(&p, 0.0), 0);
        // Bar 9 starts after 8 bars of 4/4 = 32 beats; bar 17 after 8 bars of 3/4 more.
        assert_eq!(bar_beats(&p, 9), 32.0);
        assert_eq!(row_at(&p, 31.9), 0);
        assert_eq!(row_at(&p, 32.0), 1);
        assert_eq!(row_at(&p, 55.9), 1);
        assert_eq!(row_at(&p, 56.0), 2);
        assert_eq!(position_text(&p, bar_beats(&p, 9)), "9 1 1 1");
    }

    #[test]
    fn adding_at_the_playhead_and_editing_and_deleting_a_change() {
        let mut p = project();
        // Playhead in bar 5 (0-based 4): a new change there carries 4/4, bar 5.
        p.position_beats = 16.0;
        assert_eq!(add_at_playhead(&mut p), 5);
        assert_eq!(p.sig_changes.len(), 3);
        assert!(p
            .sig_changes
            .iter()
            .any(|c| c.bar == 5 && (c.num, c.den) == (4, 4)));
        // Editing it; and the first bar's signature through the model.
        assert!(p.set_signature_from(5, (7, 8)));
        assert_eq!(p.signature_of_bar(4), (7, 8));
        assert!(p.set_signature_from(1, (5, 4)));
        assert_eq!(p.sig, (5, 4));
        // Deleting a change; bar 1 has none to delete.
        assert!(p.remove_signature_at(5));
        assert!(!p.remove_signature_at(1));
        assert_eq!(rows(&p).len(), 3);
    }

    #[test]
    fn a_click_moves_the_playhead_to_the_bar() {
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
        assert_eq!(p.position_beats, 32.0, "bar 9 starts at beat 32");
    }
}

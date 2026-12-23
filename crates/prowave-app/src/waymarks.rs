//! Waymarks, the marker list: the Marker tab of the List Editors. It lists every marker of the
//! song with its position, name and length (up to the next marker; the last one runs to the end
//! of the last region). A click on a row moves the playhead to the marker, as a click on the
//! Marker track does, and the marker at the playhead is the one drawn selected; a double-click
//! renames the marker in place (Return keeps the name, Escape leaves it); right-click for Rename
//! Marker and Delete Marker.
use crate::egui_edge::ToColor32;
use crate::event_list::{length_parts, position_in, ROW_H};
use crate::i18n::tr;
use crate::model::Project;
use crate::widgets::{BLUE, TEXT, TEXT_DIM};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Ui};

const HEAD_BG: Color32 = Color32::from_rgb(45, 45, 45);
const ROW_ALT: Color32 = Color32::from_rgb(38, 38, 38);
/// The columns, from the list's left: the right edge of the position, the left edges of the
/// name and of the length.
const COL_POS: f32 = 104.0;
const COL_NAME: f32 = 116.0;
const COL_LEN: f32 = 236.0;

/// The marker being renamed: its index and the text so far.
fn rename_id() -> egui::Id {
    egui::Id::unique("waymarks_rename")
}

/// The song's end, in quarter notes: where the last region ends.
fn song_end(p: &Project) -> f64 {
    p.tracks
        .iter()
        .flat_map(|t| t.regions.iter())
        .map(|r| p.region_end_beats(r))
        .fold(0.0, f64::max)
}

/// The length of marker `i`: to the next marker, the last one to the end of the song.
fn length_of(p: &Project, i: usize) -> f64 {
    let end = p.markers.get(i + 1).map_or_else(|| song_end(p), |m| m.beat);
    (end - p.markers[i].beat).max(0.0)
}

/// The text of a position: bar, beat, division and tick.
fn position_text(p: &Project, beats: f64) -> String {
    let ([bar, beat, div], tick) = position_in(p, beats);
    format!("{bar} {beat} {div} {tick}")
}

/// The text of a length: bars, beats, divisions and ticks, counted from zero.
fn length_text(p: &Project, beats: f64, at: f64) -> String {
    let l = length_parts(beats, p.bar_len_at(at));
    format!("{} {} {} {}", l[0], l[1], l[2], l[3])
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
        pos2(area.left() + COL_NAME, head.center().y),
        Align2::LEFT_CENTER,
        tr("Name"),
        font.clone(),
        TEXT_DIM,
    );
    g.text(
        pos2(area.left() + COL_LEN, head.center().y),
        Align2::LEFT_CENTER,
        tr("Length"),
        font.clone(),
        TEXT_DIM,
    );

    let mut renaming: Option<(usize, String)> = ui.ctx().data(|d| d.get_temp(rename_id()));
    let here = p.marker_at(p.position_beats);
    let mut jump = None;
    let mut delete = None;
    let mut start_rename = None;
    for i in 0..p.markers.len() {
        let y = head.bottom() + i as f32 * ROW_H;
        let row = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), ROW_H));
        if row.top() > area.bottom() {
            break;
        }
        let m = &p.markers[i];
        let selected = here == Some(i);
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
        g.rect_filled(
            Rect::from_min_size(row.left_top() + vec2(3.0, 4.0), vec2(5.0, ROW_H - 8.0)),
            1.0,
            m.color.color32(),
        );
        g.text(
            pos2(area.left() + COL_POS, row.center().y),
            Align2::RIGHT_CENTER,
            position_text(p, m.beat),
            font.clone(),
            TEXT,
        );
        if renaming.as_ref().is_some_and(|(r, _)| *r == i) {
            // The text field is drawn over the row below, after the loop.
        } else {
            g.text(
                pos2(area.left() + COL_NAME, row.center().y),
                Align2::LEFT_CENTER,
                &m.name,
                font.clone(),
                TEXT,
            );
        }
        g.text(
            pos2(area.left() + COL_LEN, row.center().y),
            Align2::LEFT_CENTER,
            length_text(p, length_of(p, i), m.beat),
            font.clone(),
            TEXT,
        );
        let resp = ui.interact(row, egui::Id::unique(("waymarks_row", i)), Sense::click());
        if resp.double_clicked() {
            start_rename = Some(i);
        } else if resp.clicked() {
            jump = Some(i);
        }
        resp.context_menu(|ui| {
            if ui.button(tr("Rename Marker")).clicked() {
                start_rename = Some(i);
                ui.close();
            }
            if ui.button(tr("Delete Marker")).clicked() {
                delete = Some(i);
                ui.close();
            }
        });
    }
    if let Some(i) = jump {
        p.position_beats = p.markers[i].beat;
    }
    if let Some(i) = start_rename {
        renaming = Some((i, p.markers[i].name.clone()));
    }
    if let Some(i) = delete {
        p.markers.remove(i);
        renaming = None;
    }
    // The name being edited: a text field over the row.
    if let Some((i, mut text)) = renaming.take() {
        if i < p.markers.len() {
            let row = Rect::from_min_size(
                pos2(
                    area.left() + COL_NAME - 2.0,
                    head.bottom() + i as f32 * ROW_H,
                ),
                vec2(COL_LEN - COL_NAME - 8.0, ROW_H),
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
                let name = text.trim();
                if !name.is_empty() {
                    p.markers[i].name = name.to_string();
                }
            } else if !escape {
                renaming = Some((i, text));
            }
        }
    }
    ui.ctx().data_mut(|d| match renaming {
        Some(r) => {
            d.insert_temp(rename_id(), r);
        }
        None => d.remove::<(usize, String)>(rename_id()),
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn project() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.markers.clear();
        p.add_marker(0.0);
        p.add_marker(8.0);
        p.add_marker(16.0);
        p
    }

    #[test]
    fn a_marker_runs_to_the_next_and_the_last_to_the_end_of_the_song() {
        let mut p = project();
        assert_eq!(length_of(&p, 0), 8.0);
        assert_eq!(length_of(&p, 1), 8.0);
        // No region yet: the last marker has no length.
        assert_eq!(length_of(&p, 2), 0.0);
        p.add_track(crate::model::TrackKind::Instrument);
        let ri = p.add_empty_region(0, 6.0).unwrap();
        p.tracks[0].regions[ri].len_bars = 4.0;
        let end = p.region_end_beats(&p.tracks[0].regions[ri]);
        assert!(end > 16.0);
        assert_eq!(length_of(&p, 2), end - 16.0);
    }

    #[test]
    fn positions_and_lengths_read_as_bar_beat_division_tick() {
        let p = project();
        assert_eq!(position_text(&p, 0.0), "1 1 1 1");
        assert_eq!(position_text(&p, 8.0), "3 1 1 1");
        assert_eq!(length_text(&p, 8.0, 0.0), "2 0 0 0");
        assert_eq!(length_text(&p, 1.25, 0.0), "0 1 1 0");
    }

    #[test]
    fn a_click_moves_the_playhead_to_the_marker_and_the_marker_at_it_is_selected() {
        let mut p = project();
        let ctx = egui::Context::default();
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(330.0, 400.0));
        let row_y = ROW_H + 6.0 + ROW_H + ROW_H / 2.0;
        // Frame 1: nothing pressed. Then a click on the second row.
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
        assert_eq!(p.position_beats, 8.0, "the second marker's beat");
        assert_eq!(p.marker_at(p.position_beats), Some(1));
    }
}

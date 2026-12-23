//! Show Inactive Track Alternatives: the versions of a track that are not playing, one lane
//! each under its row. A click on a lane plays that version instead.
use crate::egui_edge::ToColor32;
use crate::i18n::{tr, trf};
use crate::model::{Project, Track};
use crate::note_lines::draw_note_lines;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Rect, Sense, Stroke, StrokeKind, Ui};

pub(crate) const LANE_H: f32 = 22.0;

/// The extra height of a track's row for its listed versions.
pub(crate) fn lanes_height(t: &Track) -> f32 {
    if t.extra.show_alternatives {
        t.extra.alternatives.len() as f32 * LANE_H
    } else {
        0.0
    }
}

/// Draws track `i`'s lanes at the bottom of its row (`lanes` is the area of all the lanes,
/// `bottom` the bottom of the row on screen).
pub(crate) fn show(
    ui: &Ui,
    g: &Painter,
    p: &mut Project,
    i: usize,
    (lanes, bottom): (Rect, f32),
    x_of: &impl Fn(f64) -> f32,
) {
    let count = p.tracks[i].extra.alternatives.len();
    if !p.tracks[i].extra.show_alternatives || count == 0 {
        return;
    }
    let top = bottom - count as f32 * LANE_H;
    let mut clicked = None;
    for (k, version) in p.tracks[i].extra.alternatives.iter().enumerate() {
        let lane = Rect::from_min_size(
            pos2(lanes.left(), top + k as f32 * LANE_H),
            vec2(lanes.width(), LANE_H - 1.0),
        );
        let seen = lane.intersect(lanes);
        if seen.height() <= 0.0 {
            continue;
        }
        let g = g.with_clip_rect(lanes);
        g.rect_filled(lane, 0.0, Color32::from_black_alpha(60));
        for r in &version.regions {
            let start = p.region_start_beats(r);
            let full = Rect::from_min_max(
                pos2(x_of(start), lane.top() + 2.0),
                pos2(x_of(start + p.region_len_beats(r)), lane.bottom() - 2.0),
            );
            if !full.intersects(lanes) {
                continue;
            }
            let color = p.tracks[i].color.color32().gamma_multiply(0.45);
            g.rect_filled(full, 3.0, color);
            g.rect_stroke(
                full,
                3.0,
                Stroke::new(1.0, Color32::from_gray(0x70)),
                StrokeKind::Inside,
            );
            let beat_px = x_of(1.0) - x_of(0.0);
            let notes = r.notes.iter();
            draw_note_lines(
                &g,
                full,
                full.left(),
                beat_px,
                notes,
                36.0,
                96.0,
                Color32::WHITE,
            );
        }
        g.text(
            pos2(lanes.left() + 6.0, lane.center().y),
            Align2::LEFT_CENTER,
            trf("Alternative {}", &[&version.name]),
            FontId::proportional(11.0),
            Color32::from_gray(0xd0),
        );
        let id = egui::Id::unique(("track_alternative", i, k));
        let response = ui.interact(seen, id, Sense::click());
        if response
            .on_hover_text(tr("Click to play this alternative"))
            .clicked()
        {
            clicked = Some(k);
        }
    }
    if let Some(k) = clicked {
        p.activate_alternative(i, k);
    }
}

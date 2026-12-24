//! The Tempo track (Logic Pro: Global Tracks > Tempo), shown above the tracks with Track > Show
//! Tempo Track. Each point is a tempo change that holds until the next one, or, with a tempo
//! curve, moves in a straight line to it; the first point is the tempo at the start of the song.
//!
//! - Double-click an empty spot: new tempo change there (snapped to the grid).
//! - Drag a point: up/down changes its tempo, left/right moves it (not past its neighbours).
//! - Right-click a point > Ramp to Next Tempo Change / Hold Tempo Until Next Change: makes the
//!   tempo curve to the next point, or hold.
//! - Double-click a point, or right-click > Delete Tempo Change: removes it.
use crate::i18n::tr;
use crate::model::Project;
use crate::widgets::{context_click, context_menu};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Shape, Stroke, Ui};
use prowave_studio::global_tracks::GlobalView;
use prowave_studio::tempo_track::{self as tempo, Scale};

/// Height of the Tempo track, in points.
pub const HEIGHT: f32 = 46.0;

const LINE: Color32 = Color32::from_rgb(0x5f, 0xc8, 0x6a);
const FILL: Color32 = Color32::from_rgba_premultiplied(0x18, 0x34, 0x1b, 0x60);
const BG: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
const HEADER_BG: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);

/// The id of the handle of point `i`.
fn point_id(i: usize) -> egui::Id {
    egui::Id::unique(("tempo_point", i))
}

/// Draws the Tempo track's `header` and `lane` and handles its editing. `x_of` / `beat_of`
/// convert between beats and screen x as in the Tracks area; `snap` snaps a position.
pub fn show(
    ui: &Ui,
    p: &mut Project,
    view: &mut GlobalView,
    header: Rect,
    lane: Rect,
    x_of: impl Fn(f64) -> f32,
    beat_of: impl Fn(f32) -> f64,
    snap: &dyn Fn(f64) -> f64,
) {
    // Keep the range still while a point is dragged, so the point stays under the pointer.
    let dragging = view
        .tempo_drag
        .is_some_and(|i| ui.ctx().dragged_id().is_some_and(|d| d == point_id(i)));
    let r = view.tempo_range(p, dragging);
    let scale = Scale {
        top: lane.top(),
        height: lane.height(),
        range: r,
    };

    // ---- header
    let gh = ui.painter_at(header);
    gh.rect_filled(header, 0.0, HEADER_BG);
    gh.line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x22)),
    );
    gh.text(
        pos2(header.left() + 12.0, header.center().y - 7.0),
        Align2::LEFT_CENTER,
        tr("Tempo"),
        FontId::proportional(13.0),
        Color32::from_gray(0xdc),
    );
    gh.text(
        pos2(header.left() + 12.0, header.center().y + 9.0),
        Align2::LEFT_CENTER,
        format!("{:.1} bpm", p.tempo_at(p.position_beats)),
        FontId::proportional(11.0),
        LINE,
    );
    gh.text(
        pos2(header.right() - 10.0, header.center().y),
        Align2::RIGHT_CENTER,
        format!("{:.0}–{:.0}", r.0, r.1),
        FontId::proportional(10.0),
        Color32::from_gray(0x8a),
    );

    // ---- lane: double-click an empty spot to add a tempo change
    let g = ui.painter_at(lane);
    g.rect_filled(lane, 0.0, BG);
    let lane_resp = ui.interact(lane, egui::Id::unique("tempo_track_lane"), Sense::click());
    if lane_resp.double_clicked() {
        if let Some(pt) = lane_resp.interact_pointer_pos() {
            p.add_tempo_change(snap(beat_of(pt.x)), scale.bpm_of(pt.y));
        }
    }

    // ---- the tempo line: each tempo holds until the next change, or on a tempo curve moves
    // in a straight line to it
    let all = p.tempo_points();
    let points: Vec<(f64, f32)> = all.iter().map(|t| (t.beat, t.bpm)).collect();
    let mut line = Vec::with_capacity(points.len() * 2 + 1);
    // Each segment's fill is one convex piece: a rectangle for a step, a trapezoid for a curve.
    for (i, &(beat, bpm)) in points.iter().enumerate() {
        let y = scale.y_of(bpm);
        let x0 = x_of(beat);
        let a = pos2(x0, y);
        line.push(a);
        let (end, end_y) = match points.get(i + 1) {
            Some(&(b, next_bpm)) if all[i].ramp => (x_of(b), scale.y_of(next_bpm)),
            Some(&(b, _)) => (x_of(b), y),
            None => (lane.right() + 1.0, y),
        };
        let b = pos2(end, end_y);
        // A step is two points at the same height; a curve goes straight to the next point,
        // which pushes its own start.
        if end_y == y {
            line.push(b);
        }
        // Only the stretches in view are filled.
        if b.x < lane.left() || a.x > lane.right() {
            continue;
        }
        g.add(Shape::convex_polygon(
            vec![a, b, pos2(b.x, lane.bottom()), pos2(a.x, lane.bottom())],
            FILL,
            Stroke::NONE,
        ));
    }
    g.add(Shape::line(line, Stroke::new(1.5, LINE)));

    // ---- points
    let mut delete = None;
    let mut ramp_change = None;
    for (i, &(beat, bpm)) in points.iter().enumerate() {
        let at = pos2(x_of(beat), scale.y_of(bpm));
        if at.x < lane.left() - 6.0 || at.x > lane.right() + 6.0 {
            continue;
        }
        let hit = Rect::from_center_size(at, vec2(12.0, 12.0));
        let resp = ui.interact(hit, point_id(i), Sense::click_and_drag());
        if resp.drag_started() {
            view.tempo_drag = Some(i);
        }
        if resp.dragged() {
            if let Some(pt) = resp.interact_pointer_pos() {
                let bpm = scale.bpm_of(pt.y);
                tempo::drag_point(p, &all, i, snap(beat_of(pt.x)), bpm);
            }
        }
        if resp.drag_stopped() {
            p.tidy_tempo();
        }
        if i > 0 && resp.double_clicked() {
            delete = Some(i - 1);
        }
        let has_next = i + 1 < points.len();
        let ramps = all[i].ramp;
        context_menu(&resp, |ui| {
            if has_next {
                let text = if ramps {
                    tr("Hold Tempo Until Next Change")
                } else {
                    tr("Ramp to Next Tempo Change")
                };
                if ui.button(text).clicked() {
                    ramp_change = Some((i, !ramps));
                    ui.close();
                }
            }
            if i > 0 && ui.button(tr("Delete Tempo Change")).clicked() {
                delete = Some(i - 1);
                ui.close();
            }
        });
        let hot = resp.hovered() || resp.dragged() || context_click(&resp);
        g.circle_filled(at, if hot { 4.5 } else { 3.5 }, LINE);
        if hot || resp.dragged() {
            g.text(
                at + vec2(6.0, -4.0),
                Align2::LEFT_BOTTOM,
                format!("{bpm:.0}"),
                FontId::proportional(11.0),
                Color32::WHITE,
            );
        }
    }
    if let Some((i, ramp)) = ramp_change {
        p.set_tempo_ramp(i, ramp);
    }
    if let Some(i) = delete {
        tempo::delete(p, i);
    }

    // ---- playhead
    let x = x_of(p.position_beats);
    if x >= lane.left() && x <= lane.right() {
        g.line_segment(
            [pos2(x, lane.top()), pos2(x, lane.bottom())],
            Stroke::new(1.0, Color32::WHITE),
        );
    }
    g.line_segment(
        [lane.left_bottom(), lane.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x1a)),
    );
}

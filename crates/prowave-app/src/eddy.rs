//! Eddy, region loops (the Loop tool on the upper half of a region's right edge). Dragging there
//! to the right repeats the region after its end, up to where the pointer is let go (snapped);
//! dragging back to the left shortens the loop, and back to the region's end takes it off. The
//! repeats are stored as one length on the region (`RegionParams::loop_beats`) and played from
//! `Project::loop_repeats`. The lower half of the edge keeps shortening and lengthening the
//! region itself.
use crate::model::Project;
use crate::widgets::TEXT;
use egui::{pos2, Id, Painter, Rect, Sense, Stroke, Ui};

/// Width of the loop handle at the end of a region or of its loop, in points.
const HANDLE_W: f32 = 5.0;

/// The loop handle of region `at` (track, region) drawn in `full`: the upper half of the right
/// edge of the region, or of its loop when it has one. Returns whether a loop drag ended this
/// frame (the song changed).
#[allow(clippy::too_many_arguments)]
pub fn handle(
    ui: &Ui,
    p: &mut Project,
    at: (usize, usize),
    full: Rect,
    lanes: Rect,
    id: Id,
    x_of: &impl Fn(f64) -> f32,
    beat_of: &impl Fn(f32) -> f64,
    snap_pos: &impl Fn(f64) -> f64,
) -> bool {
    let Some(region) = p.tracks.get(at.0).and_then(|t| t.regions.get(at.1)) else {
        return false;
    };
    let end = p.region_end_beats(region);
    let x = x_of(p.region_loop_end_beats(region));
    let grip = Rect::from_min_max(pos2(x - HANDLE_W, full.top()), pos2(x, full.center().y))
        .intersect(lanes);
    if grip.width() <= 0.0 || grip.height() <= 0.0 {
        return false;
    }
    let resp = ui.interact(grip, id, Sense::drag());
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Alias);
    }
    if let (true, Some(pt)) = (resp.dragged(), resp.interact_pointer_pos()) {
        let beats = (snap_pos(beat_of(pt.x)) - end).max(0.0) as f32;
        p.tracks[at.0].regions[at.1].params.loop_beats = beats;
    }
    resp.drag_stopped()
}

/// How many quarter notes there are from the end of region `r` of track `t` to the next
/// region on the track, or to the end of the song: what Loop fills.
pub(crate) fn room(p: &Project, t: usize, r: usize) -> f32 {
    let Some(track) = p.tracks.get(t) else {
        return 0.0;
    };
    let Some(region) = track.regions.get(r) else {
        return 0.0;
    };
    let end = p.region_end_beats(region);
    let next = track
        .regions
        .iter()
        .map(|other| p.region_start_beats(other))
        .filter(|&start| start >= end - 1e-6)
        .fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.min(b))));
    let to = next.unwrap_or_else(|| crate::render_queue::song_end(p));
    (to - end).max(0.0) as f32
}

/// The shading of a loop's repeats and a mark where each repeat begins: a seam down the region's
/// height with a notch at the top.
pub fn draw_repeats(
    g: &Painter,
    p: &Project,
    at: (usize, usize),
    full: Rect,
    x_of: &impl Fn(f64) -> f32,
) {
    let Some(region) = p.tracks.get(at.0).and_then(|t| t.regions.get(at.1)) else {
        return;
    };
    let repeats = p.loop_repeats(region);
    if repeats.is_empty() {
        return;
    }
    let end_x = x_of(p.region_loop_end_beats(region));
    let from = x_of(p.region_end_beats(region));
    let shade = Rect::from_min_max(pos2(from, full.top()), pos2(end_x, full.bottom()));
    g.rect_filled(shade, 2.0, egui::Color32::from_white_alpha(14));
    for &(start, _) in &repeats {
        let x = x_of(start);
        let ink = Stroke::new(1.5, TEXT);
        g.line_segment([pos2(x, full.top()), pos2(x, full.bottom())], ink);
        g.add(egui::Shape::convex_polygon(
            vec![
                pos2(x, full.top()),
                pos2(x + 5.0, full.top()),
                pos2(x, full.top() + 5.0),
            ],
            TEXT,
            Stroke::NONE,
        ));
    }
    g.rect_stroke(
        shade,
        2.0,
        Stroke::new(1.0, egui::Color32::from_white_alpha(60)),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::model::{Note, Project, TrackKind};

    /// One instrument track with a region of `bars` bars at bar 1 holding one note at its start.
    fn rig(bars: f32) -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        let ri = p.add_empty_region(0, 1.0).unwrap();
        let r = &mut p.tracks[0].regions[ri];
        r.len_bars = bars;
        r.notes.push(Note {
            start: 0.0,
            len: 0.5,
            pitch: 36,
            vel: 100,
            art: 0,
            chan: 0,
        });
        p
    }

    fn starts(p: &Project) -> Vec<f64> {
        let mut s: Vec<f64> = crate::engine_sync::song_notes_for_test(p)
            .iter()
            .map(|n| n.start_beat)
            .collect();
        s.sort_by(f64::total_cmp);
        s
    }

    #[test]
    fn a_region_without_a_loop_has_no_repeats_and_its_loop_ends_where_it_does() {
        let p = rig(1.0);
        let r = &p.tracks[0].regions[0];
        assert!(p.loop_repeats(r).is_empty());
        assert_eq!(p.region_loop_end_beats(r), p.region_end_beats(r));
        assert_eq!(starts(&p), vec![0.0]);
    }

    #[test]
    fn a_loop_repeats_the_region_whole_and_then_cut_short() {
        let mut p = rig(1.0);
        // One bar is 4 beats: a loop of 10 beats is two whole repeats and half of a third.
        p.tracks[0].regions[0].params.loop_beats = 10.0;
        let r = &p.tracks[0].regions[0];
        assert_eq!(p.loop_repeats(r), vec![(4.0, 4.0), (8.0, 4.0), (12.0, 2.0)]);
        assert_eq!(p.region_loop_end_beats(r), 14.0);
        assert_eq!(starts(&p), vec![0.0, 4.0, 8.0, 12.0]);
    }

    #[test]
    fn the_last_repeat_drops_the_notes_that_start_after_the_loop_ends() {
        let mut p = rig(1.0);
        p.tracks[0].regions[0].notes.push(Note {
            start: 3.0,
            len: 0.5,
            pitch: 38,
            vel: 100,
            art: 0,
            chan: 0,
        });
        // The loop ends 1 beat into the first repeat: its note at 0 plays, its note at 3 does not.
        p.tracks[0].regions[0].params.loop_beats = 1.0;
        assert_eq!(starts(&p), vec![0.0, 3.0, 4.0]);
    }

    #[test]
    fn a_muted_region_does_not_loop_and_the_loop_is_saved_in_the_project_file() {
        let mut p = rig(1.0);
        p.tracks[0].regions[0].params.loop_beats = 8.0;
        let (doc, _) = crate::project_io::to_doc(&p);
        assert_eq!(doc.tracks[0].regions[0].loop_beats, 8.0);
        let dir = tempfile::tempdir().unwrap();
        let (q, _) = crate::project_io::from_doc(&doc, dir.path(), &egui::Context::default());
        assert_eq!(q.tracks[0].regions[0].params.loop_beats, 8.0);
        // A wild saved value is put right.
        let mut odd = doc.clone();
        odd.tracks[0].regions[0].loop_beats = f32::NAN;
        let (r, _) = crate::project_io::from_doc(&odd, dir.path(), &egui::Context::default());
        assert_eq!(r.tracks[0].regions[0].params.loop_beats, 0.0);
        p.tracks[0].regions[0].params.mute = true;
        assert!(starts(&p).is_empty());
    }
}

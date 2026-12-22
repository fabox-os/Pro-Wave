//! Autopunch (Logic: Record > Autopunch): with it on, only what is recorded between punch in
//! and punch out is kept, in place of what was on the track there. The range is the red bar in
//! the lower half of the ruler: drag its middle to move it, its ends to resize it.

use egui::{pos2, vec2, Color32, CursorIcon, Painter, Rect, Sense, Stroke, Ui};

use crate::menu_features::Feature;
use crate::model::Project;
use crate::UiState;

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked,
    apply,
    ..Feature::NONE
};

const LABELS: &[&str] = &["Autopunch"];
const RED: Color32 = Color32::from_rgb(0xd0, 0x3a, 0x30);
/// The shortest punch range, in beats.
const MIN: f64 = 0.25;
/// How wide the ends' grab areas are, in pixels.
const EDGE: f32 = 6.0;

/// The punch in and out beats while Autopunch is on.
pub fn range(p: &Project) -> Option<(f64, f64)> {
    (p.autopunch && p.punch_end > p.punch_start).then_some((p.punch_start, p.punch_end))
}

fn checked(_label: &str, p: &Project, _s: &UiState) -> bool {
    p.autopunch
}

fn apply(_label: &str, p: &mut Project, _s: &mut UiState) {
    p.autopunch = !p.autopunch;
    if p.autopunch && p.punch_end <= p.punch_start {
        // The cycle's range, or the four bars from the playhead's.
        if p.cycle_end > p.cycle_start {
            (p.punch_start, p.punch_end) = (p.cycle_start, p.cycle_end);
        } else {
            let bar = p.beats_to_bar(p.position_beats).floor();
            (p.punch_start, p.punch_end) = (p.bar_to_beats(bar), p.bar_to_beats(bar + 4.0));
        }
    }
}

/// Draws the punch range in the lower half of the ruler and lets it be dragged. Registered
/// after the ruler's own areas, so it wins over them.
pub(crate) fn ruler(
    ui: &Ui,
    g: &Painter,
    p: &mut Project,
    lower: Rect,
    x_of: &dyn Fn(f64) -> f32,
    beat_of: &dyn Fn(f32) -> f64,
    snap: &dyn Fn(f64) -> f64,
) {
    let Some((start, end)) = range(p) else {
        return;
    };
    let band = Rect::from_min_max(
        pos2(x_of(start), lower.top() + 1.0),
        pos2(x_of(end), lower.bottom() - 1.0),
    );
    let shown = band.intersect(lower);
    if shown.width() > 0.0 {
        g.rect_filled(shown, 1.0, RED.gamma_multiply(0.75));
    }
    for x in [band.left(), band.right()] {
        if x >= lower.left() && x <= lower.right() {
            g.line_segment(
                [pos2(x, lower.top()), pos2(x, lower.bottom())],
                Stroke::new(1.5, RED),
            );
        }
    }
    let id = |k: &str| egui::Id::unique(("autopunch", k));
    let part = |x: f32, w: f32| {
        Rect::from_min_size(pos2(x, lower.top()), vec2(w, lower.height())).intersect(lower)
    };
    let middle = part(band.left(), band.width());
    let left = part(band.left() - EDGE, 2.0 * EDGE);
    let right = part(band.right() - EDGE, 2.0 * EDGE);
    for (rect, key, icon) in [
        (middle, "move", CursorIcon::Grab),
        (left, "in", CursorIcon::ResizeHorizontal),
        (right, "out", CursorIcon::ResizeHorizontal),
    ] {
        if rect.width() <= 0.0 {
            continue;
        }
        let resp = ui
            .interact(rect, id(key), Sense::click_and_drag())
            .on_hover_cursor(icon);
        let Some(at) = resp.interact_pointer_pos().filter(|_| resp.dragged()) else {
            continue;
        };
        let beat = snap(beat_of(at.x).max(0.0));
        match key {
            "in" => p.punch_start = beat.min(end - MIN),
            "out" => p.punch_end = beat.max(start + MIN),
            _ => {
                let by = beat_of(at.x) - beat_of(at.x - resp.drag_delta().x);
                let to = (start + by).max(0.0);
                (p.punch_start, p.punch_end) = (to, to + (end - start));
            }
        }
    }
}

/// Cuts what was on track `t` out of the punched region `r`'s stretch, so the recording takes
/// its place. Regions that cannot be cut are left unless they lie wholly inside it. Returns
/// the recording's new index.
pub fn replace(p: &mut Project, t: usize, r: usize) -> usize {
    let Some(track) = p.tracks.get_mut(t).filter(|t| r < t.regions.len()) else {
        return r;
    };
    let new = track.regions.remove(r);
    let (from, to) = (p.region_start_beats(&new), p.region_end_beats(&new));
    for cut in [from, to] {
        let count = p.tracks[t].regions.len();
        for i in 0..count {
            let region = &p.tracks[t].regions[i];
            if region.audio.is_some() && crate::region_edit::can_split_at_beat(p, t, i, cut) {
                crate::region_edit::split_region(p, t, i, cut);
            }
        }
    }
    let inside: Vec<bool> = p.tracks[t]
        .regions
        .iter()
        .map(|x| {
            x.audio.is_some()
                && p.region_start_beats(x) >= from - 1e-3
                && p.region_end_beats(x) <= to + 1e-3
        })
        .collect();
    let mut at = 0;
    p.tracks[t].regions.retain(|_| {
        at += 1;
        !inside[at - 1]
    });
    p.tracks[t].regions.push(new);
    p.song_rev += 1;
    p.tracks[t].regions.len() - 1
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{Region, TrackKind};

    #[test]
    fn turning_autopunch_on_gives_it_a_range() {
        let mut p = Project::empty();
        let mut s = UiState::new();
        (p.cycle_start, p.cycle_end) = (8.0, 16.0);
        assert_eq!(range(&p), None);
        apply("Autopunch", &mut p, &mut s);
        assert_eq!(range(&p), Some((8.0, 16.0)));
        apply("Autopunch", &mut p, &mut s);
        assert_eq!(range(&p), None);
    }

    #[test]
    fn the_punched_recording_takes_the_place_of_what_was_there() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.wav");
        prowave_engine::write_wav(&path, &vec![0.1; 48_000 * 8 * 2], 48_000).unwrap();
        let audio = crate::audio_takes::region_of(prowave_engine::AudioFile::open(&path).unwrap());
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Audio);
        // 120 BPM: the old region covers bars 1 to 4 (8 s).
        let region =
            |start: f32, len: f32, name: &str| Region::from_audio(name, start, len, audio.clone());
        p.tracks[t].regions = vec![region(1.0, 4.0, "old"), region(2.0, 1.0, "new")];
        let at = replace(&mut p, t, 1);
        let mut spans: Vec<(String, f32, f32)> = p.tracks[t]
            .regions
            .iter()
            .map(|r| (r.name.clone(), r.start_bar, r.len_bars))
            .collect();
        spans.sort_by(|a, b| a.1.total_cmp(&b.1));
        assert_eq!(p.tracks[t].regions[at].name, "new");
        assert_eq!(spans.len(), 3, "{spans:?}");
        assert_eq!(spans[1].0, "new");
        assert!((spans[0].2 - 1.0).abs() < 1e-3 && (spans[2].1 - 3.0).abs() < 1e-3);
    }
}

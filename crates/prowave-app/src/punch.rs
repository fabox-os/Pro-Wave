//! The interface of [`prowave_studio::punch`].
pub(crate) use prowave_studio::punch::*;

use crate::model::Project;
#[cfg(test)]
use crate::UiState;
use egui::{pos2, vec2, Color32, CursorIcon, Painter, Rect, Sense, Stroke, Ui};
const RED: Color32 = Color32::from_rgb(0xd0, 0x3a, 0x30);
/// The shortest punch range, in beats.
const MIN: f64 = 0.25;
/// How wide the ends' grab areas are, in pixels.
const EDGE: f32 = 6.0;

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

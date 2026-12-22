//! Dragging a file from the browser onto the Tracks area: onto a track that can take it (an
//! audio track; for a software-instrument loop, an instrument or drummer track too) at the bar
//! under the pointer, or elsewhere for a new track.
use super::place::{self, Target};
use crate::model::{Project, TrackKind};
use crate::UiState;
use egui::{pos2, vec2, Color32, Rect, Response, Sense, Stroke, StrokeKind, Ui};
use std::path::{Path, PathBuf};

/// What is being dragged.
#[derive(Clone)]
pub(crate) struct Dragged {
    pub path: PathBuf,
    /// A software-instrument loop.
    pub instrument: bool,
}

/// Makes the row `response` of the file `path` draggable.
pub fn drag_source(ui: &Ui, response: &Response, path: &Path, instrument: bool) -> Response {
    let row = ui.interact(response.rect, response.id, Sense::click_and_drag());
    if row.drag_started() {
        row.dnd_set_drag_payload(Dragged {
            path: path.to_path_buf(),
            instrument,
        });
    }
    if row.dragged() {
        let name = path
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if let Some(at) = ui.ctx().pointer_interact_pos() {
            let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("loop-drag"));
            ui.ctx().layer_painter(layer).text(
                at + vec2(14.0, 4.0),
                egui::Align2::LEFT_CENTER,
                name,
                egui::FontId::proportional(12.0),
                Color32::WHITE,
            );
        }
    }
    row
}

/// The Tracks area's side of the drag. `rows` are the track rows (top, height) from the top of
/// `lanes` before scrolling by `scroll_y`.
pub fn drop_zone(
    ui: &Ui,
    p: &Project,
    s: &mut UiState,
    lanes: Rect,
    rows: &[(f32, f32)],
    scroll_y: f32,
    beat_of: impl Fn(f32) -> f64,
) {
    let Some(dragged) = egui::DragAndDrop::payload::<Dragged>(ui.ctx()) else {
        return;
    };
    let Some(at) = ui
        .ctx()
        .pointer_interact_pos()
        .filter(|at| lanes.contains(*at))
    else {
        return;
    };
    let y = at.y - lanes.top() + scroll_y;
    let row = rows
        .iter()
        .position(|&(top, height)| y >= top && y < top + height);
    let takes = |kind| {
        kind == TrackKind::Audio
            || dragged.instrument && matches!(kind, TrackKind::Instrument | TrackKind::Drummer)
    };
    let track = row.filter(|&i| p.tracks.get(i).is_some_and(|t| takes(t.kind)));
    let bar = p.beats_to_bar(beat_of(at.x)).floor() as f32 + 1.0;
    // Where it would land: the track under the pointer that takes it, else a new one below.
    let (top, height) = match track {
        Some(i) => rows[i],
        None => (rows.last().map_or(0.0, |&(top, h)| top + h), 40.0),
    };
    let left = at.x.max(lanes.left());
    let outline = Rect::from_min_size(
        pos2(left, lanes.top() + top - scroll_y),
        vec2((lanes.right() - left).min(120.0), height),
    )
    .intersect(lanes);
    ui.painter_at(lanes).rect_stroke(
        outline,
        3.0,
        Stroke::new(1.5, Color32::WHITE),
        StrokeKind::Inside,
    );
    if ui.input(|i| i.pointer.any_released()) {
        if let Some(dragged) = egui::DragAndDrop::take_payload::<Dragged>(ui.ctx()) {
            let path = &dragged.path;
            // Anything but audio (MIDI, a movie, a patch) opens as it does on double-click.
            if crate::import::is_audio_path(path) {
                place::add(p, s, path, Target { track, bar });
            } else {
                s.open_paths.push(path.clone());
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::ui_test::Harness;
    use egui::{Event, PointerButton};

    fn button(pos: egui::Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn a_row_dragged_onto_the_lanes_starts_the_loop_there() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        let lanes = Rect::from_min_max(pos2(200.0, 0.0), pos2(600.0, 300.0));
        let rows = [(0.0, 50.0), (50.0, 50.0)];
        let mut h = Harness::new(600.0, 300.0);
        let show = |ui: &mut Ui, p: &Project, s: &mut UiState| {
            let row = ui.selectable_label(false, "Groove.caf");
            drag_source(ui, &row, Path::new("/nonexistent/Groove.caf"), false);
            drop_zone(ui, p, s, lanes, &rows, 0.0, |x| f64::from(x - 200.0) / 10.0);
        };
        h.settle(|ui| show(ui, &p, &mut s));
        let start = pos2(30.0, 10.0);
        let end = pos2(290.0, 200.0);
        h.frame(vec![Event::PointerMoved(start)], |ui| show(ui, &p, &mut s));
        h.frame(vec![button(start, true)], |ui| show(ui, &p, &mut s));
        h.frame(vec![Event::PointerMoved(pos2(100.0, 60.0))], |ui| {
            show(ui, &p, &mut s);
        });
        h.frame(vec![Event::PointerMoved(end)], |ui| show(ui, &p, &mut s));
        h.frame(vec![button(end, false)], |ui| show(ui, &p, &mut s));
        assert_eq!(s.browser.jobs.len(), 1, "the drop starts one job");
        p.playing = false;
    }
}

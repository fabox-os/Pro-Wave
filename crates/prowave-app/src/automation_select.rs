//! The interface of [`prowave_studio::automation_select`].
pub(crate) use prowave_studio::automation_select::*;

use crate::model::{AutoPoint, AutoTarget};
use egui::{Color32, Key, Modifiers, Pos2, Rect, Response, Ui};

/// What a drag, a click or the Delete key did to a lane's points with the Select or the Curve
/// tool: the new points, when they changed. `read` gives the lane beat and value under a
/// screen position.
#[allow(clippy::too_many_arguments)]
pub(crate) fn edit(
    state: &mut State,
    tool: LaneTool,
    ui: &Ui,
    resp: &Response,
    lane: LaneId,
    target: AutoTarget,
    points: &[AutoPoint],
    read: &dyn Fn(Pos2) -> (f64, f32),
) -> Option<Vec<AutoPoint>> {
    if let Some((id, ..)) = state.range {
        if id == lane && !ui.ctx().egui_wants_keyboard_input() {
            // Taken here so that the Tracks area does not delete the selected regions.
            let delete = ui.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Delete)
                    | i.consume_key(Modifiers::NONE, Key::Backspace)
            });
            if delete {
                return state.delete(points);
            }
        }
    }
    if resp.clicked() {
        state.click(tool);
    }
    let origin = ui.input(|i| i.pointer.press_origin());
    let at = resp.interact_pointer_pos();
    if resp.drag_started() {
        let from = read(origin.or(at)?);
        state.begin(tool, lane, target, points, from);
    }
    let mut out = None;
    if let Some(at) = at {
        if resp.dragged() || resp.drag_stopped() {
            out = state.drag_to(lane, target, points, read(at));
        }
    }
    if resp.drag_stopped() {
        state.end();
    }
    out
}

/// Shades the selected stretch of `lane`, whose beats `x_of` places on the screen.
pub(crate) fn draw(
    state: &State,
    g: &egui::Painter,
    lane_track: usize,
    band: Rect,
    origin_of: &dyn Fn(Option<usize>) -> f64,
    x_of: &dyn Fn(f64) -> f32,
) {
    let Some(((track, region), from, to)) = state.range else {
        return;
    };
    if track != lane_track {
        return;
    }
    let origin = origin_of(region);
    let area = Rect::from_x_y_ranges(x_of(origin + from)..=x_of(origin + to), band.y_range());
    g.rect_filled(area, 0.0, Color32::from_white_alpha(35));
}

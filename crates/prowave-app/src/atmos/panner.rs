//! The 3D Object Panner and the Surround Panner of a track: the room seen from above and
//! from the front, and the puck that is where the track plays. Dragging it is automation
//! like any other control: in Touch and Latch it is written while the project plays.

use super::lanes::{axis_text, move_puck};
use super::sync::placeable;
use super::window::role_choice;
use crate::i18n::{tr, trf};
use crate::model::{AutoMode, AutoTarget, Project, Track};
use egui::{pos2, vec2, Color32, Id, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};
use prowave_engine::spatial::Role;

const PUCK: Color32 = Color32::from_rgb(0x50, 0xd2, 0xc8);
const HELD: AutoTarget = AutoTarget::Position { axis: 0 };

fn request_id() -> Id {
    Id::unique("atmos_panner_request")
}

/// The track whose panner a click on its puck in the Mixer asked for.
pub(super) fn requested(ctx: &egui::Context) -> Option<usize> {
    ctx.data_mut(|d| d.remove_temp::<usize>(request_id()))
}

/// Where the track is at `beat`: its lanes while it plays them.
fn position_at(t: &Track, beat: f64) -> [f32; 3] {
    let mut at = t.params.spatial.position;
    for (axis, v) in at.iter_mut().enumerate() {
        let target = AutoTarget::Position { axis: axis as u8 };
        *v = t.auto.played(target, beat).unwrap_or(*v);
    }
    at
}

/// The puck can be moved: in Read the lanes rule.
fn editable(t: &Track) -> bool {
    !(t.auto.mode == AutoMode::Read && t.auto.spatial.iter().any(|l| !l.is_empty()))
}

/// In the Mixer and the Inspector, a placed track shows its place where the pan knob was.
/// Returns whether it did.
pub(crate) fn knob(ui: &Ui, g: &Painter, c: Pos2, p: &Project, i: usize) -> bool {
    let Some(t) = p.tracks.get(i) else {
        return false;
    };
    if !p.atmos.on || t.params.spatial.role == Role::Stereo || t.output > 0 || !placeable(t) {
        return false;
    }
    let r = Rect::from_center_size(c, vec2(26.0, 26.0));
    g.rect_filled(r, 3.0, Color32::from_gray(0x20));
    let at = position_at(t, p.position_beats);
    let dot = pos2(c.x + at[0] * 10.0, c.y - at[1] * 10.0);
    g.circle_filled(dot, 2.5 + 2.0 * at[2], PUCK);
    let id = Id::unique(("atmos_puck", i, c.x as i32, c.y as i32));
    if ui
        .interact(r, id, Sense::click())
        .on_hover_text(tr("3D Object Panner"))
        .clicked()
    {
        ui.ctx().data_mut(|d| d.insert_temp(request_id(), i));
    }
    true
}

/// Draws one view of the room with the track's sides in it, `rows` the axis drawn upwards
/// (from `low` to 1). Returns the point dragged to, as `(x, up)` in room units.
fn view(ui: &mut Ui, sides: &[[f32; 3]], rows: usize, low: f32, height: f32) -> Option<(f32, f32)> {
    let width = ui.available_width().clamp(160.0, 260.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 4.0, Color32::from_gray(0x18));
    let inner = rect.shrink(8.0);
    g.rect_stroke(
        inner,
        0.0,
        Stroke::new(1.0, Color32::from_gray(0x50)),
        StrokeKind::Middle,
    );
    let at = |x: f32, up: f32| {
        pos2(
            inner.center().x + x * inner.width() / 2.0,
            inner.bottom() - (up - low) / (1.0 - low) * inner.height(),
        )
    };
    let faint = Stroke::new(1.0, Color32::from_gray(0x30));
    g.line_segment([at(0.0, low), at(0.0, 1.0)], faint);
    g.line_segment([at(-1.0, 0.0), at(1.0, 0.0)], faint);
    for s in sides {
        g.circle_filled(at(s[0], s[rows]), 6.0, PUCK);
    }
    let point = resp.interact_pointer_pos()?;
    let x = (point.x - inner.center().x) / (inner.width() / 2.0);
    let up = low + (inner.bottom() - point.y) / inner.height() * (1.0 - low);
    (resp.dragged() || resp.clicked()).then_some((x.clamp(-1.0, 1.0), up.clamp(low, 1.0)))
}

/// The two views and the three axes. Returns the new place when the puck was moved, and
/// whether it was let go.
fn room(ui: &mut Ui, t: &Track, at: [f32; 3]) -> (Option<[f32; 3]>, bool) {
    let mut to = at;
    let s = t.params.spatial;
    let paired = s.role == Role::Surround || s.stereo;
    let sides = if paired {
        vec![s.side(at, 0), s.side(at, 1)]
    } else {
        vec![at]
    };
    let pointer_up = ui.input(|i| i.pointer.any_released());
    ui.label(tr("Top view (the screen is at the top)"));
    if let Some((x, y)) = view(ui, &sides, 1, -1.0, 200.0) {
        (to[0], to[1]) = (x, y);
    }
    ui.label(tr("Front view (the ceiling is at the top)"));
    if let Some((x, z)) = view(ui, &sides, 2, 0.0, 90.0) {
        (to[0], to[2]) = (x, z);
    }
    let labels = [tr("Position X"), tr("Position Y"), tr("Elevation")];
    for (axis, label) in labels.into_iter().enumerate() {
        let low = if axis == 2 { 0.0 } else { -1.0 };
        ui.add(
            egui::Slider::new(&mut to[axis], low..=1.0)
                .custom_formatter(move |v, _| axis_text(axis as u8, v as f32))
                .text(label),
        );
    }
    ((to != at).then_some(to), pointer_up)
}

fn shape(ui: &mut Ui, t: &mut Track) {
    let s = &mut t.params.spatial;
    let percent = |v: &mut f32, ui: &mut Ui, label: &str| {
        ui.add(
            egui::Slider::new(v, 0.0..=1.0)
                .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
                .text(label),
        );
    };
    if s.role == Role::Object {
        ui.checkbox(&mut s.stereo, tr("Stereo object (two objects)"));
    }
    percent(&mut s.size, ui, tr("Size"));
    if s.role == Role::Surround || s.stereo {
        percent(&mut s.spread, ui, tr("Spread"));
    }
    if s.role == Role::Surround {
        percent(&mut s.lfe, ui, tr("LFE"));
    }
}

/// The panner window of track `i`. Returns whether it stays open.
pub(super) fn window(ctx: &egui::Context, p: &mut Project, i: usize) -> bool {
    let (beat, playing, on) = (p.position_beats, p.playing, p.atmos.on);
    let Some(t) = p.tracks.get_mut(i).filter(|t| placeable(t)) else {
        return false;
    };
    let mut open = true;
    let mut turn_on = false;
    egui::Window::new(trf("3D Object Panner: {}", &[&t.name]))
        .id(Id::unique("atmos_panner"))
        .open(&mut open)
        .collapsible(false)
        .pivot(egui::Align2::RIGHT_TOP)
        .default_pos(ctx.content_rect().right_top() + vec2(-24.0, 90.0))
        .default_width(280.0)
        .show(ctx, |ui| {
            if !on {
                ui.label(tr("Dolby Atmos is off: the track plays in stereo."));
                turn_on = ui.button(tr("Turn On Dolby Atmos")).clicked();
                return;
            }
            if t.output > 0 {
                ui.label(tr(
                    "This track plays into a bus: the bus's track places it in the room.",
                ));
                return;
            }
            role_choice(ui, "panner_role", &mut t.params.spatial.role);
            if t.params.spatial.role == Role::Stereo {
                ui.label(tr("The pan knob places this track in L and R of the bed."));
                return;
            }
            let at = position_at(t, beat);
            let free = editable(t);
            let (to, let_go) = ui.add_enabled_ui(free, |ui| room(ui, t, at)).inner;
            if let Some(to) = to.filter(|_| free) {
                move_puck(t, to);
            }
            if let_go {
                crate::automation::released(t, HELD, beat, playing);
            }
            if !free {
                ui.weak(tr(
                    "The track reads its position automation. Choose Touch or Latch to move it.",
                ));
            }
            ui.separator();
            shape(ui, t);
        });
    p.atmos.on |= turn_on;
    open
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::Harness;

    #[test]
    fn a_drag_in_the_top_view_moves_the_track() {
        let mut p = Project::demo();
        p.atmos.on = true;
        p.tracks[0].params.spatial.role = Role::Object;
        let mut at = None;
        let mut h = Harness::new(900.0, 800.0);
        h.settle(|ui| {
            let t = &p.tracks[0];
            let (to, _) = room(ui, t, t.params.spatial.position);
            at = to.or(at);
        });
        assert_eq!(at, None);
        // The bottom left corner of the top view: the back left of the room.
        h.click(pos2(20.0, 215.0), |ui| {
            let t = &p.tracks[0];
            let (to, _) = room(ui, t, t.params.spatial.position);
            at = to.or(at);
        });
        let to = at.unwrap_or_default();
        assert!(to[0] < -0.8 && to[1] < -0.8, "{to:?}");
    }
}

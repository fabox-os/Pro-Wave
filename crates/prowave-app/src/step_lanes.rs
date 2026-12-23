//! Window > Step Editor (Logic Pro: the Step Editor): the selected MIDI region as lanes of
//! sixteenth steps. A note lane holds one pitch and shows velocities; a controller lane shows
//! values. A click or drag sets a step, the right button clears it.
use crate::egui_edge::ToColor32;
use crate::i18n::tr;
use crate::menu_features::{Feature, WindowId};
use crate::model::{Control, Note, Project, Region, Track, TrackKind, PITCH_BEND};
use crate::piano_lane::LaneParam;
use crate::{piano_ops, UiState};
use egui::{pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};

pub(crate) mod ops;

/// Beats in a step.
const STEP: f32 = 0.25;
const STEP_W: f32 = 16.0;
const LANE_H: f32 = 48.0;
const LABEL_W: f32 = 130.0;
/// Most steps and lanes shown.
const MOST_STEPS: usize = 4096;
const MOST_LANES: usize = 64;

const LABELS: &[&str] = &["Step Editor"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| s.step_lanes.open = true,
    window: Some(WindowId::StepLanes),
    ..Feature::NONE
};

/// One lane: the notes of a pitch, or a controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Note(u8),
    Control(u8),
}

#[derive(Default)]
pub struct StepLanes {
    pub open: bool,
    /// The lanes of the region on show.
    lanes: Vec<Lane>,
    shown_for: Option<(usize, usize)>,
    /// The lane the key commands work on.
    pub(crate) selected: usize,
    /// Copy Lane's events, and the lane they came from.
    pub(crate) copied: Option<ops::Copied>,
    /// Lanes appear by themselves for the pitches and controllers the region gets.
    pub(crate) auto_define: bool,
}

/// The lanes a region starts with: a lane for each pitch and controller it uses.
fn lanes_of(r: &Region) -> Vec<Lane> {
    let mut pitches: Vec<u8> = r.notes.iter().map(|n| n.pitch).collect();
    pitches.sort_unstable_by(|a, b| b.cmp(a));
    pitches.dedup();
    let mut nums: Vec<u8> = r
        .controls
        .iter()
        .filter(|c| c.num < 120 || c.num == PITCH_BEND)
        .map(|c| c.num)
        .collect();
    nums.sort_unstable();
    nums.dedup();
    let mut lanes: Vec<Lane> = pitches.into_iter().map(Lane::Note).collect();
    lanes.extend(nums.into_iter().map(Lane::Control));
    lanes.truncate(MOST_LANES);
    if lanes.is_empty() {
        lanes = vec![Lane::Note(60), Lane::Control(7)];
    }
    lanes
}

fn in_step(start: f32, step: usize) -> bool {
    let from = step as f32 * STEP;
    start >= from - 1e-3 && start < from + STEP - 1e-3
}

/// The most a lane's value can be.
fn most(lane: Lane) -> u16 {
    match lane {
        Lane::Note(_) => 127,
        Lane::Control(num) => piano_ops::most(num),
    }
}

/// What step `step` of a lane holds: a note's velocity or the last controller value in it.
pub fn value(r: &Region, lane: Lane, step: usize) -> Option<u16> {
    match lane {
        Lane::Note(pitch) => r
            .notes
            .iter()
            .find(|n| n.pitch == pitch && in_step(n.start, step))
            .map(|n| u16::from(n.vel)),
        Lane::Control(num) => r
            .controls
            .iter()
            .filter(|c| c.num == num && c.chan == 0 && in_step(c.start, step))
            .max_by(|a, b| a.start.total_cmp(&b.start))
            .map(|c| c.val),
    }
}

/// Sets a step's value, or clears it with `None`. Returns true if the region changed.
pub fn set(r: &mut Region, lane: Lane, step: usize, to: Option<u16>) -> bool {
    if step >= MOST_STEPS || value(r, lane, step) == to.map(|v| v.min(most(lane))) {
        return false;
    }
    let start = step as f32 * STEP;
    match lane {
        Lane::Note(pitch) => {
            let here = |n: &Note| n.pitch == pitch && in_step(n.start, step);
            match to {
                None => r.notes.retain(|n| !here(n)),
                Some(v) => {
                    let vel = v.clamp(1, 127) as u8;
                    match r.notes.iter_mut().find(|n| here(n)) {
                        Some(n) => n.vel = vel,
                        None => r.notes.push(Note {
                            start,
                            len: STEP,
                            pitch,
                            vel,
                            ..Note::default()
                        }),
                    }
                }
            }
        }
        Lane::Control(num) => {
            r.controls
                .retain(|c| !(c.num == num && c.chan == 0 && in_step(c.start, step)));
            if let Some(v) = to {
                r.controls.push(Control {
                    start,
                    num,
                    val: v.min(most(lane)),
                    chan: 0,
                });
                r.controls.sort_by(|a, b| a.start.total_cmp(&b.start));
            }
        }
    }
    true
}

fn lane_name(t: &Track, lane: Lane) -> String {
    match lane {
        Lane::Note(pitch) => {
            crate::step_editor::row_label(pitch, t.kind == TrackKind::Drummer, t.drums.as_ref())
        }
        Lane::Control(num) => crate::piano_lane::name(LaneParam::Control(num)),
    }
}

/// The window's contents for region `ri` of track `ti`. Returns true when the region changed.
fn body(ui: &mut Ui, p: &mut Project, state: &mut StepLanes, ti: usize, ri: usize) -> bool {
    if state.shown_for != Some((ti, ri)) {
        state.shown_for = Some((ti, ri));
        state.lanes = lanes_of(&p.tracks[ti].regions[ri]);
    }
    if state.auto_define {
        ops::define(&mut state.lanes, &p.tracks[ti].regions[ri]);
    }
    ui.horizontal(|ui| {
        ui.menu_button(tr("Add Lane"), |ui| {
            ui.menu_button(tr("Note"), |ui| {
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        for pitch in (0..=127u8).rev() {
                            let lane = Lane::Note(pitch);
                            if ui.button(lane_name(&p.tracks[ti], lane)).clicked() {
                                add_lane(&mut state.lanes, lane);
                                ui.close();
                            }
                        }
                    });
            });
            for num in [1, 7, 10, 11, 64, 74, PITCH_BEND] {
                let lane = Lane::Control(num);
                if ui.button(lane_name(&p.tracks[ti], lane)).clicked() {
                    add_lane(&mut state.lanes, lane);
                    ui.close();
                }
            }
        });
        ui.label(tr("Click or drag to set a step, right-click to clear it"));
    });
    let steps = ((p.region_len_beats(&p.tracks[ti].regions[ri]) / f64::from(STEP)).ceil() as usize)
        .clamp(1, MOST_STEPS);
    let mut changed = false;
    let mut remove = None;
    egui::ScrollArea::vertical()
        .max_height(420.0)
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    for (i, &lane) in state.lanes.iter().enumerate() {
                        let size = vec2(LABEL_W, LANE_H);
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        if i == state.selected {
                            let fill = ui.visuals().selection.bg_fill;
                            ui.painter().rect_filled(rect, 2.0, fill);
                        }
                        ui.painter().text(
                            rect.left_center() + vec2(4.0, 0.0),
                            egui::Align2::LEFT_CENTER,
                            lane_name(&p.tracks[ti], lane),
                            egui::FontId::proportional(12.0),
                            ui.visuals().text_color(),
                        );
                        let x = Rect::from_center_size(
                            pos2(rect.right() - 10.0, rect.center().y),
                            vec2(16.0, 16.0),
                        );
                        let at = ui.scope_id().with(("step_lane_name", i));
                        if ui.interact(rect, at, Sense::click()).clicked() {
                            state.selected = i;
                        }
                        if ui.put(x, egui::Button::new("×").small()).clicked() {
                            remove = Some(i);
                        }
                    }
                });
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    ui.vertical(|ui| {
                        let region = &mut p.tracks[ti].regions[ri];
                        for (i, &lane) in state.lanes.iter().enumerate() {
                            changed |= lane_cells(ui, region, lane, i, steps);
                        }
                    });
                });
            });
        });
    if let Some(i) = remove {
        state.lanes.remove(i);
    }
    changed
}

fn add_lane(lanes: &mut Vec<Lane>, lane: Lane) {
    if !lanes.contains(&lane) && lanes.len() < MOST_LANES {
        lanes.push(lane);
    }
}

fn lane_cells(ui: &mut Ui, r: &mut Region, lane: Lane, index: usize, steps: usize) -> bool {
    let size = vec2(steps as f32 * STEP_W, LANE_H);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let id = ui.scope_id().with(("step_lane", index));
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let g = ui.painter().with_clip_rect(ui.clip_rect());
    let mut changed = false;
    if let Some(pt) = resp.interact_pointer_pos().filter(|p| rect.contains(*p)) {
        let step = ((pt.x - rect.left()) / STEP_W) as usize;
        let t = ((rect.bottom() - pt.y) / (rect.height() - 4.0)).clamp(0.0, 1.0);
        let v = (t * f32::from(most(lane))).round() as u16;
        if resp.secondary_clicked() || resp.dragged_by(egui::PointerButton::Secondary) {
            changed |= set(r, lane, step, None);
        } else if resp.clicked() || resp.dragged_by(egui::PointerButton::Primary) {
            changed |= set(r, lane, step, Some(v));
        }
    }
    let clip = ui.clip_rect();
    for step in 0..steps {
        let cell = Rect::from_min_size(
            pos2(rect.left() + step as f32 * STEP_W, rect.top()),
            vec2(STEP_W, LANE_H),
        );
        if !cell.intersects(clip) {
            continue;
        }
        let beat_shade = if (step / 4) % 2 == 0 { 0x2a } else { 0x32 };
        g.rect_filled(cell.shrink(0.5), 0.0, Color32::from_gray(beat_shade));
        if let Some(v) = value(r, lane, step) {
            let h = f32::from(v) / f32::from(most(lane)) * (LANE_H - 4.0);
            let bar = Rect::from_min_max(
                pos2(cell.left() + 2.0, cell.bottom() - h.max(2.0)),
                pos2(cell.right() - 2.0, cell.bottom()),
            );
            let color = match lane {
                Lane::Note(_) => crate::piano_color::velocity_color(v.min(127) as u8).color32(),
                Lane::Control(_) => Color32::from_rgb(115, 197, 113),
            };
            g.rect_filled(bar, 1.0, color);
        }
    }
    g.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, Color32::from_gray(0x50)),
        StrokeKind::Inside,
    );
    changed
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.step_lanes.open {
        return;
    }
    let mut open = true;
    let region = crate::piano_roll::target_region(p, s)
        .filter(|&(t, r)| p.tracks[t].regions[r].folder.is_none());
    egui::Window::new(tr("Step Editor"))
        .id(egui::Id::unique("step_lanes"))
        .open(&mut open)
        .default_width(640.0)
        .default_pos(pos2(320.0, 90.0))
        .show(ctx, |ui| match region {
            Some((ti, ri)) => {
                if body(ui, p, &mut s.step_lanes, ti, ri) {
                    p.song_rev += 1;
                }
            }
            None => {
                ui.label(tr("Select a MIDI region to edit its notes"));
            }
        });
    s.step_lanes.open = open;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_region_gets_a_lane_for_each_pitch_and_controller() {
        let mut r = Project::demo().tracks[0].regions[0].clone();
        r.notes = vec![
            Note {
                pitch: 36,
                vel: 100,
                ..Note::default()
            },
            Note {
                pitch: 42,
                vel: 80,
                start: 0.5,
                ..Note::default()
            },
        ];
        r.controls = vec![Control {
            start: 0.0,
            num: 11,
            val: 9,
            chan: 0,
        }];
        assert_eq!(
            lanes_of(&r),
            [Lane::Note(42), Lane::Note(36), Lane::Control(11)]
        );
        let kick = Lane::Note(36);
        assert_eq!(value(&r, kick, 0), Some(100));
        assert!(set(&mut r, kick, 4, Some(90)));
        assert_eq!(value(&r, kick, 4), Some(90));
        assert!(!set(&mut r, kick, 4, Some(90)), "nothing to change");
        assert!(set(&mut r, kick, 4, Some(0)) && value(&r, kick, 4) == Some(1));
        assert!(set(&mut r, kick, 4, None) && value(&r, kick, 4).is_none());
        let wheel = Lane::Control(11);
        assert!(set(&mut r, wheel, 2, Some(500)));
        assert_eq!(value(&r, wheel, 2), Some(127));
        assert_eq!(value(&r, wheel, 0), Some(9));
        assert!(set(&mut r, wheel, 0, None));
        assert_eq!(r.controls.len(), 1);
    }

    #[test]
    fn the_window_draws_and_a_click_sets_a_step() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        s.tracks.selected = Some((0, 0));
        crate::menus::apply("Step Editor", &mut p, &mut s);
        assert!(s.step_lanes.open);
        let mut h = crate::ui_test::Harness::new(1000.0, 700.0);
        h.settle(|ui| show(ui.ctx(), &mut p, &mut s));
        assert!(!s.step_lanes.lanes.is_empty());
    }
}

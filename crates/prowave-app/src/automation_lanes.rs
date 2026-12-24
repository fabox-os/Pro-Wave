//! The interface of [`prowave_studio::automation_lanes`].
pub(crate) use prowave_studio::automation_lanes::*;

use crate::automation_select::{self, LaneTool};
use crate::model::{AutoPoint, AutoTarget, Project, Track};
use crate::region_automation::{region_at, static_value};
#[cfg(test)]
use crate::UiState;
use egui::{pos2, vec2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui};

const LANE_FILL: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 130);
const CURVE: Color32 = Color32::from_rgb(0xf0, 0xc0, 0x40);
const REGION_CURVE: Color32 = Color32::from_rgb(0x60, 0xd0, 0xf0);
/// The curve of a lane without points: the control's own value.
const IDLE: Color32 = Color32::from_rgb(0x90, 0x90, 0x90);

/// The curve of `points` (with `idle` where there are none) between two screen positions.
fn draw(
    scale: &Scale,
    g: &egui::Painter,
    points: &[AutoPoint],
    idle: f32,
    x: (f32, f32),
    color: Color32,
) {
    let (left, right) = x;
    if right <= left {
        return;
    }
    let line: Vec<Pos2> = scale
        .line(points, idle, x)
        .into_iter()
        .map(|(x, y)| pos2(x, y))
        .collect();
    let color = if points.is_empty() { IDLE } else { color };
    g.add(Shape::line(line, Stroke::new(1.5, color)));
    for p in points {
        let (x, y) = scale.pos(p.beat, p.value);
        if x >= left - 1.0 && x <= right + 1.0 {
            g.circle_filled(pos2(x, y), 3.0, color);
        }
    }
}

/// What the pointer did to the lane: the new points, when they changed.
fn edit(
    resp: &egui::Response,
    ui: &Ui,
    scale: &Scale,
    points: &[AutoPoint],
    held: &mut Option<Held>,
    track: usize,
    region: Option<usize>,
) -> Option<Vec<AutoPoint>> {
    let origin = ui.input(|i| i.pointer.press_origin());
    let at = resp.interact_pointer_pos()?;
    let at = (at.x, at.y);
    if resp.double_clicked() || resp.secondary_clicked() {
        return removed(points, scale, at);
    }
    if resp.clicked() {
        return clicked(points, scale, at);
    }
    if resp.drag_started_by(egui::PointerButton::Primary) {
        let from = origin.map_or(at, |o| (o.x, o.y));
        let (new, index) = grabbed(points, scale, from)?;
        *held = Some(Held {
            track,
            region,
            index,
        });
        return Some(new);
    }
    let h = held.filter(|h| h.track == track && h.region == region)?;
    if !resp.dragged() {
        return None;
    }
    dragged(points, h.index, scale.read(at))
}

/// The list of what the lane of `t` can show.
fn choose_target(ui: &mut Ui, t: &mut Track) {
    let mut pick = None;
    let title = format!("{} ▾", shown_label(t));
    ui.menu_button(egui::RichText::new(title).size(10.5), |ui| {
        let item = |ui: &mut Ui, label: &str, target, pick: &mut Option<AutoTarget>| {
            if ui.button(label).clicked() {
                *pick = Some(target);
                ui.close();
            }
        };
        let choices = choices(t);
        for (label, target) in &choices.strip {
            item(ui, label, *target, &mut pick);
        }
        crate::instrument_automation::menu(ui, choices.instrument.as_ref(), &mut pick);
        for (name, params) in &choices.inserts {
            ui.menu_button(name, |ui| {
                for (label, target) in params {
                    item(ui, label, *target, &mut pick);
                }
            });
        }
    });
    if let Some(target) = pick {
        t.auto.shown = target;
    }
}

/// Draws the lanes over the track rows and applies what is done on them. `bands` holds, for
/// each visible track, the room below its regions' names.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show(
    ui: &mut Ui,
    p: &mut Project,
    view: &mut LaneView,
    lanes: Rect,
    bands: &[(usize, Rect)],
    x_of: &dyn Fn(f64) -> f32,
    beat_of: &dyn Fn(f32) -> f64,
) {
    let Some(kind) = view.shown else { return };
    if !ui.input(|i| i.pointer.primary_down()) {
        view.drag = None;
    }
    let g = ui.painter_at(lanes);
    for &(ti, band) in bands {
        let shown = band.intersect(lanes);
        g.rect_filled(shown, 0.0, LANE_FILL);
        let resp = ui.interact(
            shown,
            egui::Id::unique(("automation_lane", ti)),
            Sense::click_and_drag(),
        );
        let target = p.tracks[ti].auto.shown;
        let idle = static_value(&p.tracks[ti], target);
        let base = Scale {
            top: band.top(),
            height: band.height(),
            target,
            origin: 0.0,
            x_of,
            beat_of,
        };
        let read = |scale: &Scale, at: Pos2| scale.read((at.x, at.y));
        match kind {
            LaneKind::Track => {
                let points = points(p, ti, None, target).to_vec();
                let new = if view.tool == LaneTool::Pointer {
                    edit(&resp, ui, &base, &points, &mut view.drag, ti, None)
                } else {
                    automation_select::edit(
                        &mut view.selection,
                        view.tool,
                        ui,
                        &resp,
                        (ti, None),
                        target,
                        &points,
                        &|at| read(&base, at),
                    )
                };
                if let Some(new) = new {
                    write(p, ti, None, target, new);
                }
                let points = p.tracks[ti].auto.lane(target);
                draw(
                    &base,
                    &g,
                    points,
                    idle,
                    (shown.left(), shown.right()),
                    CURVE,
                );
            }
            LaneKind::Region => {
                let at = view
                    .drag
                    .filter(|h| h.track == ti)
                    .and_then(|h| h.region)
                    .or_else(|| {
                        let pos = ui
                            .input(|i| i.pointer.press_origin())
                            .or_else(|| resp.interact_pointer_pos())?;
                        region_at(p, &p.tracks[ti], beat_of(pos.x))
                    });
                if let Some(ri) = at.filter(|&ri| ri < p.tracks[ti].regions.len()) {
                    let start = p.region_start_beats(&p.tracks[ti].regions[ri]);
                    let points = points(p, ti, Some(ri), target).to_vec();
                    let scale = Scale {
                        origin: start,
                        ..base
                    };
                    let new = if view.tool == LaneTool::Pointer {
                        edit(&resp, ui, &scale, &points, &mut view.drag, ti, Some(ri))
                    } else {
                        automation_select::edit(
                            &mut view.selection,
                            view.tool,
                            ui,
                            &resp,
                            (ti, Some(ri)),
                            target,
                            &points,
                            &|at| read(&scale, at),
                        )
                    };
                    if let Some(new) = new {
                        write(p, ti, Some(ri), target, new);
                    }
                }
                let t = &p.tracks[ti];
                for r in &t.regions {
                    let (start, end) = (p.region_start_beats(r), p.region_end_beats(r));
                    let span = (x_of(start).max(shown.left()), x_of(end).min(shown.right()));
                    let scale = Scale {
                        top: band.top(),
                        height: band.height(),
                        target,
                        origin: start,
                        x_of,
                        beat_of,
                    };
                    draw(&scale, &g, r.auto.lane(target), idle, span, REGION_CURVE);
                }
            }
        }
        if view.tool == LaneTool::Select {
            let t = &p.tracks[ti];
            let origin = |region: Option<usize>| {
                region
                    .and_then(|r| t.regions.get(r))
                    .map_or(0.0, |r| p.region_start_beats(r))
            };
            automation_select::draw(&view.selection, &g, ti, shown, &origin, x_of);
        }
        let chooser = Rect::from_min_size(shown.left_top() + vec2(3.0, 1.0), vec2(160.0, 16.0))
            .intersect(shown);
        ui.scope_builder(egui::UiBuilder::new().max_rect(chooser), |ui| {
            choose_target(ui, &mut p.tracks[ti]);
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::AutoMode;
    use crate::ui_test::Harness;

    #[test]
    fn the_two_kinds_of_lane_exclude_each_other_and_hide_all_closes_everything() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        assert!(!enabled("Hide All Automation", &p, &s));
        apply("Show Track Automation", &mut p, &mut s);
        assert!(checked("Show Track Automation", &p, &s));
        apply("Show Region Automation", &mut p, &mut s);
        assert!(!checked("Show Track Automation", &p, &s));
        assert!(checked("Show Region Automation", &p, &s));
        s.mixer.auto_editor.track = Some(0);
        apply("Hide All Automation", &mut p, &mut s);
        assert_eq!(s.auto_lanes.shown, None);
        assert_eq!(s.mixer.auto_editor.track, None);
    }

    const BAND: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 106.0));

    /// The lanes alone, 100 px a beat.
    fn lanes<'a>(p: &'a mut Project, view: &'a mut LaneView) -> impl FnMut(&mut Ui) + 'a {
        move |ui| {
            show(
                ui,
                p,
                view,
                BAND,
                &[(0, BAND)],
                &|beat| beat as f32 * 100.0,
                &|x| f64::from(x.max(0.0)) / 100.0,
            );
        }
    }

    fn view(kind: LaneKind) -> LaneView {
        LaneView {
            shown: Some(kind),
            ..LaneView::default()
        }
    }

    #[test]
    fn a_click_adds_a_point_a_drag_moves_it_and_a_right_click_removes_it() {
        let mut p = Project::demo();
        p.tracks[0].auto.shown = AutoTarget::Pan;
        let mut view = view(LaneKind::Track);
        let mut h = Harness::new(400.0, 200.0);
        h.settle(lanes(&mut p, &mut view));
        // The top of the lane is hard right, the middle is centre.
        h.click(pos2(200.0, 53.0), lanes(&mut p, &mut view));
        assert_eq!(p.tracks[0].auto.pan.len(), 1);
        assert!((p.tracks[0].auto.pan[0].beat - 2.0).abs() < 0.01);
        assert!(p.tracks[0].auto.pan[0].value.abs() < 0.02);
        assert_eq!(p.tracks[0].auto.mode, AutoMode::Read);
        let path = [pos2(200.0, 53.0), pos2(250.0, 30.0), pos2(300.0, 3.0)];
        h.drag(
            &path,
            egui::PointerButton::Primary,
            lanes(&mut p, &mut view),
        );
        assert_eq!(p.tracks[0].auto.pan.len(), 1);
        let point = p.tracks[0].auto.pan[0];
        assert!((point.beat - 3.0).abs() < 0.05, "{}", point.beat);
        assert!(point.value > 0.95);
        h.right_click(pos2(300.0, 4.0), lanes(&mut p, &mut view));
        assert!(p.tracks[0].auto.pan.is_empty());
    }

    #[test]
    fn region_lanes_are_edited_in_the_region_under_the_pointer() {
        let mut p = Project::demo();
        p.tracks[0].auto.shown = AutoTarget::Pan;
        p.tracks[0].regions[0].start_bar = 1.25;
        let mut view = view(LaneKind::Region);
        let mut h = Harness::new(400.0, 200.0);
        h.settle(lanes(&mut p, &mut view));
        h.click(pos2(300.0, 53.0), lanes(&mut p, &mut view));
        let points = p.tracks[0].regions[0].auto.lane(AutoTarget::Pan);
        assert_eq!(points.len(), 1);
        // The region starts one beat into the song.
        assert!((points[0].beat - 2.0).abs() < 0.05, "{}", points[0].beat);
        assert!(p.tracks[0].auto.pan.is_empty());
    }
}

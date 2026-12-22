//! View > Show Track Automation / Show Region Automation / Hide All Automation: automation lanes
//! drawn over the tracks, as in Logic Pro. A click on a lane adds a point, a drag moves it, a
//! double-click or a right-click removes it. Track lanes belong to the track; region lanes to
//! the region under the pointer, with beats counted from its start.
use crate::automation::{frac_of, lane_label, value_of};
use crate::automation_select::{self, LaneTool};
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::model::{AutoMode, AutoPoint, AutoTarget, Project, Track, TrackKind};
use crate::region_automation::{region_at, static_value};
use crate::UiState;
use egui::{pos2, vec2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui};
use prowave_engine::{lane_value, MAX_AUTO_POINTS};

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: CHECKABLE,
    enabled,
    checked,
    apply,
    ..Feature::NONE
};

const LABELS: &[&str] = &[
    "Show Track Automation",
    "Show Region Automation",
    "Hide All Automation",
];
const CHECKABLE: &[&str] = &["Show Track Automation", "Show Region Automation"];

/// Which automation the lanes over the tracks show and edit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LaneKind {
    Track,
    Region,
}

/// The lanes over the tracks.
#[derive(Default)]
pub struct LaneView {
    pub shown: Option<LaneKind>,
    /// The tool in hand, as far as the lanes are concerned.
    pub tool: LaneTool,
    pub(crate) selection: automation_select::State,
    drag: Option<Held>,
}

/// The point being dragged.
#[derive(Clone, Copy)]
struct Held {
    track: usize,
    region: Option<usize>,
    index: usize,
}

/// How close to a point a click has to be, in pixels.
const GRAB: f32 = 7.0;
const LANE_FILL: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 130);
const CURVE: Color32 = Color32::from_rgb(0xf0, 0xc0, 0x40);
const REGION_CURVE: Color32 = Color32::from_rgb(0x60, 0xd0, 0xf0);
/// The curve of a lane without points: the control's own value.
const IDLE: Color32 = Color32::from_rgb(0x90, 0x90, 0x90);

fn enabled(label: &str, _p: &Project, s: &UiState) -> bool {
    match label {
        "Hide All Automation" => {
            s.auto_lanes.shown.is_some() || s.mixer.auto_editor.track.is_some()
        }
        _ => true,
    }
}

fn checked(label: &str, _p: &Project, s: &UiState) -> bool {
    match label {
        "Show Track Automation" => s.auto_lanes.shown == Some(LaneKind::Track),
        "Show Region Automation" => s.auto_lanes.shown == Some(LaneKind::Region),
        _ => false,
    }
}

fn apply(label: &str, _p: &mut Project, s: &mut UiState) {
    let toggle = |shown: Option<LaneKind>, kind| (shown != Some(kind)).then_some(kind);
    s.auto_lanes.drag = None;
    match label {
        "Show Track Automation" => {
            s.auto_lanes.shown = toggle(s.auto_lanes.shown, LaneKind::Track);
        }
        "Show Region Automation" => {
            s.auto_lanes.shown = toggle(s.auto_lanes.shown, LaneKind::Region);
        }
        _ => {
            s.auto_lanes.shown = None;
            s.mixer.auto_editor.track = None;
        }
    }
}

/// Maps between a lane's beats and values and the screen.
struct Scale<'a> {
    band: Rect,
    target: AutoTarget,
    /// The beat of the song the lane's beat 0 is at.
    origin: f64,
    x_of: &'a dyn Fn(f64) -> f32,
    beat_of: &'a dyn Fn(f32) -> f64,
}

impl Scale<'_> {
    fn y(&self, value: f32) -> f32 {
        let inner = self.band.shrink2(vec2(0.0, 3.0));
        inner.bottom() - frac_of(self.target, value) * inner.height()
    }

    fn pos(&self, beat: f64, value: f32) -> Pos2 {
        pos2((self.x_of)(self.origin + beat), self.y(value))
    }

    /// The lane beat and value under `at`.
    fn read(&self, at: Pos2) -> (f64, f32) {
        let inner = self.band.shrink2(vec2(0.0, 3.0));
        let beat = ((self.beat_of)(at.x) - self.origin).max(0.0);
        let f = (inner.bottom() - at.y) / inner.height().max(1.0);
        (beat, value_of(self.target, f))
    }

    /// The point within reach of `at`.
    fn near(&self, points: &[AutoPoint], at: Pos2) -> Option<usize> {
        points
            .iter()
            .map(|p| self.pos(p.beat, p.value).distance(at))
            .enumerate()
            .filter(|&(_, d)| d <= GRAB)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// The curve of `points` (with `idle` where there are none) between two screen positions.
    fn draw(
        &self,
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
        let value = |x: f32| lane_value(points, (self.beat_of)(x) - self.origin).unwrap_or(idle);
        let mut xs: Vec<f32> = (0..)
            .map(|k| left + 3.0 * k as f32)
            .take_while(|&x| x < right)
            .collect();
        xs.push(right);
        xs.extend(
            points
                .iter()
                .map(|p| (self.x_of)(self.origin + p.beat))
                .filter(|&x| x > left && x < right),
        );
        xs.sort_by(f32::total_cmp);
        let line: Vec<Pos2> = xs.into_iter().map(|x| pos2(x, self.y(value(x)))).collect();
        let color = if points.is_empty() { IDLE } else { color };
        g.add(Shape::line(line, Stroke::new(1.5, color)));
        for p in points {
            let at = self.pos(p.beat, p.value);
            if at.x >= left - 1.0 && at.x <= right + 1.0 {
                g.circle_filled(at, 3.0, color);
            }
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
    if resp.double_clicked() || resp.secondary_clicked() {
        let i = scale.near(points, at)?;
        let mut new = points.to_vec();
        new.remove(i);
        return Some(new);
    }
    let add = |new: &mut Vec<AutoPoint>, at: Pos2| -> usize {
        let (beat, value) = scale.read(at);
        let i = new.partition_point(|p| p.beat <= beat);
        new.insert(i, AutoPoint::new(beat, value));
        i
    };
    if resp.clicked() {
        if scale.near(points, at).is_some() || points.len() >= MAX_AUTO_POINTS {
            return None;
        }
        let mut new = points.to_vec();
        add(&mut new, at);
        return Some(new);
    }
    if resp.drag_started_by(egui::PointerButton::Primary) {
        let from = origin.unwrap_or(at);
        let mut new = points.to_vec();
        let index = match scale.near(points, from) {
            Some(i) => i,
            None if points.len() < MAX_AUTO_POINTS => add(&mut new, from),
            None => return None,
        };
        *held = Some(Held {
            track,
            region,
            index,
        });
        return Some(new);
    }
    let h = held.filter(|h| h.track == track && h.region == region)?;
    if !resp.dragged() || h.index >= points.len() {
        return None;
    }
    let (beat, value) = scale.read(at);
    // A point stays between its neighbours.
    let lo = h.index.checked_sub(1).map_or(0.0, |i| points[i].beat);
    let hi = points.get(h.index + 1).map_or(f64::MAX, |p| p.beat);
    let mut new = points.to_vec();
    new[h.index].beat = beat.clamp(lo, hi.max(lo));
    new[h.index].value = value;
    Some(new)
}

/// The list of what the lane of `t` can show.
fn choose_target(ui: &mut Ui, t: &mut Track) {
    let mut pick = None;
    let title = format!("{} ▾", lane_label(t, t.auto.shown));
    ui.menu_button(egui::RichText::new(title).size(10.5), |ui| {
        let item = |ui: &mut Ui, label: &str, target, pick: &mut Option<AutoTarget>| {
            if ui.button(label).clicked() {
                *pick = Some(target);
                ui.close();
            }
        };
        item(ui, tr("Volume"), AutoTarget::Volume, &mut pick);
        item(ui, tr("Pan"), AutoTarget::Pan, &mut pick);
        for (label, target) in crate::atmos::lane_choices(t) {
            item(ui, label, target, &mut pick);
        }
        for (slot, send) in t.sends.iter().enumerate() {
            if send.bus.is_some() {
                let label = trf("Send {}", &[&(slot + 1)]);
                let target = AutoTarget::Send { slot: slot as u8 };
                item(ui, &label, target, &mut pick);
            }
        }
        crate::instrument_automation::menu(ui, t, &mut pick);
        for (slot, insert) in t.inserts.iter().enumerate() {
            if insert.hosted != 0 {
                continue;
            }
            ui.menu_button(insert.name(), |ui| {
                for (param, info) in insert.kind.params().iter().enumerate() {
                    let target = AutoTarget::Fx {
                        slot: slot as u8,
                        param: param as u8,
                    };
                    item(ui, info.name, target, &mut pick);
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
        if shown.height() < 8.0 || p.tracks[ti].kind == TrackKind::Folder {
            continue;
        }
        g.rect_filled(shown, 0.0, LANE_FILL);
        let resp = ui.interact(
            shown,
            egui::Id::unique(("automation_lane", ti)),
            Sense::click_and_drag(),
        );
        let target = p.tracks[ti].auto.shown;
        let idle = static_value(&p.tracks[ti], target);
        let base = Scale {
            band,
            target,
            origin: 0.0,
            x_of,
            beat_of,
        };
        match kind {
            LaneKind::Track => {
                let points = p.tracks[ti].auto.lane(target).to_vec();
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
                        &|at| base.read(at),
                    )
                };
                if let Some(new) = new {
                    let auto = &mut p.tracks[ti].auto;
                    *auto.lane_mut(target) = new;
                    auto.prune();
                    // Drawing automation makes the track play it, as in Logic.
                    if auto.mode == AutoMode::Off {
                        auto.mode = AutoMode::Read;
                    }
                }
                let points = p.tracks[ti].auto.lane(target);
                base.draw(&g, points, idle, (shown.left(), shown.right()), CURVE);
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
                    let region = &p.tracks[ti].regions[ri];
                    let (start, len) = (p.region_start_beats(region), p.region_len_beats(region));
                    let points = region.auto.lane(target).to_vec();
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
                            &|at| scale.read(at),
                        )
                    };
                    if let Some(mut new) = new {
                        for point in &mut new {
                            point.beat = point.beat.min(len);
                        }
                        let auto = &mut p.tracks[ti].regions[ri].auto;
                        *auto.lane_mut(target) = new;
                        auto.prune();
                    }
                }
                let t = &p.tracks[ti];
                for r in &t.regions {
                    let (start, end) = (p.region_start_beats(r), p.region_end_beats(r));
                    let span = (x_of(start).max(shown.left()), x_of(end).min(shown.right()));
                    let scale = Scale {
                        band,
                        target,
                        origin: start,
                        x_of,
                        beat_of,
                    };
                    scale.draw(&g, r.auto.lane(target), idle, span, REGION_CURVE);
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

//! Automation lanes over the tracks (View > Show Track or Region Automation): their curves and
//! points, the list of what each shows, and what a pointer does on them. The editing is the
//! studio's; lanes are only built and painted for the rows in view.

use gpui::{
    div, Context, Div, InteractiveElement, MouseButton, ParentElement, Pixels, Point, Rgba,
    Stateful, Styled, Window,
};
use prowave_document::i18n::tr;
use prowave_document::model::{AutoPoint, AutoTarget, Project, Track};
use prowave_document::region_automation::{region_at, static_value};
use prowave_studio::automation_lanes::{self as lanes, Held, LaneKind, Scale};
use prowave_studio::automation_select::LaneTool;
use prowave_studio::native_popup::Item;
use prowave_studio::session::Session;
use prowave_studio::tracks_area::TrackTool;
use prowave_ui_kit::dp;

use super::geometry::Geo;
use super::paint::Scene;
use super::pointer::{Gesture, Kind};
use super::Look;
use crate::shell::canvas::{alpha, Area, Canvas, BLACK, WHITE};
use crate::shell::{choices, Shell};

/// The least of a lane that has to show for it to be drawn and taken.
const SHOWS: f32 = 8.0;
/// Radius of a point's dot.
const DOT: f32 = 3.0;
/// With fewer points of width than this to each point in view, the dots would only hide the
/// curve: they are left out until the lane is zoomed in.
const ROOM: f32 = 4.0;

/// The lane of the automation tool `tool`.
fn lane_tool(tool: TrackTool) -> LaneTool {
    match tool {
        TrackTool::AutomationSelect => LaneTool::Select,
        TrackTool::AutomationCurve => LaneTool::Curve,
        _ => LaneTool::Pointer,
    }
}

/// The band of each lane that shows between `top` and `bottom` of the lanes, with its track.
fn bands<'a>(
    p: &'a Project,
    geo: &'a Geo,
    (top, bottom): (f32, f32),
) -> impl Iterator<Item = (usize, Area)> + 'a {
    geo.rows
        .iter()
        .enumerate()
        .filter(|(_, &(_, h))| h > 0.0)
        .filter_map(move |(t, &(y, h))| {
            let (head, end) = lanes::band(p, t, h)?;
            let band = Area::new(0.0, y + head, f32::MAX, end - head);
            let showing = band.bottom().min(bottom) - band.y.max(top);
            (showing >= SHOWS).then_some((t, band))
        })
}

/// Runs `with` on the scale of the lane of `track`, or of its region `region`, in the lanes'
/// own points.
fn scaled<R>(
    p: &Project,
    geo: &Geo,
    track: usize,
    region: Option<usize>,
    with: impl FnOnce(&Scale) -> R,
) -> Option<R> {
    let &(y, h) = geo.rows.get(track)?;
    let (head, end) = lanes::band(p, track, h)?;
    let t = p.tracks.get(track)?;
    let origin = match region {
        Some(r) => p.region_start_beats(t.regions.get(r)?),
        None => 0.0,
    };
    Some(with(&Scale {
        top: y + head,
        height: end - head,
        target: t.auto.shown,
        origin,
        x_of: &|beat| geo.x_of(beat),
        beat_of: &|x| geo.beat_of(x),
    }))
}

/// The lane under (`x`, `y`): its track and, for region automation, the region there.
fn lane_at(
    session: &Session,
    geo: &Geo,
    (x, y): (f32, f32),
    seen: (f32, f32),
) -> Option<(usize, Option<usize>)> {
    let kind = session.ui.auto_lanes.shown?;
    let p = &session.project;
    let (t, _) = bands(p, geo, seen).find(|(_, b)| y >= b.y && y < b.bottom())?;
    let region = match kind {
        LaneKind::Track => None,
        // A region lane with no region under the pointer takes the press and does nothing.
        LaneKind::Region => Some(region_at(p, &p.tracks[t], geo.beat_of(x)).unwrap_or(usize::MAX)),
    };
    Some((t, region))
}

impl Shell {
    /// The rows in view, from the top of the first track.
    fn lanes_seen(&self, window: &Window) -> (f32, f32) {
        let top = self.session.ui.tracks.scroll_y;
        (top, top + self.lanes_size(window).1)
    }

    /// The automation lane a press at (`x`, `y`) lands on, as a gesture. The Zoom and Marquee
    /// tools work through the lanes.
    pub(super) fn automation_at(
        &mut self,
        geo: &Geo,
        at: (f32, f32),
        tool: TrackTool,
        window: &Window,
    ) -> Option<Kind> {
        if matches!(tool, TrackTool::Zoom | TrackTool::Marquee) {
            return None;
        }
        // An automation tool just taken up shows the lanes it works on.
        let s = &mut self.session.ui;
        if s.tracks.tools.takes_up_automation(tool) && s.auto_lanes.shown.is_none() {
            s.auto_lanes.shown = Some(LaneKind::Track);
        }
        let (track, region) = lane_at(&self.session, geo, at, self.lanes_seen(window))?;
        Some(Kind::Automation { track, region })
    }

    /// The right button on a lane removes the point under it. Returns whether there was a lane.
    pub(super) fn automation_right(
        &mut self,
        geo: &Geo,
        at: (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((track, region)) = lane_at(&self.session, geo, at, self.lanes_seen(window)) else {
            return false;
        };
        if region != Some(usize::MAX) {
            let p = &mut self.session.project;
            let new = scaled(p, geo, track, region, |scale| {
                let points = lanes::points(p, track, region, scale.target);
                lanes::removed(points, scale, at).map(|new| (scale.target, new))
            });
            if let Some(Some((target, new))) = new {
                lanes::write(p, track, region, target, new);
                self.acted(window, cx);
            }
        }
        true
    }

    /// A lane's drag moved to `at`; `first` is its first move past a click.
    pub(super) fn automation_drag(
        &mut self,
        geo: &Geo,
        gesture: &Gesture,
        at: (f32, f32),
        first: bool,
    ) {
        let Kind::Automation { track, region } = gesture.kind else {
            return;
        };
        if region == Some(usize::MAX) {
            return;
        }
        let tool = lane_tool(gesture.tool);
        let (p, view) = (&mut self.session.project, &mut self.session.ui.auto_lanes);
        let new = scaled(p, geo, track, region, |scale| {
            let target = scale.target;
            let points = lanes::points(p, track, region, target);
            let new = if tool == LaneTool::Pointer {
                if first {
                    lanes::grabbed(points, scale, gesture.from).map(|(new, index)| {
                        view.drag = Some(Held {
                            track,
                            region,
                            index,
                        });
                        new
                    })
                } else {
                    let held = view.drag.filter(|h| h.track == track && h.region == region);
                    held.and_then(|h| lanes::dragged(points, h.index, scale.read(at)))
                }
            } else {
                let lane = (track, region);
                if first {
                    let from = scale.read(gesture.from);
                    view.selection.begin(tool, lane, target, points, from);
                }
                view.selection.drag_to(lane, target, points, scale.read(at))
            };
            new.map(|new| (target, new))
        });
        if let Some(Some((target, new))) = new {
            lanes::write(p, track, region, target, new);
        }
    }

    /// A lane's press let go where it was made.
    pub(super) fn automation_click(&mut self, geo: &Geo, gesture: &Gesture, at: (f32, f32)) {
        let Kind::Automation { track, region } = gesture.kind else {
            return;
        };
        let tool = lane_tool(gesture.tool);
        if tool != LaneTool::Pointer {
            self.session.ui.auto_lanes.selection.click(tool);
            return;
        }
        if region == Some(usize::MAX) {
            return;
        }
        let twice = gesture.clicks >= 2;
        let p = &mut self.session.project;
        let new = scaled(p, geo, track, region, |scale| {
            let points = lanes::points(p, track, region, scale.target);
            let new = if twice {
                lanes::removed(points, scale, at)
            } else {
                lanes::clicked(points, scale, at)
            };
            new.map(|new| (scale.target, new))
        });
        if let Some(Some((target, new))) = new {
            lanes::write(p, track, region, target, new);
        }
    }

    /// An automation tool just taken up shows the lanes it works on; a drag on lanes that
    /// have been hidden is over.
    pub(super) fn follow_lane_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = &mut self.session.ui;
        if s.tracks.tools.takes_up_automation(s.tracks.tool) && s.auto_lanes.shown.is_none() {
            s.auto_lanes.shown = Some(LaneKind::Track);
        }
        let on_lane = matches!(
            self.tracks.gesture,
            Some(Gesture {
                kind: Kind::Automation { .. },
                ..
            })
        );
        if on_lane && s.auto_lanes.shown.is_none() {
            self.tracks.gesture = None;
            self.automation_end();
            self.drag_dropped(window, cx);
        }
    }

    /// The end of a lane's drag, also when the lanes are taken away under it.
    pub(super) fn automation_end(&mut self) {
        let view = &mut self.session.ui.auto_lanes;
        view.drag = None;
        view.selection.end();
    }

    /// Delete or Backspace with the Automation Select or Curve tool removes the points of the
    /// selected stretch. Returns whether there was one: nothing else is deleted then.
    pub(in crate::shell) fn automation_delete(&mut self) -> bool {
        let s = &mut self.session.ui;
        let tool = lane_tool(s.tracks.tool);
        if s.auto_lanes.shown.is_none() || tool == LaneTool::Pointer {
            return false;
        }
        let Some(((track, region), ..)) = s.auto_lanes.selection.range() else {
            return false;
        };
        let p = &mut self.session.project;
        let Some(t) = p.tracks.get(track) else {
            return false;
        };
        let target = t.auto.shown;
        let points = lanes::points(p, track, region, target).to_vec();
        if let Some(new) = s.auto_lanes.selection.delete(&points) {
            lanes::write(p, track, region, target, new);
        }
        true
    }

    /// The list of what the lane of `track` can show.
    fn open_lane_choices(
        &mut self,
        track: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(t) = self.session.project.tracks.get(track) else {
            return;
        };
        let menu = choices::studio_menu(choice_items(t));
        self.show_at(
            menu,
            at,
            move |shell, target, _, _| {
                if let Some(t) = shell.session.project.tracks.get_mut(track) {
                    t.auto.shown = target;
                }
            },
            window,
            cx,
        );
    }
}

fn choice_items(t: &Track) -> Vec<Item<AutoTarget>> {
    let line = |(label, target): (String, AutoTarget)| Item::Action {
        text: label,
        enabled: true,
        checked: target == t.auto.shown,
        action: target,
    };
    let choices = lanes::choices(t);
    let mut items: Vec<Item<AutoTarget>> = choices.strip.into_iter().map(line).collect();
    if let Some((name, params)) = choices.instrument {
        let below = std::iter::once(Item::Label(tr("Controls").to_string()))
            .chain(params.into_iter().map(line))
            .collect();
        items.push(Item::Sub {
            text: name,
            enabled: true,
            items: below,
        });
    }
    items.extend(choices.inserts.into_iter().map(|(name, params)| Item::Sub {
        text: name,
        enabled: true,
        items: params.into_iter().map(line).collect(),
    }));
    items
}

/// The button at the left of each lane in view that says what it shows.
pub(super) fn choosers(look: &Look) -> Vec<Stateful<Div>> {
    if look.view().auto_lanes.shown.is_none() {
        return Vec::new();
    }
    let geo = Geo::new(look.session);
    let v = &look.view().tracks;
    let size = look.tracks.view.get().size;
    let height = f32::from(size.height) / look.point;
    let p = look.project();
    bands(p, &geo, (v.scroll_y, v.scroll_y + height))
        .map(|(t, band)| {
            let top = band.y.max(v.scroll_y) - v.scroll_y + 1.0;
            let shell = look.shell.clone();
            div()
                .id(("auto-choose", t))
                .debug_selector(move || format!("auto-choose-{t}"))
                .occlude()
                .absolute()
                .left(dp(3.0))
                .top(dp(top))
                .h(dp(14.0))
                .flex()
                .items_center()
                .px(dp(5.0))
                .rounded(dp(3.0))
                .bg(alpha(BLACK, 0.6))
                .text_size(dp(10.5))
                .text_color(look.theme.text)
                .child(format!("{} ▾", lanes::shown_label(&p.tracks[t])))
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    let at = event.position;
                    shell.update(cx, |shell, cx| shell.open_lane_choices(t, at, window, cx));
                })
        })
        .collect()
}

/// The curve of `points` (the control's own value `idle` where there are none) from `left` to
/// `right`, and its points.
fn curve(
    c: &mut Canvas,
    scale: &Scale,
    points: &[AutoPoint],
    idle: f32,
    (left, right): (f32, f32),
    color: Rgba,
) {
    if right <= left {
        return;
    }
    let line = scale.line(points, idle, (left, right));
    let seen = scale.seen(points, (left, right));
    if seen.len() as f32 * ROOM <= right - left {
        c.line(&line, 1.5, color);
        for p in &points[seen] {
            let (x, y) = scale.pos(p.beat, p.value);
            if x >= left - 1.0 && x <= right + 1.0 {
                c.round(
                    Area::new(x - DOT, y - DOT, 2.0 * DOT, 2.0 * DOT),
                    DOT,
                    color,
                );
            }
        }
        return;
    }
    // Too many to tell apart: the span of each column, as a waveform is drawn.
    for (x, width, low, high) in columns(&line) {
        c.rect(Area::new(x, low - 0.75, width, high - low + 1.5), color);
    }
}

/// Width of a column of a crowded lane.
const COLUMN: f32 = 1.5;

/// Where a crowded line runs in each column it crosses: left edge, width up to the next, and
/// highest and lowest, up to where the next begins, so that the columns join.
fn columns(line: &[(f32, f32)]) -> impl Iterator<Item = (f32, f32, f32, f32)> + '_ {
    let column = |x: f32| (x / COLUMN).floor();
    let mut runs = line
        .chunk_by(move |a, b| column(a.0) == column(b.0))
        .peekable();
    std::iter::from_fn(move || {
        let run = runs.next()?;
        let x = column(run[0].0) * COLUMN;
        let next = runs.peek().map(|next| next[0]);
        let width = next.map_or(COLUMN, |n| column(n.0) * COLUMN - x);
        let ys = run.iter().chain(next.as_ref()).map(|p| p.1);
        let low = ys.clone().fold(f32::MAX, f32::min);
        Some((x, width, low, ys.fold(f32::MIN, f32::max)))
    })
}

/// The lanes over the rows in view.
pub(super) fn paint(c: &mut Canvas, scene: &Scene, seen: Area) {
    let s = &scene.session.ui;
    let Some(kind) = s.auto_lanes.shown else {
        return;
    };
    let (p, geo, theme) = (&scene.session.project, scene.geo, scene.theme);
    let select = lane_tool(s.tracks.tool) == LaneTool::Select;
    for (t, band) in bands(p, geo, (seen.y, seen.bottom())) {
        let shown = Area::new(seen.x, band.y, seen.w, band.h).intersect(&seen);
        let track = &p.tracks[t];
        let target = track.auto.shown;
        let idle = static_value(track, target);
        c.layer(|c| {
            c.clip(shown, |c| {
                c.rect(shown, alpha(BLACK, 0.51));
                let lit = |points: &[AutoPoint], color| {
                    if points.is_empty() {
                        theme.automation_idle
                    } else {
                        color
                    }
                };
                match kind {
                    LaneKind::Track => {
                        scaled(p, geo, t, None, |scale| {
                            let points = lanes::points(p, t, None, target);
                            let color = lit(points, theme.automation_curve);
                            curve(c, scale, points, idle, (seen.x, seen.right()), color);
                        });
                    }
                    LaneKind::Region => {
                        for (r, region) in track.regions.iter().enumerate() {
                            let left = geo.x_of(p.region_start_beats(region)).max(seen.x);
                            let right = geo.x_of(p.region_end_beats(region)).min(seen.right());
                            if right <= left {
                                continue;
                            }
                            scaled(p, geo, t, Some(r), |scale| {
                                let points = region.auto.lane(target);
                                let color = lit(points, theme.automation_region);
                                curve(c, scale, points, idle, (left, right), color);
                            });
                        }
                    }
                }
                // The stretch the Automation Select tool has chosen.
                let range = s.auto_lanes.selection.range().filter(|_| select);
                if let Some(((track, region), from, to)) = range {
                    if track == t {
                        let origin = region
                            .and_then(|r| p.tracks[t].regions.get(r))
                            .map_or(0.0, |r| p.region_start_beats(r));
                        let (x0, x1) = (geo.x_of(origin + from), geo.x_of(origin + to));
                        c.rect(Area::new(x0, band.y, x1 - x0, band.h), alpha(WHITE, 0.14));
                    }
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{columns, COLUMN};

    #[test]
    fn a_crowded_line_keeps_the_extremes_of_every_column_and_leaves_no_gap() {
        let line: Vec<(f32, f32)> = (0..600)
            .map(|i| (i as f32 / 100.0, (i % 7) as f32))
            .collect();
        let spans: Vec<_> = columns(&line).collect();
        assert_eq!(spans.len(), 4);
        for (i, &(x, width, low, high)) in spans.iter().enumerate() {
            assert_eq!((x, width), (i as f32 * COLUMN, COLUMN));
            assert_eq!((low, high), (0.0, 6.0));
        }
        // Vertices three points apart: each column reaches the next one.
        let spans: Vec<_> = columns(&[(0.0, 1.0), (3.0, 5.0), (6.0, 2.0)]).collect();
        assert_eq!(
            spans,
            [
                (0.0, 3.0, 1.0, 5.0),
                (3.0, 3.0, 2.0, 5.0),
                (6.0, COLUMN, 2.0, 2.0)
            ]
        );
    }
}

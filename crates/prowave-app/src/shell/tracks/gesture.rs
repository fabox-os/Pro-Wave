//! The pointer of a gesture moving and being let go: the studio's gesture functions, step by
//! step, in the same order as the egui app calls them.

use gpui::{App, Context, Modifiers, Pixels, Point, Window};
use prowave_document::i18n::tr;
use prowave_document::model::TrackKind;
use prowave_studio::editor_pane::Pane;
use prowave_studio::tracks_area::{self as area, tools, TrackTool};
use prowave_studio::{ebbtide, spotlight, Bottom};

use super::geometry::{Geo, Part};
use super::pointer::{points, span, Drag, Gesture, Keys, Kind, DRAG_FROM};
use super::Overlay;
use crate::shell::Shell;

/// The box between two corners.
fn corners((ax, ay): (f32, f32), (bx, by): (f32, f32)) -> crate::shell::canvas::Area {
    crate::shell::canvas::Area::new(ax.min(bx), ay.min(by), (bx - ax).abs(), (by - ay).abs())
}

impl Shell {
    /// The pointer moved during a gesture, to (`x`, `y`) of the lanes.
    pub(super) fn lanes_moved(
        &mut self,
        (x, y): (f32, f32),
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut gesture) = self.tracks.gesture.take() else {
            return;
        };
        let (fx, fy) = gesture.from;
        let first = !gesture.moved && (x - fx).hypot(y - fy) >= DRAG_FROM;
        gesture.moved |= first;
        if gesture.moved {
            let geo = Geo::new(&self.session);
            if matches!(gesture.kind, Kind::Automation { .. }) {
                self.automation_drag(&geo, &gesture, (x, y), first);
            } else {
                if first {
                    self.drag_begins(&geo, &mut gesture, cx);
                }
                self.drag_to(&geo, &mut gesture, (x, y), Keys::of(modifiers, cx));
            }
        }
        self.tracks.gesture = Some(gesture);
        self.tick(window, cx);
    }

    /// The first move past a click: what is dragged is decided here.
    fn drag_begins(&mut self, geo: &Geo, gesture: &mut Gesture, _cx: &App) {
        let (fx, fy) = gesture.from;
        let beat = geo.beat_of(fx);
        let snapped = self.grid(geo).snap(beat);
        let fades = match &gesture.kind {
            Kind::Region { at, .. } => self.fades(gesture, *at),
            _ => false,
        };
        let (tool, keys) = (gesture.tool, gesture.keys);
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let v = &mut s.tracks;
        match &mut gesture.kind {
            Kind::Region { at, part, drag } => {
                let at = *at;
                *drag = match tool {
                    _ if *part == Part::Loop => Drag::Loop,
                    _ if points(tool)
                        && matches!(part, Part::Left | Part::Right)
                        && area::resize_begin(p, v, at, *part == Part::Left) =>
                    {
                        Drag::Resize
                    }
                    TrackTool::Gain => {
                        tools::gain_begin(p, v, at, Some(fy));
                        Drag::Gain
                    }
                    TrackTool::Slide | TrackTool::Rotate => {
                        if tools::content_begin(p, v, &mut s.status, at, Some(beat)) {
                            Drag::Content
                        } else {
                            Drag::None
                        }
                    }
                    _ if fades => {
                        area::fade_press(p, v, at, (beat, fy), keys.reshape, keys.alt);
                        Drag::Fade
                    }
                    TrackTool::Pointer | TrackTool::Pencil | TrackTool::Fade | TrackTool::Flex => {
                        let full = span(p, geo, at);
                        let marker = area::flex_marker_under(p, at, full, fx);
                        // The Flex tool moves a region only once it has its Flex edit.
                        if let Some((marker, seconds)) = marker {
                            v.flex_drag = Some((at.0, at.1, marker, seconds));
                            s.flex.marker_dragging = true;
                            Drag::Flex { marker, seconds }
                        } else if tool == TrackTool::Flex && !tools::has_flex(p, at) {
                            Drag::None
                        } else if keys.alt {
                            match area::copy_begin(p, v, at, beat) {
                                Some(copy) => Drag::Copy(copy),
                                None => Drag::None,
                            }
                        } else {
                            area::grab_region(p, v, at);
                            area::begin_move(p, v, at, beat);
                            Drag::Move
                        }
                    }
                    _ => Drag::None,
                };
            }
            Kind::Pencil(row) => {
                area::pencil_press(p, v, *row, snapped, false);
            }
            Kind::Swipe(at, _) => {
                let start = region_start(p, *at);
                let grab = snapped_from(snapped, start);
                area::swipe_begin(p, v, *at, grab);
            }
            _ => {}
        }
    }

    fn drag_to(&mut self, geo: &Geo, gesture: &mut Gesture, (x, y): (f32, f32), keys: Keys) {
        let beat = geo.beat_of(x);
        let grid = self.grid(geo);
        let snapped = grid.snap(beat);
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let v = &mut s.tracks;
        let overlay = &mut self.tracks.overlay;
        overlay.readout = None;
        match &gesture.kind {
            Kind::Region { at, drag, .. } => match *drag {
                Drag::Move | Drag::Copy(_) => {
                    let moving = match *drag {
                        Drag::Copy(copy) => copy,
                        _ => *at,
                    };
                    v.row_offset = geo
                        .row_at(y)
                        .map_or(v.row_offset, |to| row_offset(p, moving.0, to));
                    area::move_to(p, v, moving, beat, |b| grid.snap(b));
                }
                Drag::Resize => area::resize_to(p, v, snapped),
                Drag::Loop => {
                    area::loop_to(p, *at, snapped);
                    p.song_rev += 1;
                }
                Drag::Gain => {
                    if let Some(db) = tools::gain_to(p, v, *at, y) {
                        overlay.readout = Some((x, y, format!("{db:+.1} dB")));
                    }
                }
                Drag::Content => {
                    let mut changed = false;
                    let rotate = gesture.tool == TrackTool::Rotate;
                    let status = &mut s.status;
                    let snap = |b: f64| grid.snap(b);
                    if let Some(moved) = tools::content_to(
                        p,
                        v,
                        status,
                        *at,
                        rotate,
                        Some(beat),
                        &snap,
                        false,
                        &mut changed,
                    ) {
                        overlay.readout = Some((x, y, format!("{moved:+.3}")));
                    }
                    if changed {
                        p.song_rev += 1;
                    }
                }
                Drag::Fade => area::fade_to(p, v, *at, (beat, y)),
                Drag::Flex { marker, seconds } => {
                    let full = span(p, geo, *at);
                    area::drag_flex_marker(p, *at, (marker, seconds), full, x);
                }
                Drag::Pending | Drag::None => {}
            },
            Kind::Pencil(_) => {
                area::pencil_to(p, v, snapped);
                p.song_rev += 1;
            }
            Kind::Height(i) => {
                let top = geo.rows.get(*i).map_or(0.0, |r| r.0);
                area::set_track_height(p, v, *i, y - top);
            }
            Kind::Marquee => {
                if let Some(row) = geo.row_at(y) {
                    v.marquee.drag((snapped, row));
                }
            }
            Kind::Zoom => overlay.band = Some(corners(gesture.from, (x, y))),
            Kind::Rubber(base) => {
                let band = corners(gesture.from, (x, y));
                overlay.band = Some(band);
                let beats = (geo.beat_of(band.x), geo.beat_of(band.right()));
                area::rubber_select(p, v, &geo.rows, beats, (band.y, band.bottom()), base);
            }
            Kind::Swipe(at, take) => {
                let start = region_start(p, *at);
                area::swipe_to(p, v, *at, *take, snapped_from(snapped, start));
            }
            Kind::Lane(_) | Kind::Solo | Kind::Alternative(..) | Kind::Toggle(..) => {}
            Kind::Automation { .. } => {}
        }
        let _ = keys;
    }

    /// The button was let go at (`x`, `y`) of the lanes.
    pub(super) fn lanes_up(
        &mut self,
        (x, y): (f32, f32),
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(gesture) = self.tracks.gesture.take() else {
            return;
        };
        let keys = Keys::of(modifiers, cx);
        self.tracks.overlay = Overlay::default();
        let geo = Geo::new(&self.session);
        match (&gesture.kind, gesture.moved) {
            (Kind::Automation { .. }, moved) => {
                if !moved {
                    self.automation_click(&geo, &gesture, (x, y));
                }
                self.automation_end();
            }
            (_, true) => self.dropped(&geo, &gesture, (x, y)),
            (_, false) => self.clicked(&geo, &gesture, (x, y), keys),
        }
        let v = &mut self.session.ui.tracks;
        match gesture.kind {
            Kind::Marquee => v.marquee.end(),
            Kind::Solo => {
                if let Some(was) = v.spotlight_was.take() {
                    spotlight::end(&mut self.session.project, was);
                }
            }
            Kind::Height(_) | Kind::Rubber(_) | Kind::Zoom => {}
            Kind::Pencil(_) => v.pencil_drag = None,
            _ => {}
        }
        self.driver.dragging = false;
        self.acted(window, cx);
    }

    /// The end of a drag.
    fn dropped(&mut self, geo: &Geo, gesture: &Gesture, (x, y): (f32, f32)) {
        let grid = self.grid(geo);
        let beat = geo.beat_of(x);
        let lanes = (
            self.session.ui.tracks.lanes_w,
            f32::from(self.tracks.view.get().size.height) / self.tracks.point,
        );
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let v = &mut s.tracks;
        let mut changed = false;
        match &gesture.kind {
            Kind::Region { at, drag, .. } => {
                changed = true;
                match *drag {
                    Drag::Move => {
                        area::end_move(p, v, *at);
                    }
                    Drag::Copy(copy) => area::copy_end(p, v, copy),
                    Drag::Resize => area::resize_end(v),
                    Drag::Loop => {}
                    Drag::Gain => v.tools.gain = None,
                    Drag::Content => {
                        let rotate = gesture.tool == TrackTool::Rotate;
                        let snap = |b: f64| grid.snap(b);
                        let status = &mut s.status;
                        let mut ignored = false;
                        tools::content_to(
                            p,
                            v,
                            status,
                            *at,
                            rotate,
                            Some(beat),
                            &snap,
                            true,
                            &mut ignored,
                        );
                    }
                    Drag::Fade => area::fade_end(v),
                    Drag::Flex { .. } => {
                        v.flex_drag = None;
                        s.flex.marker_dragging = false;
                    }
                    Drag::Pending | Drag::None => changed = false,
                }
            }
            Kind::Pencil(_) => changed = true,
            Kind::Zoom => {
                let band = corners(gesture.from, (x, y));
                if band.w > 6.0 {
                    let into = (band.x - v.scroll_x, band.y - v.scroll_y);
                    tools::zoom_to(v, lanes, into, (band.w, band.h));
                } else {
                    tools::zoom_back(v);
                }
            }
            Kind::Swipe(at, _) => {
                v.swipe = None;
                s.status = prowave_document::audio_takes::apply(p, at.0, at.1);
                changed = true;
            }
            _ => {}
        }
        if changed {
            p.song_rev += 1;
        }
    }

    /// A press let go without a drag.
    fn clicked(&mut self, geo: &Geo, gesture: &Gesture, (x, y): (f32, f32), keys: Keys) {
        let snapped = self.grid(geo).snap(geo.beat_of(x));
        let beat = geo.beat_of(x);
        let fades = match &gesture.kind {
            Kind::Region { at, .. } => self.fades(gesture, *at),
            _ => false,
        };
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let v = &mut s.tracks;
        let mut changed = false;
        match &gesture.kind {
            Kind::Region { at, .. } => {
                let at = *at;
                if !gesture.selects() {
                    let mut pending = None;
                    match gesture.tool {
                        TrackTool::Scissors => {
                            let equal = keys.alt;
                            tools::click(
                                gesture.tool,
                                p,
                                v,
                                at,
                                snapped,
                                equal,
                                &mut pending,
                                &mut changed,
                            );
                        }
                        TrackTool::Flex => {}
                        tool => {
                            tools::click(tool, p, v, at, 0.0, false, &mut pending, &mut changed)
                        }
                    }
                    if let Some(change) = pending {
                        changed |= tools::apply(change, p, v, &mut s.status);
                    }
                } else {
                    area::click_region(p, v, at, keys.shift || keys.command);
                    // Option-click with the Fade tool removes the fade under the pointer.
                    if fades && keys.alt {
                        changed |= ebbtide::remove_at(p, at, beat);
                    }
                    if gesture.clicks >= 2 {
                        self.double_clicked(geo, at, x, gesture.tool);
                        return;
                    }
                }
            }
            Kind::Lane(row) => area::click_lane(p, v, *row, None),
            Kind::Rubber(_) => area::click_lane(p, v, geo.row_at(y), None),
            Kind::Pencil(row) => {
                changed = area::pencil_press(p, v, *row, snapped, true);
            }
            Kind::Zoom => tools::zoom_back(v),
            Kind::Alternative(t, k) => {
                p.activate_alternative(*t, *k);
            }
            Kind::Toggle(t, r) => {
                v.select_only(*t, *r);
                let (action, lanes_w) = (area::CtxAction::ToggleTakeFolder(*t, *r), v.lanes_w);
                area::apply_ctx(action, p, s, lanes_w);
            }
            Kind::Swipe(at, take) => {
                // A click picks the whole take.
                area::pick_take(p, *at, *take);
                s.status = prowave_document::audio_takes::apply(p, at.0, at.1);
                changed = true;
            }
            Kind::Height(_) | Kind::Marquee | Kind::Solo | Kind::Automation { .. } => {}
        }
        if changed {
            p.song_rev += 1;
        }
    }

    /// A double click on region `at`: its editor, or a Flex marker on an audio region that
    /// has a Flex edit.
    fn double_clicked(&mut self, geo: &Geo, at: (usize, usize), x: f32, tool: TrackTool) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let Some(track) = p.tracks.get(at.0) else {
            return;
        };
        if track.kind != TrackKind::Audio {
            s.bottom = Bottom::PianoRoll;
        } else if tool != TrackTool::Fade {
            let plain = track
                .regions
                .get(at.1)
                .and_then(|r| r.audio.as_ref())
                .is_some_and(|a| a.flex.is_none());
            if plain {
                s.bottom = Bottom::Pane(Pane::AudioEditor);
            } else {
                let full = span(p, geo, at);
                if let Some(message) = area::flex_double_click(p, at, full, x) {
                    s.status = Some(tr(message).into());
                    p.song_rev += 1;
                }
            }
        }
    }

    /// Called when the pointer's position changes without a gesture, to set its shape.
    pub(super) fn pointer_at(&mut self, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        if self.tracks.hover != at {
            self.tracks.hover = at;
            cx.notify();
        }
    }
}

/// Where region `at` starts, in quarter notes.
fn region_start(p: &prowave_document::model::Project, (t, r): (usize, usize)) -> f64 {
    p.tracks
        .get(t)
        .and_then(|x| x.regions.get(r))
        .map_or(0.0, |x| p.region_start_beats(x))
}

/// Beats into a folder that starts at `start`.
fn snapped_from(snapped: f64, start: f64) -> f32 {
    (snapped - start).max(0.0) as f32
}

/// How many visible tracks `to` is below `from`.
fn row_offset(p: &prowave_document::model::Project, from: usize, to: usize) -> i32 {
    let rows = area::visible_tracks(p);
    let place = |t: usize| rows.iter().position(|&i| i == t);
    match (place(from), place(to)) {
        (Some(a), Some(b)) => b as i32 - a as i32,
        _ => 0,
    }
}

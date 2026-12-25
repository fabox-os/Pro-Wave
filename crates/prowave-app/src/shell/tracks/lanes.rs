//! The lanes' element: the canvas that paints the song under the scroll position and hands the
//! pointer to the gestures.

use gpui::{
    canvas, div, Bounds, Context, CursorStyle, DispatchPhase, Div, DragMoveEvent, Entity,
    ExternalPaths, Hitbox, HitboxBehavior, InteractiveElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Stateful,
    StatefulInteractiveElement, Styled, Window,
};
use prowave_document::i18n::tr;
use prowave_studio::tracks_area::TrackTool;
use prowave_ui_kit::{dp, tooltip, Theme};

use super::geometry::{Geo, Hit, Part};
use super::pointer::{points, Drag, Kind};
use super::{paint, song_beats, Look};
use crate::shell::browse::BrowserDrag;
use crate::shell::canvas::Canvas;
use crate::shell::Shell;

pub(super) fn lanes(look: &Look) -> Stateful<Div> {
    let v = &look.view().tracks;
    let geo = Geo::new(look.session);
    let width = geo.x_of(song_beats(look.session));
    let (sx, sy) = (v.scroll_x, v.scroll_y);
    // The song's whole size, placed where the scroll position says: what tests and screen
    // readers measure.
    let extent = div()
        .debug_selector(|| "lanes".to_string())
        .absolute()
        .left(dp(-sx))
        .top(dp(-sy))
        .w(dp(width))
        .h(dp(geo.height()));
    let shell = look.shell.clone();
    let moved = look.shell.clone();
    let dropped = look.shell.clone();
    let browsed = look.shell.clone();
    let taken = look.shell.clone();
    let view = look.tracks.view.clone();
    let picture = canvas(
        move |bounds, window, _| {
            // The scrollbars were laid out for the last size: draw again when it changed.
            if view.replace(bounds) != bounds {
                window.request_animation_frame();
            }
            window.insert_hitbox(bounds, HitboxBehavior::Normal)
        },
        move |bounds, hitbox, window, cx| {
            let theme = *cx.global::<Theme>();
            let point = f32::from(window.rem_size()) / 16.0;
            let origin = bounds.origin - gpui::point(gpui::px(sx * point), gpui::px(sy * point));
            shell.update(cx, |shell, cx| {
                let geo = Geo::new(&shell.session);
                let scene = paint::Scene {
                    session: &shell.session,
                    theme,
                    geo: &geo,
                    overlay: &shell.tracks.overlay,
                };
                paint::lanes(&mut Canvas::new(window, cx, origin), &scene);
                let cursor = shell.lanes_cursor(&geo, origin, point);
                window.set_cursor_style(cursor, &hitbox);
            });
            listen(&shell, hitbox, origin, window);
        },
    )
    .absolute()
    .size_full();
    div()
        .id("lanes-view")
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .on_drag_move(move |event: &DragMoveEvent<ExternalPaths>, window, cx| {
            let at = event.event.position;
            let inside = event.bounds.contains(&at);
            moved.update(cx, |shell, cx| {
                shell.file_over(inside.then_some(at), window, cx);
            });
        })
        .on_drop(move |paths: &ExternalPaths, window, cx| {
            let at = window.mouse_position();
            cx.stop_propagation();
            dropped.update(cx, |shell, cx| shell.file_dropped_at(paths, at, window, cx));
        })
        .on_drag_move(move |event: &DragMoveEvent<BrowserDrag>, window, cx| {
            let at = event.event.position;
            let inside = event.bounds.contains(&at);
            let instrument = event.drag(cx).instrument;
            browsed.update(cx, |shell, cx| {
                shell.drag_over(inside.then_some(at), instrument, window, cx);
            });
        })
        .on_drop(move |dragged: &BrowserDrag, window, cx| {
            let at = window.mouse_position();
            cx.stop_propagation();
            taken.update(cx, |shell, cx| {
                shell.browsed_dropped_at(dragged, at, window, cx)
            });
        })
        .child(extent)
        .child(picture)
        .children(alternative_tips(look, &geo))
        .children(super::automation::choosers(look))
        .children(super::field::region_field(look))
}

/// What a click on each inactive track alternative does, said while the pointer rests on its
/// lane: the lanes are one picture, so these lie over it and take nothing from it.
fn alternative_tips(look: &Look, geo: &Geo) -> Vec<Stateful<Div>> {
    let (p, v) = (look.project(), &look.view().tracks);
    let shown = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| track.extra.show_alternatives);
    shown
        .flat_map(|(t, track)| (0..track.extra.alternatives.len()).map(move |k| (t, k)))
        .map(|(t, k)| {
            // As wide as what shows of it.
            let lane = geo.alternative(p, t, k, v.scroll_x + v.lanes_w);
            div()
                .id(("alternative-lane", t * 1000 + k))
                .debug_selector(move || format!("alternative-lane-{t}-{k}"))
                .absolute()
                .left(dp(lane.x - v.scroll_x))
                .top(dp(lane.y - v.scroll_y))
                .w(dp(lane.w))
                .h(dp(lane.h))
                .tooltip(tooltip(tr("Click to play this alternative")))
        })
        .collect()
}

/// The points of the lanes under window position `at`, the song's origin being at `origin`.
fn local(at: Point<Pixels>, origin: Point<Pixels>, point: f32) -> (f32, f32) {
    (
        f32::from(at.x - origin.x) / point,
        f32::from(at.y - origin.y) / point,
    )
}

fn listen(shell: &Entity<Shell>, hitbox: Hitbox, origin: Point<Pixels>, window: &mut Window) {
    let entity = shell.clone();
    let pressed = hitbox.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !pressed.is_hovered(window) {
            return;
        }
        let point = f32::from(window.rem_size()) / 16.0;
        let at = local(event.position, origin, point);
        window.prevent_default();
        entity.update(cx, |shell, cx| shell.lanes_down(event, at, window, cx));
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let point = f32::from(window.rem_size()) / 16.0;
        let at = local(event.position, origin, point);
        let over = hitbox.is_hovered(window);
        entity.update(cx, |shell, cx| {
            if shell.tracks.gesture.is_none() {
                shell.pointer_at(over.then_some(event.position), cx);
            } else if event.pressed_button == Some(MouseButton::Left) {
                shell.lanes_moved(at, event.modifiers, window, cx);
            } else {
                // Let go outside the window.
                shell.lanes_up(at, event.modifiers, window, cx);
            }
        });
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
            return;
        }
        if entity.read(cx).tracks.gesture.is_some() {
            let point = f32::from(window.rem_size()) / 16.0;
            let at = local(event.position, origin, point);
            entity.update(cx, |shell, cx| {
                shell.lanes_up(at, event.modifiers, window, cx)
            });
        }
    });
}

impl Shell {
    /// The pointer's shape: what a press or the drag under way would do.
    fn lanes_cursor(&self, geo: &Geo, origin: Point<Pixels>, point: f32) -> CursorStyle {
        let v = &self.session.ui.tracks;
        if let Some(gesture) = &self.tracks.gesture {
            return match &gesture.kind {
                Kind::Region { drag, .. } => match drag {
                    Drag::Resize | Drag::Flex { .. } | Drag::Content => {
                        CursorStyle::ResizeLeftRight
                    }
                    Drag::Loop => CursorStyle::DragLink,
                    Drag::Gain => CursorStyle::ResizeUpDown,
                    Drag::Move => CursorStyle::ClosedHand,
                    Drag::Copy(_) => CursorStyle::DragCopy,
                    _ => CursorStyle::Arrow,
                },
                Kind::Height(_) => CursorStyle::ResizeUpDown,
                _ => CursorStyle::Arrow,
            };
        }
        let Some(at) = self.tracks.hover else {
            return CursorStyle::Arrow;
        };
        let (x, y) = local(at, origin, point);
        let p = &self.session.project;
        let tool = v.tool;
        match geo.hit(p, x, y) {
            Hit::Edge(_) => CursorStyle::ResizeUpDown,
            Hit::Region(_, _, Part::Loop) => CursorStyle::DragLink,
            Hit::Region(t, r, part) => match tool {
                TrackTool::Eraser | TrackTool::Scissors | TrackTool::Glue => CursorStyle::Crosshair,
                TrackTool::Text => CursorStyle::IBeam,
                TrackTool::Mute => CursorStyle::PointingHand,
                TrackTool::Gain => CursorStyle::ResizeUpDown,
                TrackTool::Slide | TrackTool::Rotate | TrackTool::Flex => {
                    CursorStyle::ResizeLeftRight
                }
                tool if points(tool) && matches!(part, Part::Left | Part::Right) => {
                    CursorStyle::ResizeLeftRight
                }
                TrackTool::Zoom => CursorStyle::Crosshair,
                tool => {
                    let full = super::pointer::span(p, geo, (t, r));
                    let marker = prowave_studio::tracks_area::flex_marker_under(p, (t, r), full, x);
                    if tool != TrackTool::Fade && marker.is_some() {
                        CursorStyle::ResizeLeftRight
                    } else {
                        CursorStyle::Arrow
                    }
                }
            },
            _ if tool == TrackTool::Zoom => CursorStyle::Crosshair,
            _ => CursorStyle::Arrow,
        }
    }

    pub(super) fn file_over(
        &mut self,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drag_over(at, false, window, cx);
    }

    /// Outlines where what is dragged over the lanes would land.
    pub(super) fn drag_over(
        &mut self,
        at: Option<Point<Pixels>>,
        instrument: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let landing = at.map(|at| self.landing(at, instrument, window));
        if self.tracks.overlay.drop != landing {
            self.tracks.overlay.drop = landing;
            cx.notify();
        }
    }

    /// Where a file at window position `at` would land: the beat and the track that takes it.
    /// A software-instrument loop (`instrument`) goes on instrument tracks too.
    pub(super) fn landing(
        &self,
        at: Point<Pixels>,
        instrument: bool,
        window: &Window,
    ) -> (f64, Option<usize>) {
        let point = f32::from(window.rem_size()) / 16.0;
        let view: Bounds<Pixels> = self.tracks.view.get();
        let v = &self.session.ui.tracks;
        let (x, y) = local(at, view.origin, point);
        let geo = Geo::new(&self.session);
        let beat = geo.beat_of(x + v.scroll_x);
        let row = geo.row_at(y + v.scroll_y);
        let track = prowave_studio::loops::place::takes(&self.session.project, row, instrument);
        (beat, track)
    }
}

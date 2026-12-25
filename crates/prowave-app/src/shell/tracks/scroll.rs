//! Moving about the Tracks area: the wheel and the pinch over its headers, lanes and ruler, its
//! two scrollbars, and keeping the view with the playhead.

use gpui::{
    div, px, App, Context, Div, ParentElement, PinchEvent, Pixels, ScrollEvent, Styled, Window,
};
use prowave_studio::tracks_area::{self as area};
use prowave_ui_kit::{dp, scrollbar_at, ScrollAxis};

use super::geometry::Geo;
use super::{song_beats, Look};
use crate::shell::Shell;

/// The points one notch of a wheel scrolls, as in the egui app.
const LINE: f32 = 40.0;

pub(super) fn wheel(look: &Look) -> impl Fn(&ScrollEvent, &mut Window, &mut App) + 'static {
    let shell = look.shell.clone();
    move |event, window, cx| {
        cx.stop_propagation();
        shell.update(cx, |shell, cx| shell.wheel_tracks(event, window, cx));
    }
}

pub(super) fn pinch(look: &Look) -> impl Fn(&PinchEvent, &mut Window, &mut App) + 'static {
    let shell = look.shell.clone();
    move |event, window, cx| {
        cx.stop_propagation();
        shell.update(cx, |shell, cx| shell.pinch_tracks(event, window, cx));
    }
}

impl Shell {
    /// The width and height of the part of the window the lanes show in, in points.
    pub(in crate::shell) fn lanes_size(&self, window: &Window) -> (f32, f32) {
        let point = f32::from(window.rem_size()) / 16.0;
        let size = self.tracks.view.get().size;
        (
            f32::from(size.width) / point,
            f32::from(size.height) / point,
        )
    }

    /// How far right of the lanes' left edge `x` is, in points.
    fn points_from_left(&self, x: Pixels, window: &Window) -> f32 {
        let point = f32::from(window.rem_size()) / 16.0;
        f32::from(x - self.tracks.view.get().origin.x) / point
    }

    fn wheel_tracks(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let point = f32::from(window.rem_size()) / 16.0;
        let delta = event.delta.pixel_delta(px(LINE * point));
        let (dx, dy) = (f32::from(delta.x) / point, f32::from(delta.y) / point);
        let from_left = self.points_from_left(event.position.x, window);
        let bpb = self.session.project.bar_len(0);
        let held = (event.modifiers.secondary(cx), event.modifiers.shift);
        area::wheel(&mut self.session.ui.tracks, bpb, from_left, (dx, dy), held);
        self.keep_scroll(window);
        cx.notify();
    }

    fn pinch_tracks(&mut self, event: &PinchEvent, window: &mut Window, cx: &mut Context<Self>) {
        let from_left = self.points_from_left(event.position.x, window);
        let bpb = self.session.project.bar_len(0);
        let factor = 1.0 + event.delta;
        area::zoom_around(&mut self.session.ui.tracks, bpb, from_left, factor);
        self.keep_scroll(window);
        cx.notify();
    }

    fn keep_scroll(&mut self, window: &Window) {
        let (_, height) = self.lanes_size(window);
        let geo = Geo::new(&self.session);
        area::clamp_scroll(&mut self.session.ui.tracks, &geo.rows, height);
    }

    /// Brings the view up to the session after a tick: a selection of what is gone is dropped,
    /// Auto Zoom fits the song and Catch Playhead pages along.
    pub(in crate::shell) fn follow_tracks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (width, height) = self.lanes_size(window);
        self.follow_lane_tools(window, cx);
        let (p, v) = (&mut self.session.project, &mut self.session.ui.tracks);
        v.prune(p);
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        if v.tools.auto_zoom {
            area::zoom_to_fit(p, v, width);
        }
        let ppb = v.bar_w / p.bar_len(0).max(1e-3) as f32;
        area::catch_playhead(v, p, ppb, width);
        self.keep_scroll(window);
    }
}

/// The scrollbars over the lanes' right and bottom edges.
pub(super) fn bars(look: &Look, header_w: f32) -> [Div; 2] {
    let v = &look.view().tracks;
    let point = look.point;
    let size = look.tracks.view.get().size;
    let (width, height) = (
        f32::from(size.width) / point,
        f32::from(size.height) / point,
    );
    let geo = Geo::new(look.session);
    let down = area::scroll_limit(&geo.rows, height);
    let along = (geo.x_of(song_beats(look.session)) - width).max(v.scroll_x);
    let across = look.m.scrollbar_w;
    let shell = look.shell.clone();
    let vertical = scrollbar_at(
        "tracks-v",
        ScrollAxis::Vertical,
        (height, down, v.scroll_y),
        move |to, _, cx| {
            shell.update(cx, |shell, cx| {
                shell.session.ui.tracks.scroll_y = to;
                cx.notify();
            });
        },
    )
    .short_by(across);
    let shell = look.shell.clone();
    let horizontal = scrollbar_at(
        "timeline-h",
        ScrollAxis::Horizontal,
        (width, along, v.scroll_x),
        move |to, _, cx| {
            shell.update(cx, |shell, cx| {
                shell.session.ui.tracks.scroll_x = to;
                cx.notify();
            });
        },
    )
    .short_by(across);
    [
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(dp(across))
            .child(vertical),
        // Under the lanes only: the headers do not move along the song.
        div()
            .absolute()
            .left(dp(header_w))
            .right_0()
            .bottom_0()
            .h(dp(across))
            .child(horizontal),
    ]
}

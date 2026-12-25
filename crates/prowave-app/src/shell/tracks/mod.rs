//! The Tracks area: menu bar, ruler, the track headers and the lanes, which scroll together
//! down and, the lanes with the ruler, along the song. The view state's scroll position is what
//! places them.

mod automation;
mod bar;
mod drop;
mod field;
mod geometry;
mod gesture;
pub(in crate::shell) mod global;
mod headers;
pub(in crate::shell) mod icons;
mod lanes;
mod paint;
mod pointer;
mod region;
mod ruler;
mod scroll;
mod take;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{div, Bounds, Div, InteractiveElement, ParentElement, Pixels, Point, Styled};
use prowave_studio::session::Session;
use prowave_studio::{global_tracks, track_dialogs};
use prowave_ui_kit::{dp, DpStyled, Icon, Slider, Splitter, Taper};

use super::controls::Param;
use super::parts::{spacer, tool};
use super::{choices, texts, Look};
use crate::shell::canvas::Area;

/// The narrowest, usual and widest header column.
const HEADER_W: (f32, f32, f32) = (172.0, 240.0, 420.0);

/// What is over the lanes while a pointer gesture runs.
#[derive(Default)]
pub(in crate::shell) struct Overlay {
    /// The Pointer's and the Zoom tool's box.
    pub(in crate::shell) band: Option<Area>,
    /// Where a file dragged from outside would land: its beat and the track that takes it.
    pub(in crate::shell) drop: Option<(f64, Option<usize>)>,
    /// The value of a drag, at a point of the lanes.
    pub(in crate::shell) readout: Option<(f32, f32, String)>,
}

/// What the Tracks area keeps between frames, besides the session's view state.
#[derive(Default)]
pub(super) struct State {
    pub(in crate::shell) gesture: Option<pointer::Gesture>,
    pub(in crate::shell) ruler: Option<ruler::RulerDrag>,
    pub(in crate::shell) header: Option<headers::HeaderDrag>,
    pub(in crate::shell) overlay: Overlay,
    /// Where the pointer is over the lanes, for its shape.
    pub(in crate::shell) hover: Option<Point<Pixels>>,
    /// The part of the window the lanes show in, at the last frame.
    pub(in crate::shell) view: Rc<Cell<Bounds<Pixels>>>,
    /// The headers' column.
    pub(in crate::shell) headers: Rc<Cell<Bounds<Pixels>>>,
    /// Pixels in a point, at the last frame.
    pub(in crate::shell) point: f32,
    /// The width the header column was dragged to.
    pub(in crate::shell) header_w: Option<f32>,
    /// The field renaming a region.
    pub(in crate::shell) field: Option<field::RegionField>,
    pub(in crate::shell) global: global::State,
    /// The Live Loops grid beside it.
    pub(in crate::shell) live: super::live::State,
}

impl State {
    fn header_width(&self) -> f32 {
        self.header_w.unwrap_or(HEADER_W.1)
    }
}

/// Points per beat at the horizontal zoom: the first bar is as wide as the zoom says.
pub(super) fn beat_width(session: &Session) -> f32 {
    session.ui.tracks.bar_w / session.project.bar_len(0).max(1e-3) as f32
}

/// The length of the lanes in beats: 96 bars, and always some way past what is in the song and
/// past what is scrolled into view.
pub(super) fn song_beats(session: &Session) -> f64 {
    let p = &session.project;
    let v = &session.ui.tracks;
    let end = p
        .tracks
        .iter()
        .flat_map(|t| &t.regions)
        .map(|r| p.region_loop_end_beats(r))
        .chain(p.markers.iter().map(|m| m.beat))
        .chain(p.tempo_changes.iter().map(|t| t.beat))
        .chain(p.chords.iter().map(|c| c.end()))
        .chain(
            p.arrangement
                .iter()
                .map(|s| p.bar_to_beats(f64::from(s.end_bar()))),
        )
        .chain(
            p.sig_changes
                .iter()
                .map(|c| p.bar_to_beats(f64::from(c.bar))),
        )
        .fold(p.position_beats.max(p.cycle_end), f64::max);
    let seen = f64::from((v.scroll_x + v.lanes_w) / beat_width(session));
    p.bar_to_beats((p.beats_to_bar(end.max(seen)).ceil() + 8.0).max(96.0))
}

pub(super) fn tracks(look: &Look) -> Div {
    let t = look.theme;
    let shell = look.shell.clone();
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .bg(t.grid)
        // A press here takes the keys back from the Piano Roll.
        .capture_any_mouse_down(move |_, _, cx| {
            shell.update(cx, |shell, _| shell.leave_piano());
        })
        .child(bar::bar(look))
        .children(look.view().view.ruler.then(|| top(look)))
        .children(global::global_row(look))
        .child(body(look))
        .children(look.project().show_master_track.then(|| master_track(look)))
}

fn header_width(look: &Look) -> f32 {
    if look.view().view.track_header {
        look.tracks.header_width()
    } else {
        0.0
    }
}

/// The corner above the headers and the ruler over the lanes.
fn top(look: &Look) -> Div {
    let m = look.m;
    div()
        .flex()
        .flex_shrink_0()
        .h(dp(m.ruler_h + m.marker_h))
        .children(look.view().view.track_header.then(|| corner(look)))
        // As wide as the splitter under it, so that a beat lies under its number.
        .children(
            look.view()
                .view
                .track_header
                .then(|| div().flex_shrink_0().w(dp(1.0)).bg(look.theme.header_line)),
        )
        .child(
            div()
                .id("ruler")
                .debug_selector(|| "ruler".to_string())
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .on_scroll(scroll::wheel(look))
                .on_pinch(scroll::pinch(look))
                .child(ruler::ruler(
                    look.shell.clone(),
                    look.view().tracks.scroll_x,
                    (m.ruler_h, m.marker_h),
                )),
        )
}

/// The headers and the lanes, which the wheel moves together, with their scrollbars.
fn body(look: &Look) -> gpui::Stateful<Div> {
    let v = &look.view().tracks;
    let width = header_width(look);
    let divider = look.view().view.track_header.then(|| {
        let shell = look.shell.clone();
        Splitter::new(
            "header-divider",
            width,
            HEADER_W.0,
            HEADER_W.2,
            prowave_ui_kit::Grow::Right,
        )
        .default_value(HEADER_W.1)
        .label(choices::say("Track header width"))
        .on_edit(move |edit, _, cx| {
            if let &prowave_ui_kit::Edit::Change(width) = edit {
                shell.update(cx, |shell, cx| {
                    shell.tracks.header_w = Some(width);
                    cx.notify();
                });
            }
        })
    });
    div()
        .id("tracks-scroll")
        .debug_selector(|| "tracks-scroll".to_string())
        .relative()
        .flex()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .on_scroll(scroll::wheel(look))
        .on_pinch(scroll::pinch(look))
        .children(
            look.view()
                .view
                .track_header
                .then(|| headers::headers(look, width, v.scroll_y)),
        )
        .children(divider)
        .child(lanes::lanes(look))
        .children(scroll::bars(look, width))
}

/// The buttons above the headers.
fn corner(look: &Look) -> Div {
    let t = look.theme;
    let add =
        tool("add-track", Icon::Plus, "Add Track").on_click(look.act(|s| s.ui.new_track.open()));
    let duplicate = tool("duplicate-track", Icon::DuplicateTrack, "Duplicate Track")
        .on_click(look.act(|s| track_dialogs::duplicate_selected_track(&mut s.project)));
    let global = tool("global-tracks", Icon::HideTracks, "Show Global Tracks")
        .tooltip(choices::say("Show Global Tracks"))
        .on_click(look.act(|s| global_tracks::toggle(&mut s.ui)));
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(6.0))
        .px(dp(8.0))
        .w(dp(header_width(look)))
        .h_full()
        .bg(t.header)
        .border_b_dp(1.0)
        .border_color(t.header_line)
        .child(add)
        .child(duplicate)
        .child(spacer())
        .child(global)
}

/// Track > Show Master Track: a row along the bottom with the master fader.
fn master_track(look: &Look) -> Div {
    let t = look.theme;
    let level = Slider::new(
        "master-track-volume",
        look.project().master_vol,
        Taper::linear(0.0, 1.0),
    )
    .width(160.0)
    .label(choices::say("Master volume"))
    .format(texts::master_volume)
    .on_edit(look.edit(Param::MasterVolume));
    div()
        .debug_selector(|| "master-track".to_string())
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(16.0))
        .px(dp(12.0))
        .h(dp(36.0))
        .bg(t.header)
        .border_t_dp(1.0)
        .border_color(t.header_line)
        .child(choices::say("Master"))
        .child(level)
}

//! The Tracks area: menu bar, ruler, the track headers and their empty lanes, which scroll
//! together down and, the lanes with the ruler, along the song.

use gpui::{
    div, App, Div, InteractiveElement, MouseButton, ParentElement, Pixels, Point,
    StatefulInteractiveElement, Styled, Window,
};
use prowave_document::model::TrackKind;
use prowave_studio::session::Session;
use prowave_studio::{global_tracks, track_dialogs};
use prowave_ui_kit::{
    dp, icon, scrollbar, Button, DpStyled, Icon, MenuButton, ScrollAxis, Slider, Taper,
};

use super::choices::{self, Choice};
use super::controls::{self, Param};
use super::parts::{caption, spacer, tool, toolbar};
use super::toolbars::Toolbar;
use super::{lanes, texts, track_header, Look};

/// Points per beat at the horizontal zoom: the first bar is as wide as the zoom says.
pub(super) fn beat_width(session: &Session) -> f32 {
    session.ui.tracks.bar_w / session.project.bar_len(0).max(1e-3) as f32
}

/// The rows of the tracks that show: the track, where its row starts and how high it is.
pub(super) fn rows(session: &Session) -> Vec<(usize, f32, f32)> {
    let p = &session.project;
    let row_h = session.ui.tracks.row_h;
    let mut top = 0.0;
    (0..p.tracks.len())
        .filter(|&i| !p.row_hidden(i))
        .map(|i| {
            let height = (row_h * p.tracks[i].height).round().max(1.0);
            let row = (i, top, height);
            top += height;
            row
        })
        .collect()
}

/// The length of the lanes in beats: 96 bars, and always some way past what is in the song.
pub(super) fn song_beats(session: &Session) -> f64 {
    let p = &session.project;
    let end = p
        .tracks
        .iter()
        .flat_map(|t| &t.regions)
        .map(|r| p.region_end_beats(r))
        .chain(p.markers.iter().map(|m| m.beat))
        .fold(p.position_beats.max(p.cycle_end), f64::max);
    p.bar_to_beats((p.beats_to_bar(end).ceil() + 8.0).max(96.0))
}

pub(super) fn tracks(look: &Look) -> Div {
    let t = look.theme;
    let shows_hint = look.project().tracks.iter().any(|t| !t.regions.is_empty());
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .bg(t.grid)
        .child(bar(look))
        .children(look.view().view.ruler.then(|| ruler(look)))
        .child(body(look))
        .children(shows_hint.then(|| {
            div()
                .debug_selector(|| "regions-hint".to_string())
                .absolute()
                .left(dp(header_width(look) + 8.0))
                .bottom(dp(look.m.scrollbar_w + 6.0))
                .text_color(t.text_dim)
                .child(choices::say("Regions are not shown in this version yet"))
        }))
        .children(look.project().show_master_track.then(|| master_track(look)))
}

fn header_width(look: &Look) -> f32 {
    if look.view().view.track_header {
        look.m.header_w
    } else {
        0.0
    }
}

/// The headers and lanes, scrolled together down, with the lanes' own scroll along the song.
fn body(look: &Look) -> Div {
    let m = look.m;
    let along = div()
        .id("timeline")
        .flex_1()
        .min_w_0()
        .overflow_x_scroll()
        .overflow_y_hidden()
        .restrict_scroll_to_axis()
        .track_scroll(&look.scrolls.time)
        .child(lanes::lanes(look));
    let both = div()
        .flex()
        .children(
            look.view()
                .view
                .track_header
                .then(|| track_header::headers(look)),
        )
        .child(along);
    let down = div()
        .id("tracks-scroll")
        .debug_selector(|| "tracks-scroll".to_string())
        .flex()
        .flex_col()
        .size_full()
        .overflow_y_scroll()
        .restrict_scroll_to_axis()
        .track_scroll(&look.scrolls.tracks)
        .child(both.flex_shrink_0().min_h(gpui::relative(1.0)));
    let bar =
        scrollbar("tracks-v", &look.scrolls.tracks, ScrollAxis::Vertical).short_by(m.scrollbar_w);
    let song =
        scrollbar("timeline-h", &look.scrolls.time, ScrollAxis::Horizontal).short_by(m.scrollbar_w);
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .child(down)
        .child(bar)
        // Under the lanes only: the headers do not move along the song.
        .child(
            div()
                .absolute()
                .left(dp(header_width(look)))
                .right_0()
                .bottom_0()
                .h(dp(m.scrollbar_w))
                .child(song),
        )
}

/// How far the lanes are scrolled along the song, in points.
pub(super) fn scrolled_along(look: &Look) -> f32 {
    let handle = &look.scrolls.time;
    let x: Pixels = (-handle.offset().x).min(handle.max_offset().x);
    f32::from(x).max(0.0) / look.point
}

/// A zoom slider of the toolbar.
fn zoom(look: &Look, id: &'static str, param: Param, label: &'static str) -> Slider {
    let at = controls::zoom_fraction(look.session, param);
    Slider::new(id, at, Taper::linear(0.0, 1.0))
        .width(50.0)
        .label(label)
        .format(texts::percent)
        .on_edit(look.edit(param))
}

/// A button for a view the shell cannot show: it says so.
fn missing(look: &Look, button: Button, name: &'static str) -> Button {
    button.on_click(look.on_shell(move |shell, window, cx| shell.unavailable(name, window, cx)))
}

fn bar(look: &Look) -> Div {
    let w = look.layout.main_w;
    let advanced = look.view().view.advanced_tools;
    let pair = |a: Button, b: Button| div().flex().gap(dp(1.0)).child(a).child(b);
    let live = tool("live-loops", Icon::LiveLoops, "Live Loops");
    let tracks = tool("tracks-view", Icon::TracksView, "Tracks").on(true);
    let automation = tool("automation", Icon::Automation, "Automation");
    let flex = tool("flex", Icon::Flex, "Flex");
    let catch = tool("catch", Icon::Catch, "Catch Playhead");
    let catch = look.toggle(catch, look.view().tracks.catch, |s, on| {
        s.ui.tracks.catch = on
    });
    let waveform = tool("waveform", Icon::Waveform, "Waveform Zoom");
    let waveform = waveform.tooltip(choices::say("Waveform Zoom"));
    let waveform = look.toggle(waveform, look.view().tracks.tools.wave_zoom, |s, on| {
        s.ui.tracks.tools.wave_zoom = on;
    });
    toolbar(look)
        .child(tool("tracks-up", Icon::BackUp, "Back").disabled(true))
        .child(look.pull_down("tracks-edit", "Edit", Toolbar::TracksEdit))
        .child(look.pull_down("tracks-functions", "Functions", Toolbar::TracksFunctions))
        .child(look.pull_down("tracks-view-menu", "View", Toolbar::TracksView))
        .child(pair(look.entry(live, "Show Live Loops").on(false), tracks))
        .children(advanced.then(|| {
            pair(
                missing(look, automation, "Automation"),
                missing(look, flex, "Flex"),
            )
        }))
        .child(catch)
        .child(spacer())
        .children((w >= 900.0).then(|| {
            div()
                .flex()
                .gap(dp(1.0))
                .child(tool_menu(look, "tool", Choice::Tool, Icon::Pointer))
                .children(
                    advanced.then(|| {
                        tool_menu(look, "command-tool", Choice::CommandTool, Icon::Crosshair)
                    }),
                )
        }))
        .child(spacer())
        .child(caption(look, "Snap:"))
        .child(
            look.pop_up("snap", Choice::Snap)
                .width(if w >= 1100.0 { 120.0 } else { 80.0 })
                .label("Snap"),
        )
        .children((advanced && w >= 1300.0).then(|| caption(look, "Drag:")))
        .children(
            (advanced && w >= 1300.0)
                .then(|| look.pop_up("drag", Choice::Drag).width(108.0).label("Drag")),
        )
        .children(advanced.then_some(waveform))
        .children((w >= 1100.0).then(|| {
            div()
                .flex()
                .items_center()
                .gap(dp(4.0))
                .child(icon(Icon::ZoomVertical, 12.0, look.theme.label))
                .child(zoom(look, "zoom-v", Param::RowHeight, "Vertical Zoom"))
                .child(icon(Icon::ZoomHorizontal, 12.0, look.theme.label))
                .child(zoom(look, "zoom-h", Param::BarWidth, "Horizontal Zoom"))
        }))
}

/// A tool pop-up, showing the icon of the tool chosen.
fn tool_menu(look: &Look, id: &'static str, choice: Choice, fallback: Icon) -> MenuButton {
    look.pop_up(id, choice)
        .icon(choices::tool_icon(choice, look.session, fallback))
        .width(34.0)
}

/// Moves the playhead to where the pointer is on the ruler.
fn locate(look: &Look) -> impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static {
    let shell = look.shell.clone();
    let handle = look.scrolls.time.clone();
    let point = look.point;
    move |at, window, cx| {
        let left = handle.bounds().origin.x;
        let along = f32::from(-handle.offset().x).max(0.0);
        shell.update(cx, |shell, cx| {
            let x = (f32::from(at.x - left) + along) / point;
            let beat = f64::from(x / beat_width(&shell.session));
            shell.session.project.position_beats = beat.max(0.0);
            shell.acted(window, cx);
        });
    }
}

fn ruler(look: &Look) -> Div {
    let m = look.m;
    let height = m.ruler_h + m.marker_h;
    let go = locate(look);
    let drag = locate(look);
    div()
        .flex()
        .flex_shrink_0()
        .h(dp(height))
        .children(look.view().view.track_header.then(|| corner(look)))
        .child(
            div()
                .debug_selector(|| "ruler".to_string())
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    go(event.position, window, cx);
                })
                .on_mouse_move(move |event, window, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        drag(event.position, window, cx);
                    }
                })
                .children(lanes::ruler_marks(look)),
        )
}

/// The buttons above the headers.
fn corner(look: &Look) -> Div {
    let t = look.theme;
    let add = tool("add-track", Icon::Plus, "Add Track")
        .on_click(look.on_shell(|shell, window, cx| shell.open_new_track(window, cx)));
    let duplicate = tool("duplicate-track", Icon::DuplicateTrack, "Duplicate Track")
        .on_click(look.act(|s| track_dialogs::duplicate_selected_track(&mut s.project)));
    let global = tool("global-tracks", Icon::HideTracks, "Show Global Tracks")
        .on_click(look.act(|s| global_tracks::toggle(&mut s.ui)));
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(6.0))
        .px(dp(8.0))
        .w(dp(look.m.header_w))
        .h_full()
        .bg(t.header)
        .border_r_dp(1.0)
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
    .label("Master volume")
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

/// The icon of a track's kind.
pub(super) fn kind_icon(kind: TrackKind) -> Icon {
    match kind {
        TrackKind::Instrument | TrackKind::Drummer | TrackKind::ExternalMidi => Icon::Keyboard,
        TrackKind::Aux => Icon::Output,
        _ => Icon::AudioTrack,
    }
}

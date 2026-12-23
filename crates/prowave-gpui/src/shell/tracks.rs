//! The Tracks area: menu bar, ruler, the track headers and their empty lanes, which scroll
//! together down and, the lanes with the ruler, along the song.

use gpui::{
    canvas, div, relative, Div, InteractiveElement, ParentElement, Pixels, SharedString,
    StatefulInteractiveElement, Styled, Window,
};
use prowave_ui_kit::{
    dp, icon, scrollbar, Button, ButtonLook, DpStyled, Icon, MenuButton, Painter, ScrollAxis,
    Slider, Taper,
};

use super::choices::{self, Choice, Toolbar};
use super::demo::{Demo, Param, AUDIO};
use super::parts::{caption, spacer, tool, toolbar};
use super::{rename, Look};

/// Points per bar at this zoom (measured: bar numbers every other bar, 112 points apart).
const BAR_W: f32 = 56.0;
/// The length of the song in bars.
const SONG_BARS: usize = 96;

pub(super) fn tracks(look: &Look) -> Div {
    let t = look.theme;
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .bg(t.grid)
        .child(bar(look))
        .child(ruler(look))
        .child(body(look))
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
        .child(lanes(look));
    let both = div().flex().child(headers(look)).child(along);
    let down = div()
        .id("tracks-scroll")
        .debug_selector(|| "tracks-scroll".to_string())
        .flex()
        .flex_col()
        .size_full()
        .overflow_y_scroll()
        .restrict_scroll_to_axis()
        .track_scroll(&look.scrolls.tracks)
        .child(both.flex_shrink_0().min_h(relative(1.0)));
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
                .left(dp(m.header_w))
                .right_0()
                .bottom_0()
                .h(dp(m.scrollbar_w))
                .child(song),
        )
}

/// How far the lanes are scrolled along the song, in points.
fn scrolled_along(look: &Look, window_point: f32) -> f32 {
    let handle = &look.scrolls.time;
    let x: Pixels = (-handle.offset().x).min(handle.max_offset().x);
    f32::from(x).max(0.0) / window_point
}

/// A zoom slider of the toolbar.
fn zoom(look: &Look, id: &'static str, param: Param, label: &'static str) -> Slider {
    Slider::new(id, look.demo.value(param), Taper::linear(0.0, 1.0))
        .width(50.0)
        .label(label)
        .on_edit(look.edit(param))
}

fn bar(look: &Look) -> Div {
    let w = look.layout.main_w;
    let pair = |a: Button, b: Button| div().flex().gap(dp(1.0)).child(a).child(b);
    let view = |button: Button, name| look.choice(button, &["live loops", "tracks view"], name);
    let live = tool("live-loops", Icon::LiveLoops, "Live Loops");
    let tracks = tool("tracks-view", Icon::TracksView, "Tracks");
    let automation = tool("automation", Icon::Automation, "Automation");
    let flex = tool("flex", Icon::Flex, "Flex");
    let catch = tool("catch", Icon::Catch, "Catch Playhead");
    let waveform = tool("waveform", Icon::Waveform, "Waveform Zoom");
    toolbar(look)
        .child(tool("tracks-up", Icon::BackUp, "Back"))
        .child(look.pull_down("tracks-edit", "Edit", Toolbar::TracksEdit))
        .child(look.pull_down("tracks-functions", "Functions", Toolbar::TracksFunctions))
        .child(look.pull_down("tracks-view-menu", "View", Toolbar::TracksView))
        .child(pair(view(live, "live loops"), view(tracks, "tracks view")))
        .child(pair(
            look.switch(automation, "automation"),
            look.switch(flex, "flex"),
        ))
        .child(look.switch(catch, "catch"))
        .child(spacer())
        .children((w >= 900.0).then(|| {
            div()
                .flex()
                .gap(dp(1.0))
                .child(tool_menu(look, "tool", Choice::Tool, Icon::Pointer))
                .child(tool_menu(
                    look,
                    "command-tool",
                    Choice::CommandTool,
                    Icon::Crosshair,
                ))
        }))
        .child(spacer())
        .child(caption(look, "Snap:"))
        .child(
            look.pop_up("snap", Choice::Snap)
                .width(if w >= 1100.0 { 120.0 } else { 80.0 })
                .label("Snap"),
        )
        .children((w >= 1300.0).then(|| caption(look, "Drag:")))
        .children(
            (w >= 1300.0).then(|| look.pop_up("drag", Choice::Drag).width(108.0).label("Drag")),
        )
        .child(look.switch(waveform.tooltip(choices::say("Waveform Zoom")), "waveform"))
        .children((w >= 1100.0).then(|| {
            div()
                .flex()
                .items_center()
                .gap(dp(4.0))
                .child(icon(Icon::ZoomVertical, 12.0, look.theme.label))
                .child(zoom(look, "zoom-v", Param::ZoomVertical, "Vertical Zoom"))
                .child(icon(Icon::ZoomHorizontal, 12.0, look.theme.label))
                .child(zoom(
                    look,
                    "zoom-h",
                    Param::ZoomHorizontal,
                    "Horizontal Zoom",
                ))
        }))
}

/// A tool pop-up, showing the icon of the tool chosen.
fn tool_menu(look: &Look, id: &'static str, choice: Choice, fallback: Icon) -> MenuButton {
    look.pop_up(id, choice)
        .icon(choices::tool_icon(look.demo.chosen(choice), fallback))
        .width(34.0)
}

fn ruler(look: &Look) -> Div {
    let (t, m) = (look.theme, look.m);
    let along = scrolled_along(look, look.point);
    let height = m.ruler_h + m.marker_h;
    let corner = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(6.0))
        .px(dp(8.0))
        .w(dp(m.header_w))
        .h(dp(height))
        .bg(t.header)
        .border_r_dp(1.0)
        .border_b_dp(1.0)
        .border_color(t.header_line)
        .child(tool("add-track", Icon::Plus, "Add Track"))
        .child(tool(
            "duplicate-track",
            Icon::DuplicateTrack,
            "Duplicate Track",
        ))
        .child(spacer())
        .child(tool("hide-tracks", Icon::HideTracks, "Hide Tracks"));
    let ticks = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let mut p = Painter::new(window, bounds);
            let (w, _) = p.size();
            p.rect(0.0, 0.0, w, m.ruler_h, t.ruler);
            p.rect(0.0, m.ruler_h, w, m.marker_h, t.marker_lane);
            let first = (along / (BAR_W / 4.0)) as usize;
            for i in first..first + (w / (BAR_W / 4.0)) as usize + 2 {
                let x = i as f32 * BAR_W / 4.0 - along;
                let (top, h) = match i % 8 {
                    0 => (0.0, m.ruler_h),
                    4 => (m.ruler_h - 8.0, 8.0),
                    _ => (m.ruler_h - 4.0, 4.0),
                };
                p.rect(x, top, 1.0, h, t.ruler_tick);
            }
            // The playhead at the start of the song.
            p.round(-along, m.ruler_h, 9.0, 8.0, 2.0, t.playhead);
        },
    )
    .absolute()
    .size_full();
    let numbers = (0..SONG_BARS / 2).fold(
        div()
            .relative()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .child(ticks),
        |row, i| {
            row.child(
                div()
                    .absolute()
                    .top(dp(2.0))
                    .left(dp(i as f32 * 2.0 * BAR_W + 4.0 - along))
                    .text_size(dp(10.0))
                    .text_color(t.ruler_text)
                    .child(format!("{}", i * 2 + 1)),
            )
        },
    );
    div()
        .flex()
        .flex_shrink_0()
        .h(dp(height))
        .child(corner)
        .child(numbers.min_w_0())
}

/// M, S, R or I in a track header: the same state as the strips'.
fn letter(
    look: &Look,
    channel: usize,
    text: &'static str,
    on: bool,
    set: fn(&mut Demo, usize, bool),
) -> Button {
    let t = look.theme;
    // The first track's buttons keep the names they had when it was the only one.
    let id = match channel {
        AUDIO => format!("track-{text}"),
        track => format!("track{track}-{text}"),
    };
    let button = Button::new(SharedString::from(id))
        .look(ButtonLook::Letter)
        .text(text)
        .width(18.0);
    let mut button = match text {
        "M" => button.lit(t.mute_on).label("Mute"),
        "S" => button.lit(t.solo_on).lit_ink(t.solo_ink).label("Solo"),
        "R" => button.lit(t.arm_on).label("Record Enable"),
        _ => button.lit(t.monitor_on).label("Input Monitoring"),
    };
    if let Some(tip) = choices::button_tip(text) {
        button = button.tooltip(tip);
    }
    look.toggle(button, on, move |demo, on| set(demo, channel, on))
}

fn headers(look: &Look) -> Div {
    let (t, m) = (look.theme, look.m);
    let tracks = look.demo.tracks().enumerate().map(|(index, channel)| {
        let strip = &look.demo.channels[channel];
        let controls = div()
            .flex()
            .items_center()
            .gap(dp(1.0))
            .child(letter(look, channel, "M", strip.mute, |demo, c, on| {
                demo.channels[c].mute = on;
            }))
            .child(letter(look, channel, "S", strip.solo, |demo, c, on| {
                demo.channels[c].solo = on;
            }))
            .child(letter(look, channel, "R", strip.arm, |demo, c, on| {
                demo.channels[c].arm = on;
            }))
            .child(letter(look, channel, "I", strip.monitor, |demo, c, on| {
                demo.channels[c].monitor = on;
            }));
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(dp(8.0))
            .px(dp(8.0))
            .h(dp(m.track_h))
            .border_b_dp(1.0)
            .border_color(t.header_line)
            .child(
                div()
                    .flex_shrink_0()
                    .w(dp(16.0))
                    .text_color(t.label)
                    .child(format!("{}", index + 1)),
            )
            .child(icon(Icon::AudioTrack, 24.0, t.strip_audio))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(dp(3.0))
                    .child(rename::name(look, "header", channel))
                    .child(controls),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .size(dp(7.0))
                    .rounded(dp(3.5))
                    .bg(t.armed_green),
            )
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(m.header_w))
        .bg(t.header)
        .border_r_dp(1.0)
        .border_color(t.header_line)
        .children(tracks)
}

fn lanes(look: &Look) -> Div {
    let (t, m) = (look.theme, look.m);
    let count = look.demo.tracks().count();
    let paint = canvas(
        |_, _, _| (),
        move |bounds, (), window: &mut Window, _| {
            // Only what shows: the song is far wider than the area.
            let seen = window.content_mask().bounds;
            let point = f32::from(window.rem_size()) / 16.0;
            let from = f32::from(seen.origin.x - bounds.origin.x).max(0.0) / point;
            let to = from + f32::from(seen.size.width) / point;
            let mut p = Painter::new(window, bounds);
            let (_, h) = p.size();
            let step = BAR_W / 4.0;
            for i in (from / step) as usize..(to / step) as usize + 1 {
                let color = if i % 4 == 0 { t.grid_line } else { t.grid_beat };
                p.rect(i as f32 * step, 0.0, 1.0, h, color);
            }
            for row in 1..=count {
                p.rect(from, row as f32 * m.track_h - 1.0, to - from, 1.0, t.split);
            }
            p.rect(0.0, 0.0, 1.0, h, t.playhead);
        },
    )
    .size_full();
    div()
        .debug_selector(|| "lanes".to_string())
        .h_full()
        .w(dp(SONG_BARS as f32 * BAR_W))
        .min_h(dp(count as f32 * m.track_h))
        .child(paint)
}

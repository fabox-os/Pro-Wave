//! The Tracks area: menu bar, ruler, one empty audio track and its lane.

use gpui::{canvas, div, Div, IntoElement, ParentElement, Styled};
use prowave_ui_kit::{
    dp, icon, Button, ButtonLook, DpStyled, Icon, MenuButton, Painter, Slider, Taper,
};

use super::choices::{self, Choice, Toolbar};
use super::demo::{Demo, Param, AUDIO};
use super::parts::{caption, spacer, tool, toolbar};
use super::Look;

/// Points per bar at this zoom (measured: bar numbers every other bar, 112 points apart).
const BAR_W: f32 = 56.0;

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
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(headers(look))
                .child(lanes(look)),
        )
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
            for i in 0..(w / (BAR_W / 4.0)) as usize + 1 {
                let x = i as f32 * BAR_W / 4.0;
                let (top, h) = match i % 8 {
                    0 => (0.0, m.ruler_h),
                    4 => (m.ruler_h - 8.0, 8.0),
                    _ => (m.ruler_h - 4.0, 4.0),
                };
                p.rect(x, top, 1.0, h, t.ruler_tick);
            }
            // The playhead at the start of the song.
            p.round(0.0, m.ruler_h, 9.0, 8.0, 2.0, t.playhead);
        },
    )
    .absolute()
    .size_full();
    let numbers = (0..24).fold(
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
                    .left(dp(i as f32 * 2.0 * BAR_W + 4.0))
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
        .child(numbers)
}

/// M, S, R or I in a track header: the same state as the strips'.
fn letter(
    look: &Look,
    id: &'static str,
    text: &'static str,
    on: bool,
    set: fn(&mut Demo, bool),
) -> Button {
    let t = look.theme;
    let button = Button::new(id)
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
    look.toggle(button, on, set)
}

fn headers(look: &Look) -> Div {
    let (t, m) = (look.theme, look.m);
    let strip = &look.demo.channels[AUDIO];
    let controls = div()
        .flex()
        .items_center()
        .gap(dp(1.0))
        .child(letter(look, "track-M", "M", strip.mute, |demo, on| {
            demo.channels[AUDIO].mute = on;
        }))
        .child(letter(look, "track-S", "S", strip.solo, |demo, on| {
            demo.channels[AUDIO].solo = on;
        }))
        .child(letter(look, "track-R", "R", strip.arm, |demo, on| {
            demo.channels[AUDIO].arm = on;
        }))
        .child(letter(look, "track-I", "I", strip.monitor, |demo, on| {
            demo.channels[AUDIO].monitor = on;
        }));
    let track = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .px(dp(8.0))
        .h(dp(m.track_h))
        .border_b_dp(1.0)
        .border_color(t.header_line)
        .child(div().w(dp(16.0)).text_color(t.label).child("1"))
        .child(icon(Icon::AudioTrack, 24.0, t.strip_audio))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(dp(3.0))
                .child("Audio 1")
                .child(controls),
        )
        .child(spacer())
        .child(div().size(dp(7.0)).rounded(dp(3.5)).bg(t.armed_green));
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .overflow_hidden()
        .w(dp(m.header_w))
        .bg(t.header)
        .border_r_dp(1.0)
        .border_color(t.header_line)
        .child(track)
}

fn lanes(look: &Look) -> impl IntoElement {
    let (t, m) = (look.theme, look.m);
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let mut p = Painter::new(window, bounds);
            let (w, h) = p.size();
            for i in 0..(w / (BAR_W / 4.0)) as usize + 1 {
                let color = if i % 4 == 0 { t.grid_line } else { t.grid_beat };
                p.rect(i as f32 * BAR_W / 4.0, 0.0, 1.0, h, color);
            }
            p.rect(0.0, m.track_h - 1.0, w, 1.0, t.split);
            p.rect(0.0, 0.0, 1.0, h, t.playhead);
        },
    )
    .flex_1()
    .h_full()
}

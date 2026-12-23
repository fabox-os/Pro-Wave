//! The Tracks area's menu bar: its pull-down menus, view buttons, tools, Snap, Drag and zoom.

use gpui::{div, Div, ParentElement, Styled};
use prowave_ui_kit::{dp, icon, Button, Icon, MenuButton, Slider, Taper};

use crate::shell::choices::{self, Choice};
use crate::shell::controls::{self, Param};
use crate::shell::parts::{caption, spacer, tool, toolbar};
use crate::shell::toolbars::Toolbar;
use crate::shell::{texts, Look};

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

pub(super) fn bar(look: &Look) -> Div {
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

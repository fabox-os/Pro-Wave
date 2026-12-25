//! The Tracks area's menu bar: its pull-down menus, view buttons, tools, Snap, Drag and zoom.

use gpui::{div, Div, ParentElement, Styled};
use prowave_studio::tracks_area::fit_toolbar;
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
        .label(choices::say(label))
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
    let auto_zoom = tool("auto-zoom", Icon::AutoZoom, "Horizontal Auto Zoom");
    let auto_zoom = auto_zoom.tooltip(choices::say("Horizontal Auto Zoom"));
    let auto_zoom = look.toggle(auto_zoom, look.view().tracks.tools.auto_zoom, |s, on| {
        s.ui.tracks.tools.auto_zoom = on;
    });
    // What the menus and view buttons on the left, the zoom sliders and the gaps leave free.
    let fit = fit_toolbar(
        w - 560.0,
        [
            if w >= 1100.0 { 166.0 } else { 126.0 },
            152.0,
            if advanced { 84.0 } else { 46.0 },
            66.0,
        ],
    );
    toolbar(look)
        .child(tool("tracks-up", Icon::BackUp, "Back").disabled(true))
        .child(look.pull_down("tracks-edit", "Edit", Toolbar::TracksEdit))
        .child(look.pull_down("tracks-functions", "Functions", Toolbar::TracksFunctions))
        .child(look.pull_down("tracks-view-menu", "View", Toolbar::TracksView))
        .child(pair(look.entry(live, "Show Live Loops"), tracks))
        .children(advanced.then(|| {
            pair(
                look.entry(automation, "Show Track Automation"),
                missing(look, flex, "Flex"),
            )
        }))
        .child(catch)
        .child(spacer())
        .children(fit.tools.then(|| {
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
        .children(fit.snap.then(|| caption(look, "Snap:")))
        .children(fit.snap.then(|| {
            look.pop_up("snap", Choice::Snap)
                .width(if w >= 1100.0 { 120.0 } else { 80.0 })
                .label(choices::say("Snap"))
        }))
        .children((advanced && fit.drag).then(|| caption(look, "Drag:")))
        .children((advanced && fit.drag).then(|| {
            look.pop_up("drag", Choice::Drag)
                .width(108.0)
                .label(choices::say("Drag"))
        }))
        .children((advanced && fit.wave).then_some(waveform))
        .children((advanced && fit.wave).then_some(auto_zoom))
        .child(
            div()
                .flex()
                .items_center()
                .gap(dp(4.0))
                .child(icon(Icon::ZoomVertical, 12.0, look.theme.label))
                .child(zoom(look, "zoom-v", Param::RowHeight, "Vertical Zoom"))
                .child(icon(Icon::ZoomHorizontal, 12.0, look.theme.label))
                .child(zoom(look, "zoom-h", Param::BarWidth, "Horizontal Zoom")),
        )
}

/// A tool pop-up, showing the icon of the tool chosen.
fn tool_menu(look: &Look, id: &'static str, choice: Choice, fallback: Icon) -> MenuButton {
    look.pop_up(id, choice)
        .icon(choices::tool_icon(choice, look.session, fallback))
        .width(34.0)
}

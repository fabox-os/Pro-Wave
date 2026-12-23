//! The Tracks area: menu bar, ruler, one empty audio track and its lane.

use gpui::{canvas, div, Div, IntoElement, ParentElement, Styled};
use prowave_ui_kit::{dp, icon, DpStyled, Icon, Painter};

use super::parts::{caption, letter, menu_button, popup, slider, spacer, tool, toolbar};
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

fn bar(look: &Look) -> Div {
    let w = look.layout.main_w;
    let pair = |a, b| div().flex().gap(dp(1.0)).child(a).child(b);
    toolbar(look)
        .child(tool(look, Icon::BackUp, false))
        .child(menu_button(look, "Edit"))
        .child(menu_button(look, "Functions"))
        .child(menu_button(look, "View"))
        .child(pair(
            tool(look, Icon::LiveLoops, false),
            tool(look, Icon::TracksView, true),
        ))
        .child(pair(
            tool(look, Icon::Automation, false),
            tool(look, Icon::Flex, false),
        ))
        .child(tool(look, Icon::Catch, false))
        .child(spacer())
        .children((w >= 900.0).then(|| {
            pair(
                popup_tool(look, Icon::Pointer),
                popup_tool(look, Icon::Crosshair),
            )
        }))
        .child(spacer())
        .child(caption(look, "Snap:"))
        .child(popup(look, "Smart", if w >= 1100.0 { 120.0 } else { 80.0 }))
        .children((w >= 1300.0).then(|| caption(look, "Drag:")))
        .children((w >= 1300.0).then(|| popup(look, "No Overlap", 108.0)))
        .child(tool(look, Icon::Waveform, true))
        .children((w >= 1100.0).then(|| {
            div()
                .flex()
                .items_center()
                .gap(dp(4.0))
                .child(icon(Icon::ZoomVertical, 12.0, look.theme.label))
                .child(slider(look, 50.0, 0.4))
                .child(icon(Icon::ZoomHorizontal, 12.0, look.theme.label))
                .child(slider(look, 50.0, 0.2))
        }))
}

fn popup_tool(look: &Look, name: Icon) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap(dp(3.0))
        .w(dp(34.0))
        .h(dp(look.m.popup_h))
        .rounded(dp(look.m.radius))
        .bg(look.theme.button)
        .child(icon(name, 13.0, look.theme.text))
        .child(icon(Icon::ChevronDown, 8.0, look.theme.text_dim))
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
        .child(tool(look, Icon::Plus, false))
        .child(tool(look, Icon::DuplicateTrack, false))
        .child(spacer())
        .child(tool(look, Icon::HideTracks, false));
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

fn headers(look: &Look) -> Div {
    let (t, m) = (look.theme, look.m);
    let controls = div()
        .flex()
        .items_center()
        .gap(dp(1.0))
        .child(letter(look, "M", 18.0))
        .child(letter(look, "S", 18.0))
        .child(letter(look, "R", 18.0));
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

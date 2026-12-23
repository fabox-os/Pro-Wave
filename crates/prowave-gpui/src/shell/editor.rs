//! The editor pane, shown as an empty Piano Roll: menus, the local inspector, keyboard and grid.

use gpui::{canvas, div, Div, InteractiveElement, IntoElement, ParentElement, Styled};
use prowave_ui_kit::{dp, Button, ButtonLook, DpStyled, Icon, Painter, Slider, Taper};

use super::choices::{say, Choice};
use super::controls::{self, Param};
use super::inspector::region_line;
use super::parts::{caption, spacer, tool, toolbar};
use super::toolbars::Toolbar;
use super::{texts, Look};

const KEYS_W: f32 = 44.0;
const ROW_H: f32 = 12.0;
const BEAT_W: f32 = 28.0;
const RULER_H: f32 = 18.0;
const SIDE_W: f32 = 170.0;
/// The black keys of an octave, counted down from B.
const BLACK: [bool; 12] = [
    false, true, false, true, false, true, false, false, true, false, true, false,
];

pub(super) fn editor(look: &Look) -> Div {
    let t = look.theme;
    let side = look.layout.main_w >= 900.0;
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        // The divider above it is the last point of its height.
        .h(dp(look.editor_h - 1.0))
        .bg(t.mixer_bg)
        .child(bar(look))
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .children(side.then(|| local_inspector(look)))
                .child(roll(look)),
        )
}

/// The editors of the pane. Only the Piano Roll is here yet.
fn bar(look: &Look) -> Div {
    let tab = |id, text: &'static str, entry| {
        let button = Button::new(id).look(ButtonLook::Plain).text(text);
        look.entry(button, entry)
    };
    let tabs = div()
        .flex()
        .child(tab("piano-roll-tab", "Piano Roll", "Show Piano Roll").on(true))
        .child(tab("score-tab", "Score", "Show Score Editor").on(false))
        .child(tab("steps-tab", "Step Sequencer", "Show Step Sequencer").on(false));
    let zoom = Slider::new(
        "editor-zoom",
        controls::zoom_fraction(look.session, Param::BarWidth),
        Taper::linear(0.0, 1.0),
    )
    .width(60.0)
    .label("Horizontal Zoom")
    .format(texts::percent)
    .on_edit(look.edit(Param::BarWidth));
    toolbar(look)
        .child(tool("editor-up", Icon::BackUp, "Back").disabled(true))
        .child(look.pull_down("editor-edit", "Edit", Toolbar::EditorEdit))
        .child(look.pull_down("editor-functions", "Functions", Toolbar::EditorFunctions))
        .child(look.pull_down("editor-view", "View", Toolbar::EditorView))
        .child(spacer())
        .child(tabs)
        .child(spacer())
        .child(caption(look, "Snap:"))
        .child(
            look.pop_up("editor-snap", Choice::EditorSnap)
                .width(80.0)
                .label("Snap"),
        )
        .children((look.layout.main_w >= 1100.0).then_some(zoom))
}

fn local_inspector(look: &Look) -> Div {
    let t = look.theme;
    let line = |label: &'static str, id: &'static str, choice: Choice| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(caption(look, label))
            .child(look.pop_up(id, choice).width(96.0).label(label))
    };
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(8.0))
        .p(dp(8.0))
        .w(dp(SIDE_W))
        .bg(t.inspector)
        .border_r_dp(1.0)
        .border_color(t.split)
        .child(region_line(look))
        .child(line("Quantize", "quantize", Choice::Quantize))
        .child(line("Scale", "scale", Choice::Scale))
        .child(line("Mode", "mode", Choice::Mode))
        .child(caption(look, "Velocity"))
        .child(
            Slider::new(
                "velocity",
                f32::from(look.view().piano.new_velocity.saturating_sub(1)) / 126.0,
                Taper::linear(0.0, 1.0),
            )
            .width(SIDE_W - 16.0)
            .label("Velocity")
            .format(texts::velocity)
            .on_edit(look.edit(Param::Velocity)),
        )
        .child(
            div()
                .debug_selector(|| "notes-hint".to_string())
                .text_color(t.text_dim)
                .child(say("Notes are not shown in this version yet")),
        )
}

/// Keyboard, ruler and grid, all painted.
fn roll(look: &Look) -> impl IntoElement {
    let t = look.theme;
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let mut p = Painter::new(window, bounds);
            let (w, h) = p.size();
            p.rect(0.0, 0.0, w, RULER_H, t.ruler);
            p.rect(0.0, RULER_H, KEYS_W, h - RULER_H, t.key_white);
            let rows = ((h - RULER_H) / ROW_H).ceil() as usize;
            for row in 0..rows {
                let y = RULER_H + row as f32 * ROW_H;
                let black = BLACK[row % 12];
                let back = if black { t.roll_black } else { t.roll_white };
                p.rect(KEYS_W, y, w - KEYS_W, ROW_H, back);
                p.rect(KEYS_W, y, w - KEYS_W, 1.0, t.split);
                if black {
                    p.round(0.0, y, KEYS_W * 0.6, ROW_H, 1.5, t.key_black);
                } else if row % 12 == 0 || row % 12 == 7 {
                    // The B/C and E/F borders, where two white keys touch.
                    p.rect(0.0, y + ROW_H - 1.0, KEYS_W, 1.0, t.split);
                }
            }
            for beat in 0..((w - KEYS_W) / BEAT_W) as usize + 1 {
                let x = KEYS_W + beat as f32 * BEAT_W;
                let (color, top) = if beat % 4 == 0 {
                    (t.grid_line, 4.0)
                } else {
                    (t.grid_beat, RULER_H - 5.0)
                };
                p.rect(x, top, 1.0, h - top, color);
            }
            p.rect(KEYS_W, 0.0, 1.0, h, t.playhead);
        },
    )
    .flex_1()
    .h_full()
    .overflow_hidden()
}

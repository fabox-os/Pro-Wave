//! An empty channel strip, the same in the Mixer and the inspector.

use gpui::{canvas, div, Div, IntoElement, ParentElement, Rgba, Styled};
use prowave_ui_kit::{dp, icon, DpStyled, Icon, Painter};

use super::parts::letter;
use super::Look;

/// The dB figures beside a fader, with their place from the top (0 to 1), after Logic.
pub(super) const FADER_SCALE: [(&str, f32); 9] = [
    ("6", 0.0),
    ("3", 0.13),
    ("0", 0.26),
    ("-3", 0.39),
    ("-6", 0.52),
    ("-10", 0.62),
    ("-20", 0.79),
    ("-40", 0.9),
    ("∞", 1.0),
];

/// What a strip is, which decides its rows and the colour of its name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Audio,
    Output,
    Master,
}

/// Which rows there is room for, shared by the strips and the Mixer's labels.
#[derive(Clone, Copy)]
pub(super) struct Rows {
    pub inserts: usize,
    pub sends: bool,
}

impl Rows {
    /// The rows that leave the fader a usable height in a strip `height` points tall.
    pub(super) fn fitting(height: f32) -> Self {
        Self {
            inserts: if height >= 420.0 { 5 } else { 2 },
            sends: height >= 320.0,
        }
    }
}

/// The height of each row, so that the labels line up with the strips.
pub(super) const INPUT_H: f32 = 18.0;
pub(super) const SENDS_H: f32 = 18.0;
pub(super) const OUTPUT_H: f32 = 18.0;
pub(super) const GROUP_H: f32 = 18.0;
pub(super) const PAN_H: f32 = 36.0;
pub(super) const DB_H: f32 = 18.0;

fn row(height: f32) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .h(dp(height))
        .px(dp(4.0))
}

fn slot(look: &Look, color: Rgba) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .h(dp(look.m.slot_h))
        .rounded(dp(look.m.radius - 1.0))
        .bg(color)
        .text_size(dp(10.5))
}

fn field(look: &Look, text: &'static str, color: Rgba) -> Div {
    slot(look, look.theme.field).text_color(color).child(text)
}

fn pan_knob(look: &Look) -> impl IntoElement {
    let t = look.theme;
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let mut p = Painter::new(window, bounds);
            p.round(1.0, 1.0, 30.0, 30.0, 15.0, t.pan_body);
            p.round(13.5, 6.0, 5.0, 5.0, 2.5, t.pan_dot);
        },
    )
    .size(dp(32.0))
}

/// The fader, its ticks and the two meter bars, at unity and silent.
fn fader(look: &Look) -> impl IntoElement {
    let (t, m) = (look.theme, look.m);
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let mut p = Painter::new(window, bounds);
            let (w, h) = p.size();
            let (cap_w, cap_h) = (m.fader_cap_w, m.fader_cap_h);
            let travel = (h - cap_h).max(0.0);
            let cx = (w * 0.33).round();
            for (_, at) in FADER_SCALE {
                let y = (cap_h / 2.0 + at * travel).round();
                p.rect(cx - 12.0, y, 7.0, 1.0, t.text_dim);
                p.rect(cx + 5.0, y, 4.0, 1.0, t.text_dim);
            }
            p.rect(cx - 1.5, cap_h / 2.0, 3.0, travel, t.fader_track);
            let top = cap_h / 2.0 + FADER_SCALE[2].1 * travel - cap_h / 2.0;
            p.round(cx - cap_w / 2.0, top + 2.0, cap_w, cap_h, 2.0, t.split);
            p.round(cx - cap_w / 2.0, top, cap_w, cap_h, 2.0, t.fader_cap);
            p.rect(
                cx - cap_w / 2.0,
                top + cap_h / 2.0,
                cap_w,
                cap_h / 2.0 - 2.0,
                t.fader_cap_dark,
            );
            p.rect(cx - cap_w / 2.0, top + cap_h / 2.0, cap_w, 1.0, t.split);
            let meter = (w * 0.66).round();
            for x in [meter, meter + 6.0] {
                p.rect(x, cap_h / 2.0, 5.0, travel, t.meter_bg);
            }
        },
    )
    .w_full()
    .h_full()
}

fn pair(look: &Look, a: &'static str, b: &'static str) -> Div {
    row(20.0)
        .gap(dp(5.0))
        .child(letter(look, a, 27.0))
        .child(letter(look, b, 27.0))
}

pub(super) fn strip(look: &Look, kind: Kind, name: &'static str, rows: Rows) -> Div {
    let t = look.theme;
    let audio = kind == Kind::Audio;
    let color = match kind {
        Kind::Audio => t.strip_audio,
        Kind::Output => t.strip_output,
        Kind::Master => t.strip_master,
    };
    let input = row(INPUT_H).children(audio.then(|| {
        slot(look, t.slot_input)
            .justify_between()
            .px(dp(4.0))
            .child(icon(Icon::Mono, 9.0, t.text))
            .child("Input 1")
    }));
    let inserts = (0..rows.inserts).fold(
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .px(dp(4.0))
            .gap(dp(look.m.slot_pitch - look.m.slot_h)),
        |col, _| col.child(slot(look, t.slot_empty)),
    );
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(look.m.strip_w))
        .h_full()
        .overflow_hidden()
        .border_r_dp(1.0)
        .border_color(t.strip_line)
        .child(input)
        .child(inserts)
        .children(rows.sends.then(|| {
            row(SENDS_H).children((kind != Kind::Master).then(|| slot(look, t.slot_empty)))
        }))
        .child(
            row(OUTPUT_H).children(
                (kind != Kind::Master).then(|| slot(look, t.slot_output).child("St Out")),
            ),
        )
        .child(row(GROUP_H).child(field(look, "", t.group_text)))
        .child(row(PAN_H).children((kind != Kind::Master).then(|| pan_knob(look))))
        .child(
            row(DB_H)
                .gap(dp(3.0))
                .child(field(look, "0.0", t.text))
                .children((kind != Kind::Master).then(|| field(look, "-∞", t.peak_green))),
        )
        .child(div().flex_1().min_h_0().child(fader(look)))
        .child(row(16.0).justify_end().children(audio.then(|| {
            div()
                .flex()
                .gap(dp(1.0))
                .child(letter(look, "R", 16.0))
                .child(letter(look, "I", 16.0))
        })))
        .child(pair(
            look,
            "M",
            if kind == Kind::Master { "D" } else { "S" },
        ))
        .child(
            row(look.m.name_block_h)
                .mt(dp(3.0))
                .bg(color)
                .text_size(dp(10.5))
                .child(name),
        )
}

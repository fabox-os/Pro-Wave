//! Match EQ, laid out as Logic's: the learned spectra and the correction curve over a dark
//! display with the Apply slider at its right, then the Current and Reference learn buttons and
//! Clear, and the smoothing and output. Learning takes the sound of the effect while its window
//! is open.

use gpui::{div, AnyElement, InteractiveElement, IntoElement, ParentElement, Rgba, Styled};
use prowave_document::i18n::{tr, trf};
use prowave_document::model::Insert;
use prowave_fx::match_eq::idx;
use prowave_studio::fxp_match_eq::{across, down, lines, Learning, GRAPH_DB};
use prowave_ui_kit::{dp, hex, Button, Fader, Taper, Theme};

use super::super::face::{Face, CELL_H};
use super::super::graph;
use crate::shell::canvas::{alpha, Area, Canvas};

const WIDTH: f32 = 880.0;
const PAD: f32 = 12.0;
const GAP: f32 = 8.0;
const GRAPH_H: f32 = 260.0;
const APPLY_W: f32 = 64.0;
const GRAPH_W: f32 = WIDTH - 2.0 * PAD - APPLY_W - GAP;
const BAR_H: f32 = 40.0;
const HINT_H: f32 = 18.0;

/// The colour of the current sound, the reference and the curve.
const CURRENT: u32 = 0x58bfb4;
const REFERENCE: u32 = 0xe8ecf4;
const CURVE: u32 = 0xc9c270;

pub(crate) fn size(_: &Insert) -> (f32, f32) {
    let rows = GRAPH_H + BAR_H + CELL_H + HINT_H + 3.0 * GAP;
    (WIDTH, 2.0 * PAD + rows)
}

pub(crate) fn draw(face: &Face) -> AnyElement {
    let side = face.values.value(idx::SIDE_CHAIN).round() >= 1.0;
    let apply = face.info(idx::APPLY);
    let slider = div()
        .flex()
        .flex_col()
        .items_center()
        .w(dp(APPLY_W))
        .h(dp(GRAPH_H))
        .child(
            div().flex_1().min_h_0().w(dp(28.0)).child(
                Fader::new(
                    face.id("apply"),
                    face.values.value(idx::APPLY),
                    Taper::linear(apply.min, apply.max),
                )
                .default_value(apply.default)
                .disabled(!face.values.free(idx::APPLY))
                .label(apply.name)
                .on_edit(face.edit(idx::APPLY)),
            ),
        )
        .child(
            div()
                .text_size(dp(10.0))
                .text_color(face.theme.text_dim)
                .child(apply.name),
        )
        .child(face.value_box(idx::APPLY, APPLY_W - 4.0, |_, v| format!("{v:+.0} %")));
    let hint = (!side).then(|| {
        div()
            .id(face.id("hint"))
            .debug_selector({
                let name = face.id("hint");
                move || name.to_string()
            })
            .h(dp(HINT_H))
            .text_size(dp(10.0))
            .text_color(face.theme.text_dim)
            .child(tr(
                "Without a side chain, play the reference on this strip to learn it.",
            ))
    });
    div()
        .flex()
        .flex_col()
        .gap(dp(GAP))
        .p(dp(PAD))
        .child(div().flex().gap(dp(GAP)).child(display(face)).child(slider))
        .child(steps(face))
        .child(
            div()
                .flex()
                .justify_center()
                .gap(dp(24.0))
                .child(face.control(idx::SMOOTHING))
                .child(face.control(idx::OUTPUT)),
        )
        .children(hint)
        .into_any_element()
}

/// The learned spectra, levels around their own average, and the correction as applied.
fn display(face: &Face) -> impl IntoElement {
    let lines = lines(&face.bank(), face.values.value(idx::APPLY));
    let paint = move |c: &mut Canvas, a: Area, theme: Theme| {
        c.shaded(
            &[
                (a.x, a.y),
                (a.right(), a.y),
                (a.right(), a.bottom()),
                (a.x, a.bottom()),
            ],
            hex(0x0c1628),
            hex(0x18263e),
        );
        let faint = alpha(crate::shell::canvas::WHITE, 0.08);
        for (hz, label) in [
            (50.0, "50"),
            (100.0, "100"),
            (200.0, "200"),
            (500.0, "500"),
            (1e3, "1k"),
            (2e3, "2k"),
            (5e3, "5k"),
            (1e4, "10k"),
        ] {
            let x = a.x + a.w * across(hz);
            c.rect(Area::new(x, a.y, 1.0, a.h), faint);
            c.text(x + 3.0, a.bottom() - 8.0, 9.0, theme.text_dim, label);
        }
        for db in [-20.0, -10.0, 10.0, 20.0] {
            let y = a.y + a.h * down(db);
            c.rect(Area::new(a.x, y, a.w, 1.0), faint);
            c.text(
                a.x + 4.0,
                y - 6.0,
                9.0,
                theme.text_dim,
                &format!("{db:+.0}"),
            );
        }
        let zero = a.y + a.h * down(0.0);
        c.rect(
            Area::new(a.x, zero, a.w, 1.0),
            alpha(crate::shell::canvas::WHITE, 0.3),
        );
        c.text_right(
            a.right() - 4.0,
            a.y + 9.0,
            9.0,
            theme.text_dim,
            &format!("±{GRAPH_DB:.0} dB"),
        );
        let place = |points: &[(f32, f32)]| -> Vec<(f32, f32)> {
            points
                .iter()
                .map(|&(x, y)| (a.x + a.w * x, a.y + a.h * y))
                .collect()
        };
        let mut line = |points: &[(f32, f32)], colour: Rgba, width: f32, under: Option<f32>| {
            if points.is_empty() {
                return;
            }
            let points = place(points);
            if let Some(base) = under {
                graph::area_under(c, &points, base, alpha(colour, 0.25));
            }
            c.line(&points, width, colour);
        };
        line(&lines.current, hex(CURRENT), 1.2, Some(a.bottom()));
        line(&lines.reference, hex(REFERENCE), 1.0, None);
        line(&lines.curve, hex(CURVE), 2.2, Some(zero));
    };
    graph::graph(face.id("display"), (GRAPH_W, GRAPH_H), paint, [])
}

/// Current, Reference and EQ Curve, as Logic steps through them.
fn steps(face: &Face) -> gpui::Div {
    let learn = face.memory.learn.as_ref();
    let frames = learn.map(|l| l.frames());
    let step = |name: &'static str, what: Learning, label: &'static str, id: &'static str| {
        let active = learn.is_some_and(|l| l.what == what);
        let run = face.on_shell(move |shell, key, window, cx| {
            shell.plugin_learn(key, what, window, cx);
        });
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_between()
            .px(dp(10.0))
            .h(dp(BAR_H))
            .rounded(dp(4.0))
            .bg(if active {
                hex(0x1f5a58)
            } else {
                face.theme.plugin_header
            })
            .child(tr(name))
            .child(
                Button::new(face.id(id))
                    .text(tr(label))
                    .width(122.0)
                    .on(active)
                    .lit(hex(0x9c2c24))
                    .on_toggle(move |_, window, cx| run(window, cx)),
            )
    };
    let clear = {
        let run = face.on_shell(|shell, key, window, cx| {
            shell.plugin_clear_match(key, window, cx);
        });
        Button::new(face.id("clear"))
            .text(tr("Clear"))
            .width(64.0)
            .on_click(move |window, cx| run(window, cx))
    };
    let status = frames.map(|n| {
        div()
            .id(face.id("frames"))
            .debug_selector({
                let name = face.id("frames");
                move || name.to_string()
            })
            .text_size(dp(10.0))
            .text_color(face.theme.text_dim)
            .child(trf("Learning… {} frames", &[&n]))
    });
    div()
        .flex()
        .gap(dp(GAP))
        .child(step(
            "Current",
            Learning::Current,
            "Learn Current",
            "learn-current",
        ))
        .child(step(
            "Reference",
            Learning::Reference,
            "Learn Reference",
            "learn-reference",
        ))
        .child(
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_between()
                .px(dp(10.0))
                .h(dp(BAR_H))
                .rounded(dp(4.0))
                .bg(face.theme.plugin_header)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(tr("EQ Curve"))
                        .children(status),
                )
                .child(clear),
        )
}

//! The Compressor: its models over the transfer curve (the threshold marked, unity faint) with
//! the gain reduction beside it, then the five main knobs and the settings that go with a
//! model. The side chain is in the window's header.

use gpui::{div, AnyElement, IntoElement, ParentElement, Styled};
use prowave_document::i18n::{tr, trf};
use prowave_document::model::Insert;
use prowave_fx::compressor::{idx, MODELS};
use prowave_studio::fx_curves::compressor_out;
use prowave_ui_kit::{dp, Button, Theme};

use super::super::face::{Face, CELL_H};
use super::super::{graph, Act};
use crate::shell::canvas::{alpha, Area, Canvas};

const WIDTH: f32 = 760.0;
const PAD: f32 = 14.0;
const GRAPH_H: f32 = 210.0;
const MODEL_W: f32 = 118.0;
const SPAN_DB: f32 = 60.0;
const MAIN: [usize; 5] = [
    idx::THRESHOLD,
    idx::RATIO,
    idx::ATTACK,
    idx::RELEASE,
    idx::MAKE_UP,
];
const MORE: [usize; 4] = [
    idx::KNEE,
    idx::MIX,
    idx::SIDE_FILTER,
    idx::LIMITER_THRESHOLD,
];
const LISTS: [usize; 3] = [idx::AUTO_GAIN, idx::DETECTOR, idx::DISTORTION];

pub(crate) fn size(_: &Insert) -> (f32, f32) {
    (WIDTH, 2.0 * PAD + 26.0 + GRAPH_H + 2.0 * CELL_H + 66.0)
}

pub(crate) fn draw(face: &Face) -> AnyElement {
    let knobs = |params: &[usize]| {
        div()
            .flex()
            .justify_around()
            .children(params.iter().map(|&p| knob(face, p)))
    };
    let lists = div()
        .flex()
        .items_center()
        .gap(dp(8.0))
        .children(LISTS.iter().map(|&p| {
            div()
                .flex()
                .items_center()
                .gap(dp(4.0))
                .child(
                    div()
                        .text_size(dp(10.0))
                        .text_color(face.theme.text_dim)
                        .child(tr(face.info(p).name)),
                )
                .child(face.choice(p, 90.0))
        }));
    div()
        .flex()
        .flex_col()
        .gap(dp(6.0))
        .p(dp(PAD))
        .child(models(face))
        .child(curve(face))
        .child(knobs(&MAIN))
        .child(knobs(&MORE))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(face.switch(idx::LIMITER, face.info(idx::LIMITER).name.into()))
                .child(lists),
        )
        .child(
            div()
                .text_size(dp(10.0))
                .text_color(face.theme.text_dim)
                .child(tr("Drag a knob to adjust · double-click to reset")),
        )
        .into_any_element()
}

/// A knob with its name and value; the ratio reads "3.0 : 1", as Logic writes it.
fn knob(face: &Face, param: usize) -> gpui::Div {
    if param != idx::RATIO {
        return face.knob_cell(param);
    }
    let text = face.text(param, face.values.value(param));
    face.cell(
        face.info(param).name.into(),
        param,
        face.knob(param).into_any_element(),
        text.replace(" :1", " : 1"),
    )
}

/// One button for each model.
fn models(face: &Face) -> gpui::Div {
    let chosen = face.values.value(idx::MODEL).round().max(0.0) as usize;
    let free = face.values.free(idx::MODEL);
    let lit = alpha(face.theme.compressor_gold, 0.35);
    div()
        .flex()
        .justify_between()
        .children(MODELS.iter().enumerate().map(|(i, name)| {
            let run = face.act(Act::Set(idx::MODEL, i as f32));
            Button::new(face.id(format!("model{i}")))
                .text(*name)
                .width(MODEL_W)
                .on(i == chosen.min(MODELS.len() - 1))
                .lit(lit)
                .disabled(!free)
                .on_toggle(move |_, window, cx| run(window, cx))
        }))
}

/// The transfer curve with the threshold marked, and the gain reduction falling beside it.
fn curve(face: &Face) -> impl IntoElement {
    let params = face
        .values
        .insert
        .kind
        .clamp_params(face.values.insert.params);
    let reduction = face.reduction;
    let paint = move |c: &mut Canvas, a: Area, theme: Theme| {
        graph::well(c, a, theme);
        let gold = theme.compressor_gold;
        let plot = Area::new(a.x + 14.0, a.y + 12.0, a.w - 82.0, a.h - 40.0);
        let at = [0.0, 0.25, 0.5, 0.75, 1.0];
        graph::grid(c, plot, &at, &at, theme.plugin_grid);
        c.line(
            &[(plot.x, plot.bottom()), (plot.right(), plot.y)],
            1.0,
            theme.plugin_line,
        );
        let up = |db: f32| (db.clamp(-SPAN_DB, 0.0) + SPAN_DB) / SPAN_DB;
        let threshold = params[idx::THRESHOLD];
        let x = plot.x + plot.w * up(threshold);
        c.rect(Area::new(x, plot.y, 1.0, plot.h), alpha(gold, 0.5));
        c.text(
            x + 6.0,
            plot.y + 12.0,
            12.0,
            gold,
            &format!("{threshold:.0} dB"),
        );
        let points = graph::curve(plot, 120, |t| {
            1.0 - up(compressor_out(&params, SPAN_DB * t - SPAN_DB))
        });
        c.line(&points, 6.0, alpha(gold, 0.18));
        c.line(&points, 2.4, gold);
        let amount = format!("{reduction:.1}");
        let text = trf("Gain Reduction: {} dB", &[&amount]);
        c.text(a.x + 14.0, a.bottom() - 13.0, 12.0, gold, &text);
        let bar = Area::new(a.right() - 42.0, plot.y, 22.0, plot.h);
        graph::reduction_bar(c, bar, reduction, 24.0, gold);
    };
    graph::graph(face.id("curve"), (WIDTH - 2.0 * PAD, GRAPH_H), paint, [])
}

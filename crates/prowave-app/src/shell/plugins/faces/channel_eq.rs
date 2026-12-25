//! The Channel EQ, laid out as Logic's: a switch over each band, the display with the analyzer,
//! the response and a node for each band that is on, a column of values under each band, the
//! output gain at the right, and the analyzer and processing controls along the bottom.

use gpui::{div, AnyElement, IntoElement, ParentElement, Rgba, Styled};
use prowave_document::i18n::tr;
use prowave_document::model::Insert;
use prowave_fx::channel_eq::{
    index, response_db, BANDS, COUPLE, FREQ, GAIN, ON, OUTPUT, PROCESSING, Q,
};
use prowave_studio::fx_curves::{
    band_has_gain, band_node, channel_eq_text, hz_at, hz_fraction, spectrum, Analyzer,
    ANALYZER_FLOOR_DB, BAND_NAMES, CHANNEL_EQ_DB,
};
use prowave_ui_kit::{dp, hex, Button, ButtonLook, Fader, Node, Taper, Theme};

use super::super::face::Face;
use super::super::{graph, node, Act};
use crate::shell::canvas::{alpha, Area, Canvas};

const RATE: f32 = 48_000.0;
/// The window, and its parts, in points.
const WIDTH: f32 = 896.0;
const SCALE_W: f32 = 36.0;
const GAIN_W: f32 = 56.0;
const PLOT_W: f32 = WIDTH - 2.0 * SCALE_W - GAIN_W;
const PLOT_H: f32 = 250.0;
const SWITCH_H: f32 = 30.0;
const COLUMN_W: f32 = PLOT_W / BANDS as f32;
const VALUES_H: f32 = 66.0;
const BOTTOM_H: f32 = 36.0;
const HINT_H: f32 = 20.0;
/// How many places of the analyzer and of the curve.
const POINTS: usize = 240;

/// The colour of each band.
const BAND_COLOURS: [u32; BANDS] = [
    0x9aa3ab, 0xd8903a, 0xc9c93f, 0x57c94a, 0x3fc3a0, 0x5aa6e0, 0xa484dc, 0x9aa3ab,
];

pub(crate) fn size(_: &Insert) -> (f32, f32) {
    (
        WIDTH,
        SWITCH_H + PLOT_H + VALUES_H + BOTTOM_H + HINT_H + 8.0,
    )
}

fn band_colour(band: usize) -> Rgba {
    hex(BAND_COLOURS[band])
}

/// The sign of a band's filter, as Logic draws them over the display.
fn symbol(band: usize) -> &'static [(f32, f32)] {
    match band {
        0 => &[(0.0, 1.0), (0.35, 0.2), (0.55, 0.1), (1.0, 0.1)],
        1 => &[(0.0, 0.2), (0.35, 0.2), (0.6, 0.75), (1.0, 0.75)],
        6 => &[(0.0, 0.75), (0.4, 0.75), (0.65, 0.2), (1.0, 0.2)],
        7 => &[(0.0, 0.1), (0.45, 0.1), (0.65, 0.2), (1.0, 1.0)],
        _ => &[
            (0.0, 0.6),
            (0.25, 0.6),
            (0.5, 0.05),
            (0.75, 0.6),
            (1.0, 0.6),
        ],
    }
}

pub(crate) fn draw(face: &Face) -> AnyElement {
    let shown: Vec<f32> = (0..face.values.insert.kind.params().len())
        .map(|i| face.values.value(i))
        .collect();
    let mut columns = div().flex();
    let mut switches = div().flex();
    for band in 0..BANDS {
        switches = switches.child(switch(face, band));
        columns = columns.child(column(face, band));
    }
    let gain = div()
        .flex()
        .flex_col()
        .items_center()
        .w(dp(GAIN_W))
        .h(dp(PLOT_H))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w(dp(28.0))
                .child(fader(face, OUTPUT)),
        )
        .child(
            div()
                .text_size(dp(10.0))
                .text_color(face.theme.text_dim)
                .child(tr("Gain")),
        )
        .child(value(face, OUTPUT, GAIN_W - 4.0, face.theme.text));
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .child(div().w(dp(SCALE_W)))
                .child(switches)
                .h(dp(SWITCH_H)),
        )
        .child(
            div()
                .flex()
                .items_start()
                .child(scale(true))
                .child(display(face, shown))
                .child(scale(false))
                .child(gain),
        )
        .child(div().flex().child(div().w(dp(SCALE_W))).child(columns))
        .child(bottom(face))
        .child(
            div()
                .h(dp(HINT_H))
                .px(dp(SCALE_W))
                .text_size(dp(10.0))
                .text_color(face.theme.text_dim)
                .child(tr(
                    "Drag a value or a node to adjust · Double-click to reset",
                )),
        )
        .into_any_element()
}

/// The switch of a band over the display.
fn switch(face: &Face, band: usize) -> impl IntoElement {
    let param = index(band, ON);
    let on = face.values.value(param) >= 0.5;
    let ink = if on {
        band_colour(band)
    } else {
        alpha(face.theme.text_dim, 0.6)
    };
    let sign = graph::graph(
        face.id(format!("sign{band}")),
        (30.0, 16.0),
        move |c: &mut Canvas, a: Area, _: Theme| {
            let points: Vec<(f32, f32)> = symbol(band)
                .iter()
                .map(|&(x, y)| (a.x + 2.0 + x * (a.w - 4.0), a.y + 2.0 + y * (a.h - 4.0)))
                .collect();
            c.line(&points, 1.4, ink);
        },
        [],
    );
    let (shell, key, free) = (face.shell.clone(), face.key, face.values.free(param));
    let name = format!("{} {}", band + 1, BAND_NAMES[band]);
    let button = Button::new(face.id(format!("band{band}")))
        .look(ButtonLook::Plain)
        .width(COLUMN_W)
        .height(SWITCH_H - 4.0)
        .label(name.clone())
        .tooltip(name)
        .disabled(!free)
        .on(on)
        .lit(alpha(band_colour(band), 0.14))
        .on_toggle(move |on, window, cx| {
            let act = Act::Set(param, f32::from(u8::from(on)));
            shell.update(cx, |shell, cx| shell.plugin_act(key, act, window, cx));
        });
    div().relative().child(button).child(
        div()
            .absolute()
            .top(dp(5.0))
            .left(dp((COLUMN_W - 30.0) / 2.0))
            .child(sign),
    )
}

/// The frequency, gain or slope, and Q of a band, in its colour.
fn column(face: &Face, band: usize) -> gpui::Div {
    let on = face.values.value(index(band, ON)) >= 0.5;
    let ink = if on {
        band_colour(band)
    } else {
        alpha(face.theme.text_dim, 0.7)
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(dp(1.0))
        .w(dp(COLUMN_W))
        .h(dp(VALUES_H))
        .pt(dp(3.0))
        .children(
            [FREQ, GAIN, Q].map(|field| value(face, index(band, field), COLUMN_W - 16.0, ink)),
        )
}

fn value(face: &Face, param: usize, width: f32, ink: Rgba) -> impl IntoElement {
    let kind = face.values.insert.kind;
    face.value_box(param, width, move |info, v| channel_eq_text(kind, info, v))
        .bare()
        .height(20.0)
        .text_size(11.5)
        .ink(ink)
}

/// The output gain's fader.
fn fader(face: &Face, param: usize) -> Fader {
    let info = face.info(param);
    Fader::new(
        face.id("gain"),
        face.values.value(param),
        Taper::linear(info.min, info.max),
    )
    .marks(&[info.default])
    .default_value(info.default)
    .disabled(!face.values.free(param))
    .label(info.name)
    .on_edit(face.edit(param))
}

/// The analyzer's levels at the left, the gain's at the right.
fn scale(analyzer: bool) -> impl IntoElement {
    let paint = move |c: &mut Canvas, a: Area, theme: Theme| {
        let dim = theme.text_dim;
        if analyzer {
            for step in 0..7 {
                let db = step as f32 * 15.0;
                let y = a.y + (a.h - 12.0) * db / -ANALYZER_FLOOR_DB + 6.0;
                c.text_right(a.right() - 6.0, y, 9.0, dim, &format!("{db:.0}"));
            }
        } else {
            for db in [20.0f32, 10.0, 0.0, -10.0, -20.0] {
                let y = a.y + a.h * (0.5 - db / (2.0 * CHANNEL_EQ_DB));
                c.text(a.x + 6.0, y, 9.0, dim, &format!("{:.0}", db.abs()));
            }
        }
    };
    let name = if analyzer {
        "eq-scale-left"
    } else {
        "eq-scale-right"
    };
    graph::graph(name.into(), (SCALE_W, PLOT_H), paint, [])
}

/// The display with its nodes.
fn display(face: &Face, shown: Vec<f32>) -> impl IntoElement {
    let lit: Vec<usize> = (0..BANDS)
        .filter(|&b| face.values.value(index(b, ON)) >= 0.5)
        .collect();
    let nodes: Vec<AnyElement> = lit
        .iter()
        .map(|&band| band_handle(face, band).into_any_element())
        .collect();
    let tap = face.analyzer.source(face.tap);
    let samples: Option<(Vec<f32>, f32)> =
        tap.map(|s| (s.iter().copied().collect(), face.tap.rate()));
    let paint = move |c: &mut Canvas, a: Area, theme: Theme| {
        c.shaded(
            &[
                (a.x, a.y),
                (a.right(), a.y),
                (a.right(), a.bottom()),
                (a.x, a.bottom()),
            ],
            theme.eq_display_top,
            theme.eq_display_bottom,
        );
        let x_of = |hz: f32| a.x + a.w * hz_fraction(hz);
        let y_of = |db: f32| a.y + a.h * (0.5 - db.clamp(-CHANNEL_EQ_DB, CHANNEL_EQ_DB) / 48.0);
        for hz in [
            30.0, 40.0, 50.0, 60.0, 80.0, 100.0, 200.0, 300.0, 400.0, 500.0, 800.0, 1e3, 2e3, 3e3,
            4e3, 6e3, 8e3, 1e4,
        ] {
            c.rect(Area::new(x_of(hz), a.y, 1.0, a.h), theme.plugin_grid);
        }
        for db in [-20.0, -15.0, -10.0, -5.0, 5.0, 10.0, 15.0, 20.0] {
            c.rect(Area::new(a.x, y_of(db), a.w, 1.0), theme.plugin_grid);
        }
        if let Some((samples, rate)) = &samples {
            let levels = spectrum(samples, *rate, POINTS);
            let points: Vec<(f32, f32)> = levels
                .iter()
                .enumerate()
                .map(|(i, db)| {
                    let above = (db - ANALYZER_FLOOR_DB) / -ANALYZER_FLOOR_DB;
                    let x = a.x + a.w * i as f32 / (POINTS - 1) as f32;
                    (x, a.bottom() - above.clamp(0.0, 1.0) * a.h)
                })
                .collect();
            graph::area_under(c, &points, a.bottom(), alpha(theme.eq_display_curve, 0.22));
            c.line(&points, 1.0, alpha(theme.eq_display_curve, 0.8));
        }
        let response = |params: &[f32]| {
            graph::curve(a, POINTS, |t| {
                let db = response_db(params, hz_at(t), RATE);
                0.5 - db.clamp(-CHANNEL_EQ_DB, CHANNEL_EQ_DB) / 48.0
            })
        };
        let zero = y_of(0.0);
        // Each band's own shape, faint in its colour; a band that changes nothing has none.
        let shaped = |b: usize| !band_has_gain(b) || shown[index(b, GAIN)].abs() > 0.05;
        for band in (0..BANDS).filter(|&b| shown[index(b, ON)] >= 0.5 && shaped(b)) {
            let mut alone = shown.clone();
            for other in (0..BANDS).filter(|&b| b != band) {
                alone[index(other, ON)] = 0.0;
            }
            alone[OUTPUT] = 0.0;
            graph::area_under(c, &response(&alone), zero, alpha(band_colour(band), 0.14));
        }
        let points = response(&shown);
        graph::area_under(c, &points, zero, alpha(theme.eq_display_curve, 0.45));
        c.line(&points, 1.4, alpha(crate::shell::canvas::WHITE, 0.75));
        c.rect(Area::new(a.x, zero, a.w, 1.0), alpha(theme.text_dim, 0.5));
        for (hz, label) in [
            (20.0, "20"),
            (30.0, "30"),
            (50.0, "50"),
            (100.0, "100"),
            (200.0, "200"),
            (300.0, "300"),
            (500.0, "500"),
            (1e3, "1k"),
            (2e3, "2k"),
            (3e3, "3k"),
            (4e3, "4k"),
            (6e3, "6k"),
            (8e3, "8k"),
            (1e4, "10k"),
            (2e4, "20k"),
        ] {
            let width = c.width_of(label, 9.0);
            let x = (x_of(hz) - width / 2.0).clamp(a.x + 2.0, a.right() - width - 2.0);
            c.text(x, zero + 9.0, 9.0, theme.text_dim, label);
        }
    };
    graph::graph(face.id("display"), (PLOT_W, PLOT_H), paint, nodes)
}

/// The handle of a band: its frequency across and its gain up and down; the wheel turns its Q.
fn band_handle(face: &Face, band: usize) -> Node {
    let (hz, db) = band_node(&face.values, band);
    let (fp, gp, qp) = (index(band, FREQ), index(band, GAIN), index(band, Q));
    let free = face.values.free(fp) && (!band_has_gain(band) || face.values.free(gp));
    let info = face.info(qp);
    let q = face.values.value(qp);
    let (shell, key, q_free) = (face.shell.clone(), face.key, face.values.free(qp));
    Node::new(
        face.id(format!("node{band}")),
        hz_fraction(hz),
        0.5 - db / (2.0 * CHANNEL_EQ_DB),
        band_colour(band),
    )
    .text((band + 1).to_string())
    .label(BAND_NAMES[band])
    .locked(!free)
    .on_edit(node(&face.shell, face.key, band))
    .on_wheel(move |way, window, cx| {
        if q_free {
            let act = Act::Set(qp, info.from_norm(info.to_norm(q) + way * 0.02));
            shell.update(cx, |shell, cx| shell.plugin_act(key, act, window, cx));
        }
    })
}

/// The analyzer, Gain-Q Couple and the processing mode.
fn bottom(face: &Face) -> gpui::Div {
    let lit = face.theme.button_on;
    let button = |what: &str, text: String, on: bool, act: Act| {
        let run = face.act(act);
        Button::new(face.id(what))
            .text(text)
            .on(on)
            .lit(lit)
            .on_toggle(move |_, window, cx| run(window, cx))
    };
    let analyzing = face.analyzer != Analyzer::Off;
    let shows = match face.analyzer {
        Analyzer::Pre => Analyzer::Pre,
        _ => Analyzer::Post,
    };
    let toggled = if analyzing { Analyzer::Off } else { shows };
    let other = match face.analyzer {
        Analyzer::Post => Analyzer::Pre,
        _ => Analyzer::Post,
    };
    let couple = face.info(COUPLE);
    let mode = face.info(PROCESSING);
    let next = |param: usize, info: &prowave_engine::ParamInfo| {
        let now = face.values.value(param);
        let to = if now + 1.0 > info.max {
            info.min
        } else {
            now + 1.0
        };
        Act::Set(param, to.round())
    };
    let cycling = |param: usize, info: &'static prowave_engine::ParamInfo| {
        let text = channel_eq_text(face.values.insert.kind, info, face.values.value(param));
        button(&format!("cycle{param}"), text, false, next(param, info))
            .width(120.0)
            .label(info.name)
            .disabled(!face.values.free(param))
    };
    let caption = |text: &'static str| {
        div()
            .text_size(dp(10.0))
            .text_color(face.theme.text_dim)
            .child(text)
    };
    div()
        .flex()
        .items_center()
        .gap(dp(8.0))
        .h(dp(BOTTOM_H))
        .px(dp(SCALE_W))
        .child(
            button(
                "analyzer",
                tr("Analyzer").to_string(),
                analyzing,
                Act::Analyzer(toggled),
            )
            .width(80.0),
        )
        .child(
            button(
                "source",
                shows.label().to_string(),
                false,
                Act::Analyzer(other),
            )
            .width(46.0),
        )
        .child(div().w(dp(12.0)))
        .child(caption(couple.name))
        .child(cycling(COUPLE, couple))
        .child(div().w(dp(12.0)))
        .child(caption(mode.name))
        .child(cycling(PROCESSING, mode))
}

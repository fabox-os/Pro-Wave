//! The Channel EQ's own window (Logic: the Channel EQ): a glass title, the effect's name with
//! Bypass and Reset, the analyzer and the response over 20 Hz to 20 kHz with a node for each
//! band that can be dragged, a column for each of the eight bands, and the output settings.
//!
//! Everything is laid out on the 2000 x 1077 grid of the design and scaled to the window. Every
//! knob is automatable like the other effect windows' (its lane's value shows while one plays),
//! turns by dragging up and down (Shift for fine steps) or with the mouse wheel, and goes back to
//! its default with a double-click.

use crate::fx_tap::Tap;
use crate::fx_ui::Edit;
use crate::fxp_common::Ctl;
use crate::model::{Insert, Track};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui,
};
use prowave_fx::channel_eq::{
    index, BandKind, BANDS, COUPLE, FREQ, GAIN, KINDS, ON, OUTPUT, PROCESSING, Q,
};
use prowave_fx::dsp::Fft;

/// Points per design unit: the window is 1000 points wide.
const S: f32 = 0.5;
const DESIGN_W: f32 = 2000.0;
const DESIGN_H: f32 = 1210.0;

const BODY: Color32 = Color32::from_rgb(0x06, 0x0f, 0x16);
const WELL: Color32 = Color32::from_rgb(0x07, 0x14, 0x1c);
const EDGE: Color32 = Color32::from_rgb(0x2c, 0x4a, 0x5a);
const STEEL: Color32 = Color32::from_rgb(0x6c, 0x86, 0x94);
const CYAN: Color32 = Color32::from_rgb(0x4f, 0xd0, 0xf2);
const ICE: Color32 = Color32::from_rgb(0xcf, 0xf3, 0xfb);
const TEXT: Color32 = Color32::from_rgb(0xe8, 0xf4, 0xf8);
const SOFT: Color32 = Color32::from_rgb(0xa9, 0xc2, 0xcc);
const FAINT: Color32 = Color32::from_rgb(0x7f, 0x9a, 0xa6);
const GRID: Color32 = Color32::from_rgb(0x1c, 0x3a, 0x48);
const RATE: f32 = 48_000.0;

/// The graph's frame in design units.
const GRAPH: (f32, f32, f32, f32) = (57.0, 262.0, 1943.0, 704.0);
/// The gain at the top and bottom of the graph, in dB.
const GRAPH_DB: f32 = 24.0;
/// The level at the bottom of the analyzer, in dB under full scale.
const FLOOR_DB: f32 = -90.0;

/// The columns of the bands: the left edge of the first and the width of each.
const COLUMN_X: f32 = 57.0;
const COLUMN_W: f32 = 235.75;

/// The colour of each band's node and switch.
const BAND_COLOURS: [Color32; BANDS] = [
    Color32::from_rgb(0xe8, 0x6a, 0x6a),
    Color32::from_rgb(0xe8, 0x9e, 0x4a),
    Color32::from_rgb(0xe0, 0xd0, 0x50),
    Color32::from_rgb(0x78, 0xd0, 0x6a),
    Color32::from_rgb(0x4f, 0xd0, 0xc4),
    Color32::from_rgb(0x4f, 0xa8, 0xf2),
    Color32::from_rgb(0x8f, 0x8c, 0xf5),
    Color32::from_rgb(0xc8, 0x7c, 0xe8),
];

/// What the analyzer shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Analyzer {
    #[default]
    Off,
    /// The sound coming into the EQ.
    Pre,
    /// The sound leaving it.
    Post,
}

fn at(o: Pos2, x: f32, y: f32) -> Pos2 {
    o + vec2(x * S, y * S)
}

fn span(o: Pos2, x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
    Rect::from_min_max(at(o, x0, y0), at(o, x1, y1))
}

/// The window's size in points.
pub(crate) fn size() -> egui::Vec2 {
    vec2(DESIGN_W * S, DESIGN_H * S)
}

/// What the window asks of its caller.
pub(crate) struct Outcome {
    pub edited: Insert,
    pub edits: Vec<Edit>,
    pub open: bool,
}

/// A vertical gradient over `rect`.
fn gradient(g: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    g.add(Shape::mesh(mesh));
}

/// The Channel EQ's window for the insert in `slot` of the strip `ti`. `title` is the glass
/// title.
#[allow(clippy::too_many_arguments)]
pub(crate) fn window(
    ctx: &egui::Context,
    insert: &Insert,
    track: &Track,
    ti: usize,
    slot: usize,
    beat: f64,
    title: &str,
    name: &str,
    tap: &mut Tap,
) -> Outcome {
    let id = egui::Id::unique(("channel_eq_window", ti, slot));
    let mut ctl = Ctl::new(insert, track, slot, beat, CYAN);
    let mut open = true;
    let mut analyzer: Analyzer = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    egui::Window::new("channel_eq")
        .id(id)
        .title_bar(false)
        .resizable(false)
        .default_pos(pos2(60.0, 40.0))
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size(), Sense::hover());
            let o = rect.min;
            paint_body(ui, rect, title);
            if header(ui, o, id, &mut ctl.insert, name, &mut open) {
                open = false;
            }
            if analyzer != Analyzer::Off {
                tap.listen(ti, slot);
                ui.ctx().request_repaint();
            }
            analyzer_buttons(ui, o, id, &mut analyzer);
            graph(ui, o, id, &mut ctl, tap, analyzer);
            for band in 0..BANDS {
                column(ui, o, id, &mut ctl, band);
            }
            bottom_row(ui, o, id, &mut ctl);
            footer(ui, o);
        });
    ctx.data_mut(|d| d.insert_temp(id, analyzer));
    Outcome {
        edited: ctl.insert,
        edits: ctl.edits,
        open,
    }
}

/// Analyzer Off, Pre and Post, on the name row.
fn analyzer_buttons(ui: &mut Ui, o: Pos2, id: egui::Id, analyzer: &mut Analyzer) {
    let choices = [
        (Analyzer::Off, crate::i18n::tr("Off")),
        (Analyzer::Pre, "Pre"),
        (Analyzer::Post, "Post"),
    ];
    ui.painter().text(
        at(o, 1140.0, 150.0),
        Align2::RIGHT_CENTER,
        crate::i18n::tr("Analyzer"),
        FontId::proportional(15.0),
        SOFT,
    );
    for (i, (choice, label)) in choices.iter().enumerate() {
        let x = 1160.0 + i as f32 * 130.0;
        let r = span(o, x, 120.0, x + 120.0, 180.0);
        let response = ui.interact(r, id.with(("analyzer", i)), Sense::click());
        let on = *analyzer == *choice;
        button(
            ui.painter(),
            r,
            if on {
                Color32::from_rgb(0x1a, 0x5a, 0x70)
            } else {
                Color32::from_rgb(0x0e, 0x1b, 0x26)
            },
            if on || response.hovered() { CYAN } else { EDGE },
        );
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(14.0),
            TEXT,
        );
        if response.clicked() {
            *analyzer = *choice;
        }
    }
}

/// The level in dB of the sound at each of `n` points from 20 Hz to 20 kHz (equal steps of
/// pitch), from the last samples.
pub(crate) fn spectrum(samples: &[f32], rate: f32, n: usize) -> Vec<f32> {
    const SIZE: usize = 4_096;
    if samples.len() < SIZE || rate <= 0.0 {
        return vec![FLOOR_DB; n];
    }
    let fft = Fft::new(SIZE);
    let mut re: Vec<f32> = samples[samples.len() - SIZE..]
        .iter()
        .enumerate()
        .map(|(i, x)| x * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos()))
        .collect();
    let mut im = vec![0.0; SIZE];
    fft.process(&mut re, &mut im, false);
    let bin_of = |hz: f32| (hz * SIZE as f32 / rate) as usize;
    let step = 1000f32.powf(1.0 / (n.max(2) - 1) as f32);
    (0..n)
        .map(|k| {
            let hz = 20.0 * step.powi(k as i32);
            let lo = bin_of(hz / step.sqrt()).clamp(1, SIZE / 2 - 1);
            let hi = bin_of(hz * step.sqrt()).clamp(lo, SIZE / 2 - 1);
            let peak = (lo..=hi)
                .map(|b| re[b] * re[b] + im[b] * im[b])
                .fold(0.0, f32::max);
            // A full-scale sine reads 0 dB through a Hann window.
            let amplitude = peak.sqrt() * 4.0 / SIZE as f32;
            (20.0 * amplitude.max(1e-6).log10()).max(FLOOR_DB)
        })
        .collect()
}

/// The ground, the glass title bar with its name, and the steel edge.
fn paint_body(ui: &Ui, rect: Rect, title: &str) {
    let g = ui.painter();
    let o = rect.min;
    let round = CornerRadius::same(18);
    g.rect_filled(rect, round, BODY);
    // The glass strip along the top, a lighter band with a bright lower edge.
    let strip = span(o, 15.0, 28.0, 1985.0, 100.0);
    gradient(
        g,
        strip,
        Color32::from_rgb(0x1f, 0x3a, 0x48),
        Color32::from_rgb(0x0c, 0x1c, 0x26),
    );
    // Two diagonal glints across it.
    for (x, w) in [(1380.0, 90.0), (1560.0, 40.0)] {
        g.add(Shape::convex_polygon(
            vec![
                at(o, x, 28.0),
                at(o, x + w, 28.0),
                at(o, x + w - 55.0, 100.0),
                at(o, x - 55.0, 100.0),
            ],
            Color32::from_white_alpha(10),
            Stroke::NONE,
        ));
    }
    g.line_segment(
        [at(o, 15.0, 100.0), at(o, 1985.0, 100.0)],
        Stroke::new(1.4, Color32::from_rgb(0x55, 0x78, 0x88)),
    );
    g.text(
        at(o, 1007.0, 64.0),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(27.0),
        ICE,
    );
    g.line_segment(
        [at(o, 22.0, 215.0), at(o, 1978.0, 215.0)],
        Stroke::new(1.0, Color32::from_rgb(0x14, 0x2c, 0x38)),
    );
    // The steel edge, with a thin cyan line inside it.
    g.rect_stroke(rect, round, Stroke::new(3.0, STEEL), StrokeKind::Inside);
    g.rect_stroke(
        rect.shrink(3.0),
        CornerRadius::same(15),
        Stroke::new(1.0, Color32::from_rgb(0x1d, 0x4a, 0x5c)),
        StrokeKind::Inside,
    );
}

fn button(g: &egui::Painter, r: Rect, fill: Color32, edge: Color32) {
    g.rect_filled(r, CornerRadius::same(8), fill);
    g.rect_stroke(
        r,
        CornerRadius::same(8),
        Stroke::new(1.2, edge),
        StrokeKind::Inside,
    );
}

/// The name row. Returns whether the close button was pressed.
fn header(
    ui: &mut Ui,
    o: Pos2,
    id: egui::Id,
    edited: &mut Insert,
    name: &str,
    _open: &mut bool,
) -> bool {
    let g = ui.painter().clone();
    // The brush icon, an ice-blue bundle of bristles on a short handle.
    let base = at(o, 85.0, 168.0);
    for k in -4..=4 {
        let tip = base + vec2(k as f32 * 5.2, -32.0 + (k as f32).abs() * 2.0);
        g.line_segment(
            [base + vec2(k as f32 * 1.6, 0.0), tip],
            Stroke::new(1.6, CYAN),
        );
    }
    g.rect_filled(
        Rect::from_center_size(base + vec2(0.0, 3.0), vec2(20.0, 6.0)),
        CornerRadius::same(2),
        Color32::from_rgb(0x8c, 0xb8, 0xc8),
    );
    g.line_segment(
        [base + vec2(0.0, -26.0), base + vec2(0.0, -44.0)],
        Stroke::new(1.2, CYAN),
    );
    g.circle_filled(at(o, 127.0, 151.0), 1.4, FAINT);
    g.text(
        at(o, 148.0, 153.0),
        Align2::LEFT_CENTER,
        format!("EQ · {name}"),
        FontId::proportional(21.0),
        TEXT,
    );
    // Bypass and Reset.
    let byp = span(o, 1602.0, 120.0, 1768.0, 180.0);
    let r = ui.interact(byp, id.with("bypass"), Sense::click());
    button(
        &g,
        byp,
        if edited.bypass {
            Color32::from_rgb(0x3a, 0x30, 0x1a)
        } else if r.hovered() {
            Color32::from_rgb(0x14, 0x24, 0x30)
        } else {
            Color32::from_rgb(0x0e, 0x1b, 0x26)
        },
        if edited.bypass {
            Color32::from_rgb(0xe9, 0xc4, 0x6a)
        } else {
            EDGE
        },
    );
    g.text(
        byp.center(),
        Align2::CENTER_CENTER,
        crate::i18n::tr("Bypass"),
        FontId::proportional(18.0),
        TEXT,
    );
    if r.on_hover_text(crate::i18n::tr("Bypass")).clicked() {
        edited.bypass = !edited.bypass;
    }
    let rst = span(o, 1788.0, 120.0, 1940.0, 180.0);
    let r = ui.interact(rst, id.with("reset"), Sense::click());
    gradient(
        &g,
        rst,
        if r.hovered() {
            Color32::from_rgb(0x34, 0xc4, 0xb6)
        } else {
            Color32::from_rgb(0x2a, 0xb4, 0xa8)
        },
        Color32::from_rgb(0x1a, 0x8c, 0x88),
    );
    g.rect_stroke(
        rst,
        CornerRadius::same(8),
        Stroke::new(1.2, Color32::from_rgb(0x7a, 0xe4, 0xdc)),
        StrokeKind::Inside,
    );
    g.text(
        rst.center(),
        Align2::CENTER_CENTER,
        crate::i18n::tr("Reset"),
        FontId::proportional(18.0),
        Color32::from_rgb(0x03, 0x18, 0x1c),
    );
    if r.on_hover_text(crate::i18n::tr("Reset")).clicked() {
        edited.params = edited.kind.defaults();
    }
    // The close button: a glass disc in the title bar's corner.
    let close = Rect::from_center_size(at(o, 1946.0, 66.0), vec2(22.0, 22.0));
    let cr = ui.interact(close, id.with("close"), Sense::click());
    g.circle_filled(
        close.center(),
        11.0,
        if cr.hovered() {
            Color32::from_rgb(0x8a, 0xa0, 0xaa)
        } else {
            Color32::from_rgb(0x5e, 0x74, 0x80)
        },
    );
    let c = close.center();
    for (a, b) in [((-3.5, -3.5), (3.5, 3.5)), ((-3.5, 3.5), (3.5, -3.5))] {
        g.line_segment(
            [c + vec2(a.0, a.1), c + vec2(b.0, b.1)],
            Stroke::new(1.3, Color32::from_rgb(0xdc, 0xe8, 0xee)),
        );
    }
    cr.on_hover_text(crate::i18n::tr("Close")).clicked()
}

/// The hint at the bottom left.
fn footer(ui: &Ui, o: Pos2) {
    let g = ui.painter();
    // A small hand.
    let h = at(o, 78.0, 1172.0);
    let stroke = Stroke::new(1.3, SOFT);
    g.line_segment([h + vec2(-3.0, -7.0), h + vec2(-3.0, 1.0)], stroke);
    g.line_segment([h + vec2(0.0, -4.0), h + vec2(0.0, 1.0)], stroke);
    g.line_segment([h + vec2(3.0, -4.0), h + vec2(3.0, 1.0)], stroke);
    g.line_segment([h + vec2(-3.0, 1.0), h + vec2(-6.0, -1.0)], stroke);
    g.line_segment([h + vec2(-6.0, -1.0), h + vec2(-3.0, 6.0)], stroke);
    g.line_segment([h + vec2(-3.0, 6.0), h + vec2(4.0, 6.0)], stroke);
    g.line_segment([h + vec2(4.0, 6.0), h + vec2(6.0, -2.0)], stroke);
    g.text(
        at(o, 113.0, 1172.0),
        Align2::LEFT_CENTER,
        "Drag a value or a node to adjust · Double-click to reset",
        FontId::proportional(13.0),
        SOFT,
    );
}

/// Where a band's node sits: its frequency, and its gain (the pass filters sit on the zero).
fn node_of(ctl: &Ctl, band: usize) -> (f32, f32) {
    let hz = ctl.value(index(band, FREQ));
    let db = match KINDS[band] {
        BandKind::HighPass | BandKind::LowPass => 0.0,
        _ => ctl.value(index(band, GAIN)),
    };
    (hz, db)
}

fn x_of(rect: Rect, hz: f32) -> f32 {
    rect.left() + (hz / 20.0).log10() / 3.0 * rect.width()
}

fn y_of(rect: Rect, db: f32) -> f32 {
    rect.center().y - db.clamp(-GRAPH_DB, GRAPH_DB) / GRAPH_DB * rect.height() / 2.0
}

/// The analyzer, the response and a node for each band that is on; a node drags along for its
/// frequency and up and down for its gain, and the wheel turns its Q.
fn graph(ui: &mut Ui, o: Pos2, id: egui::Id, ctl: &mut Ctl, tap: &Tap, analyzer: Analyzer) {
    let rect = span(o, GRAPH.0, GRAPH.1, GRAPH.2, GRAPH.3);
    let params = ctl.insert.kind.clamp_params(ctl.insert.params);
    let shown: Vec<f32> = (0..ctl.insert.kind.params().len())
        .map(|i| ctl.value(i))
        .collect();
    {
        let g = ui.painter();
        gradient(
            g,
            rect,
            Color32::from_rgb(0x0b, 0x1c, 0x26),
            Color32::from_rgb(0x07, 0x14, 0x1c),
        );
        let g = g.with_clip_rect(rect);
        for hz in [
            50.0, 100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0,
        ] {
            let x = x_of(rect, hz);
            g.line_segment(
                [pos2(x, rect.top()), pos2(x, rect.bottom())],
                Stroke::new(1.0, GRID),
            );
        }
        for db in [-12.0, 0.0, 12.0] {
            let y = y_of(rect, db);
            g.line_segment(
                [pos2(rect.left(), y), pos2(rect.right(), y)],
                Stroke::new(1.0, GRID),
            );
        }
        if analyzer != Analyzer::Off {
            let source = if analyzer == Analyzer::Pre {
                tap.input()
            } else {
                tap.other()
            };
            let samples: Vec<f32> = source.iter().copied().collect();
            let levels = spectrum(&samples, tap.rate(), 240);
            let points: Vec<Pos2> = levels
                .iter()
                .enumerate()
                .map(|(i, db)| {
                    let x = rect.left() + rect.width() * i as f32 / 239.0;
                    let y = rect.bottom() - (db - FLOOR_DB) / -FLOOR_DB * rect.height();
                    pos2(x, y)
                })
                .collect();
            for p in &points {
                g.line_segment(
                    [pos2(p.x, rect.bottom()), *p],
                    Stroke::new(2.5, Color32::from_rgba_unmultiplied(0x4f, 0xd0, 0xf2, 40)),
                );
            }
            g.add(Shape::line(
                points,
                Stroke::new(1.0, Color32::from_rgb(0x2a, 0x90, 0xb0)),
            ));
        }
        let freqs: Vec<f32> = (0..=200)
            .map(|i| 20.0 * 1000f32.powf(i as f32 / 200.0))
            .collect();
        let pts: Vec<Pos2> = freqs
            .iter()
            .map(|f| {
                let db = prowave_fx::channel_eq::response_db(&shown, *f, RATE);
                pos2(x_of(rect, *f), y_of(rect, db))
            })
            .collect();
        for (w, a) in [(9.0, 22), (5.0, 50)] {
            g.add(Shape::line(
                pts.clone(),
                Stroke::new(w, Color32::from_rgba_unmultiplied(0x4f, 0xd0, 0xf2, a)),
            ));
        }
        g.add(Shape::line(
            pts,
            Stroke::new(2.6, Color32::from_rgb(0x6c, 0xd8, 0xf6)),
        ));
    }
    let lit: Vec<usize> = (0..BANDS)
        .filter(|b| ctl.value(index(*b, ON)) >= 0.5)
        .collect();
    for band in lit {
        let (hz, db) = node_of(ctl, band);
        let c = pos2(x_of(rect, hz), y_of(rect, db));
        let hit = Rect::from_center_size(c, vec2(26.0, 26.0));
        let r = ui.interact(hit, id.with(("node", band)), Sense::drag());
        let has_gain = !matches!(KINDS[band], BandKind::HighPass | BandKind::LowPass);
        let (fp, gp, qp) = (index(band, FREQ), index(band, GAIN), index(band, Q));
        if ctl.free(fp) {
            if let Some(p) = r.interact_pointer_pos().filter(|_| r.dragged()) {
                let hz = 20.0 * 10f32.powf((p.x - rect.left()) / rect.width() * 3.0);
                ctl.set(fp, hz, false);
                if has_gain && ctl.free(gp) {
                    let db = (rect.center().y - p.y) / (rect.height() / 2.0) * GRAPH_DB;
                    ctl.set(gp, db, false);
                }
            }
            if r.drag_stopped() {
                ctl.set(fp, params[fp], true);
                if has_gain {
                    ctl.set(gp, params[gp], true);
                }
            }
        }
        if r.hovered() && ctl.free(qp) {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel != 0.0 {
                let info = ctl.info(qp);
                let norm = info.to_norm(ctl.value(qp)) + wheel.signum() * 0.02;
                ctl.set(qp, info.from_norm(norm), true);
            }
        }
        let lit = r.hovered() || r.dragged();
        let g = ui.painter();
        g.circle_filled(c, 9.0, Color32::from_rgb(0x07, 0x18, 0x22));
        g.circle_stroke(
            c,
            9.0,
            Stroke::new(if lit { 3.0 } else { 2.0 }, BAND_COLOURS[band]),
        );
        g.text(
            c,
            Align2::CENTER_CENTER,
            format!("{}", band + 1),
            FontId::proportional(10.0),
            ICE,
        );
    }
    let g = ui.painter();
    for (x, align, label) in [
        (78.0, Align2::LEFT_CENTER, "20 Hz"),
        (1922.0, Align2::RIGHT_CENTER, "20 kHz"),
    ] {
        g.text(at(o, x, 290.0), align, label, FontId::monospace(13.0), SOFT);
    }
    g.text(
        at(o, 1922.0, 680.0),
        Align2::RIGHT_CENTER,
        "±24 dB",
        FontId::monospace(13.0),
        SOFT,
    );
    g.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.4, Color32::from_rgb(0x2a, 0x78, 0x92)),
        StrokeKind::Inside,
    );
    g.rect_stroke(
        rect.shrink(2.0),
        CornerRadius::same(8),
        Stroke::new(1.0, WELL),
        StrokeKind::Inside,
    );
}

/// The wording of a band's value.
fn value_of(ctl: &Ctl, param: usize, v: f32) -> String {
    let info = ctl.info(param);
    if info.unit == "Hz" {
        return if v >= 1_000.0 {
            format!("{:.2} kHz", v / 1_000.0)
        } else {
            format!("{v:.0} Hz")
        };
    }
    if info.unit == "dB" {
        return format!("{v:+.1} dB");
    }
    crate::fxp_common::value_text(ctl.insert.kind, info, v).unwrap_or_else(|| format!("{v:.2}"))
}

/// A value box: drag it up and down (Shift for fine steps), turn the wheel over it, or
/// double-click it for the default.
fn field(ui: &mut Ui, id: egui::Id, rect: Rect, ctl: &mut Ctl, param: usize) {
    let info = ctl.info(param);
    let free = ctl.free(param);
    let mut value = ctl.value(param);
    let response = ui.interact(rect, id, Sense::click_and_drag());
    if free {
        let raw_id = id.with("raw");
        if response.drag_started() {
            ui.data_mut(|d| d.insert_temp(raw_id, info.to_norm(value)));
        }
        if response.dragged() {
            let fine = ui.input(|i| i.modifiers.shift);
            let per_point = if fine { 0.0012 } else { 0.006 };
            let raw = ui
                .data(|d| d.get_temp::<f32>(raw_id))
                .unwrap_or_else(|| info.to_norm(value));
            let raw = (raw - response.drag_delta().y * per_point).clamp(0.0, 1.0);
            ui.data_mut(|d| d.insert_temp(raw_id, raw));
            value = info.from_norm(raw);
            ctl.set(param, value, false);
        } else if response.drag_stopped() {
            ctl.set(param, value, true);
        } else if response.double_clicked() {
            value = info.default;
            ctl.set(param, value, true);
        } else if response.hovered() {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel != 0.0 {
                value = info.from_norm(info.to_norm(value) + wheel.signum() * 0.01);
                ctl.set(param, value, true);
            }
        }
    }
    let g = ui.painter();
    button(
        g,
        rect,
        Color32::from_rgb(0x0a, 0x18, 0x22),
        if response.hovered() { CYAN } else { EDGE },
    );
    g.text(
        rect.center(),
        Align2::CENTER_CENTER,
        value_of(ctl, param, value),
        FontId::monospace(14.0),
        if free { ICE } else { FAINT },
    );
}

/// One band's column: its switch, frequency, gain (or slope) and Q.
fn column(ui: &mut Ui, o: Pos2, id: egui::Id, ctl: &mut Ctl, band: usize) {
    let x = COLUMN_X + band as f32 * COLUMN_W;
    let id = id.with(("band", band));
    let names = [
        "Low Cut",
        "Low Shelf",
        "Peak 1",
        "Peak 2",
        "Peak 3",
        "Peak 4",
        "High Shelf",
        "High Cut",
    ];
    let on_param = index(band, ON);
    let on = ctl.value(on_param) >= 0.5;
    let switch = span(o, x + 6.0, 730.0, x + COLUMN_W - 6.0, 790.0);
    let response = ui.interact(switch, id.with("on"), Sense::click());
    let colour = BAND_COLOURS[band];
    button(
        ui.painter(),
        switch,
        if on {
            colour.gamma_multiply(0.35)
        } else {
            Color32::from_rgb(0x0e, 0x1b, 0x26)
        },
        if on || response.hovered() {
            colour
        } else {
            EDGE
        },
    );
    ui.painter().text(
        switch.center(),
        Align2::CENTER_CENTER,
        format!("{} {}", band + 1, names[band]),
        FontId::proportional(12.5),
        if on { TEXT } else { FAINT },
    );
    if response.clicked() && ctl.free(on_param) {
        ctl.set(on_param, if on { 0.0 } else { 1.0 }, true);
    }
    for (row, offset) in [(0.0, FREQ), (1.0, GAIN), (2.0, Q)] {
        let y = 806.0 + row * 72.0;
        let r = span(o, x + 14.0, y, x + COLUMN_W - 14.0, y + 56.0);
        field(ui, id.with(offset), r, ctl, index(band, offset));
    }
}

/// The output gain, the Gain-Q couple and the processing mode.
fn bottom_row(ui: &mut Ui, o: Pos2, id: egui::Id, ctl: &mut Ctl) {
    for (label, param, x) in [
        ("Output Gain", OUTPUT, 640.0),
        ("Gain-Q Couple", COUPLE, 1010.0),
        ("Processing", PROCESSING, 1380.0),
    ] {
        ui.painter().text(
            at(o, x + 130.0, 1052.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(13.0),
            SOFT,
        );
        let r = span(o, x, 1076.0, x + 260.0, 1138.0);
        if param == OUTPUT {
            field(ui, id.with("output"), r, ctl, param);
            continue;
        }
        let info = ctl.info(param);
        let value = ctl.value(param);
        let response = ui.interact(r, id.with(("list", param)), Sense::click());
        button(
            ui.painter(),
            r,
            Color32::from_rgb(0x0a, 0x18, 0x22),
            if response.hovered() { CYAN } else { EDGE },
        );
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            value_of(ctl, param, value),
            FontId::monospace(14.0),
            ICE,
        );
        if response.clicked() && ctl.free(param) {
            let next = if value + 1.0 > info.max {
                info.min
            } else {
                value + 1.0
            };
            ctl.set(param, next.round(), true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_analyzer_finds_a_tone() {
        let samples: Vec<f32> = (0..8_192)
            .map(|i| (std::f32::consts::TAU * 1_000.0 * i as f32 / 48_000.0).sin())
            .collect();
        let levels = spectrum(&samples, 48_000.0, 240);
        let loudest = (0..240)
            .max_by(|a, b| levels[*a].total_cmp(&levels[*b]))
            .unwrap();
        let hz = 20.0 * 1000f32.powf(loudest as f32 / 239.0);
        assert!((hz / 1_000.0).log2().abs() < 0.15, "{hz}");
        assert!(levels[loudest].abs() < 1.5, "{}", levels[loudest]);
        assert!(spectrum(&[], 48_000.0, 10).iter().all(|v| *v == FLOOR_DB));
    }

    #[test]
    fn a_band_switch_turns_its_band_off() {
        let track = Track::new("t", crate::model::TrackKind::Audio);
        let mut insert = Insert::new(prowave_engine::FxKind::ChannelEq);
        let mut tap = Tap::default();
        let on = index(3, ON);
        assert!(insert.params[on] >= 0.5);
        let mut h = crate::ui_test::Harness::new(1_100.0, 800.0);
        // Where the fourth band's switch is, seen from the screen.
        let mut origin = Pos2::ZERO;
        for click in [false, false, true] {
            let mut run = |ui: &mut Ui| {
                let out = window(
                    ui.ctx(),
                    &insert,
                    &track,
                    0,
                    0,
                    0.0,
                    "t",
                    "Channel EQ",
                    &mut tap,
                );
                insert = out.edited;
                for e in out.edits {
                    insert.params[e.param] = e.value;
                }
            };
            if click {
                let x = COLUMN_X + 3.5 * COLUMN_W;
                h.click(at(origin, x, 760.0), &mut run);
            } else {
                h.settle(&mut run);
                let id = egui::Id::unique(("channel_eq_window", 0usize, 0usize));
                origin = h
                    .ctx
                    .memory(|m| m.area_rect(id))
                    .map_or(Pos2::ZERO, |r| r.min);
            }
        }
        assert!(insert.params[on] < 0.5);
        assert!(insert.params[index(2, ON)] >= 0.5, "only that one");
    }
}

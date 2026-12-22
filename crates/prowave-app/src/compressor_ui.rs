//! The Compressor's own window (Logic: Compressor): a gold title on graphite, the effect's name
//! with Bypass and Reset, the transfer curve (what comes out for what goes in, with the
//! threshold marked and the unity line faint) next to a meter of the gain reduction, and the
//! five knobs (Threshold, Ratio, Attack, Release, Make-up), then the model (Platinum Digital,
//! Studio and Vintage VCA and FET, Vintage Opto) with the settings that go with it.
//!
//! Everything is laid out on the 1296 x 800 grid of the design and scaled to the window. Every
//! knob is automatable like the other effect windows' (its lane's value shows while one plays),
//! turns by dragging up and down (Shift for fine steps) or with the mouse wheel, and goes back to
//! its default with a double-click.

use crate::fx_ui::Edit;
use crate::fxp_common::Ctl;
use crate::model::{AutoTarget, Insert, Track};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui,
};
use prowave_engine::{FxKind, ParamInfo};
use prowave_fx::compressor::{auto_gain_db, idx, knee_db, reduction_for, MODELS};

/// Points per design unit: the window is about 1000 points wide.
const S: f32 = 0.77;
const DESIGN_W: f32 = 1296.0;
const DESIGN_H: f32 = 1090.0;

const GOLD: Color32 = Color32::from_rgb(0xf0, 0xb8, 0x4a);
const GOLD_TITLE: Color32 = Color32::from_rgb(0xe6, 0xc2, 0x84);
const GOLD_DIM: Color32 = Color32::from_rgb(0x8a, 0x6a, 0x30);
const TEXT: Color32 = Color32::from_rgb(0xec, 0xec, 0xee);
const SOFT: Color32 = Color32::from_rgb(0xb4, 0xb4, 0xb8);
const FAINT: Color32 = Color32::from_rgb(0x74, 0x74, 0x7a);
const POINTER: Color32 = Color32::from_rgb(0x3a, 0x9c, 0xff);
const EDGE: Color32 = Color32::from_rgb(0x72, 0x6e, 0x6a);

/// The knobs: the parameter, its label and its centre.
const KNOBS: [(usize, &str, f32); 5] = [
    (0, "Threshold", 170.0),
    (1, "Ratio", 385.0),
    (2, "Attack", 598.0),
    (3, "Release", 815.0),
    (4, "Make-up", 1030.0),
];
const KNOB_Y: f32 = 622.0;

/// The plot of the curve, in design units.
const PLOT: (f32, f32, f32, f32) = (85.0, 220.0, 1123.0, 489.0);
const SPAN_DB: f32 = 60.0;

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

/// A vertical gradient over `rect` (square: keep it away from rounded corners).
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

/// The Compressor's window for the insert in `slot` of `track`; `reduction` is the gain
/// reduction now, in dB.
#[allow(clippy::too_many_arguments)]
pub(crate) fn window(
    ctx: &egui::Context,
    insert: &Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    id: egui::Id,
    title: &str,
    name: &str,
    reduction: f32,
) -> Outcome {
    let mut edited = *insert;
    let mut edits: Vec<Edit> = Vec::new();
    let mut open = true;
    egui::Window::new("compressor")
        .id(id)
        .title_bar(false)
        .resizable(false)
        .default_pos(pos2(60.0, 90.0))
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size(), Sense::hover());
            let o = rect.min;
            paint_body(ui, rect, title);
            if header(ui, o, id, &mut edited, name) {
                open = false;
            }
            let params = edited.kind.clamp_params(edited.params);
            graph(ui, o, &params, reduction);
            for (i, (param, label, x)) in KNOBS.iter().enumerate() {
                let info = &FxKind::Compressor.params()[*param];
                let target = AutoTarget::Fx {
                    slot: slot as u8,
                    param: *param as u8,
                };
                let played = track.auto.played(target, beat);
                let value = played.map(|n| info.from_norm(n)).unwrap_or(params[*param]);
                let locked = played.is_some() || !crate::automation::editable(track, target);
                let automated = !track.auto.lane(target).is_empty();
                if let Some((value, ended)) = knob_widget(
                    ui,
                    id.with(("knob", i)),
                    at(o, *x, KNOB_Y),
                    label,
                    info,
                    value,
                    locked,
                    automated,
                ) {
                    edits.push(Edit {
                        param: *param,
                        value,
                        ended,
                    });
                }
            }
            extra_controls(ui, o, id, track, slot, beat, &mut edited, &mut edits);
            ui.painter().text(
                at(o, 67.0, 1030.0),
                Align2::LEFT_CENTER,
                "Drag a knob to adjust · double-click to reset",
                FontId::proportional(15.0),
                FAINT,
            );
        });
    Outcome {
        edited,
        edits,
        open,
    }
}

/// The second row of settings: the model, the knee, mix, side-chain filter and limiter
/// threshold, and the lists (auto gain, detector, distortion, side chain) and the limiter.
#[allow(clippy::too_many_arguments)]
fn extra_controls(
    ui: &mut Ui,
    o: Pos2,
    id: egui::Id,
    track: &Track,
    slot: usize,
    beat: f64,
    edited: &mut Insert,
    edits: &mut Vec<Edit>,
) {
    let mut ctl = Ctl::new(edited, track, slot, beat, GOLD);
    let model = ctl.value(idx::MODEL).round().max(0.0) as usize;
    for (i, name) in MODELS.iter().enumerate() {
        let x = 60.0 + i as f32 * 196.0;
        let r = span(o, x, 722.0, x + 186.0, 778.0);
        let response = ui.interact(r, id.with(("model", i)), Sense::click());
        let on = i == model.min(MODELS.len() - 1);
        button(
            ui.painter(),
            r,
            if on {
                Color32::from_rgb(0x5a, 0x48, 0x20)
            } else {
                Color32::from_rgb(0x24, 0x24, 0x24)
            },
            if on || response.hovered() {
                GOLD
            } else {
                Color32::from_rgb(0x68, 0x66, 0x62)
            },
        );
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            *name,
            FontId::proportional(13.0),
            TEXT,
        );
        if response.clicked() && !on && ctl.free(idx::MODEL) {
            ctl.set(idx::MODEL, i as f32, true);
        }
    }
    let knobs = [
        (idx::KNEE, "Knee", 170.0),
        (idx::MIX, "Mix", 385.0),
        (idx::SIDE_FILTER, "Side Chain Filter", 598.0),
        (idx::LIMITER_THRESHOLD, "Limiter Threshold", 815.0),
    ];
    for (param, label, x) in knobs {
        let info = &FxKind::Compressor.params()[param];
        let target = AutoTarget::Fx {
            slot: slot as u8,
            param: param as u8,
        };
        let automated = !track.auto.lane(target).is_empty();
        if let Some((value, ended)) = knob_widget(
            ui,
            id.with(("knob", param)),
            at(o, x, 892.0),
            label,
            info,
            ctl.value(param),
            !ctl.free(param),
            automated,
        ) {
            ctl.set(param, value, ended);
        }
    }
    let area = span(o, 930.0, 808.0, 1236.0, 1010.0);
    let mut side = ui.new_child(egui::UiBuilder::new().max_rect(area));
    side.visuals_mut().override_text_color = Some(SOFT);
    side.spacing_mut().item_spacing.y = 4.0;
    ctl.toggle(&mut side, idx::LIMITER);
    for (param, label) in [
        (idx::AUTO_GAIN, crate::i18n::tr("Auto Gain")),
        (idx::DETECTOR, crate::i18n::tr("Detector")),
        (idx::DISTORTION, crate::i18n::tr("Distortion")),
        (idx::SIDE_CHAIN, crate::i18n::tr("Side Chain")),
    ] {
        side.horizontal(|ui| {
            ui.label(label);
            ctl.choice(ui, param);
        });
    }
    edits.append(&mut ctl.edits);
}

/// The ground, the title bar and the carbon band under the name row. Only rounded fills touch
/// the corners.
fn paint_body(ui: &Ui, rect: Rect, title: &str) {
    let g = ui.painter();
    let o = rect.min;
    let frame = span(o, 28.0, 28.0, 1266.0, 1065.0);
    let round = CornerRadius::same(14);
    g.rect_filled(frame, round, Color32::from_rgb(0x12, 0x12, 0x14));
    let bar = span(o, 28.0, 28.0, 1266.0, 88.0);
    g.rect_filled(
        bar,
        CornerRadius {
            nw: 14,
            ne: 14,
            sw: 0,
            se: 0,
        },
        Color32::from_rgb(0x34, 0x32, 0x30),
    );
    gradient(
        g,
        span(o, 28.0, 52.0, 1266.0, 88.0),
        Color32::from_rgb(0x34, 0x32, 0x30),
        Color32::from_rgb(0x12, 0x12, 0x12),
    );
    g.line_segment(
        [at(o, 31.0, 88.0), at(o, 1263.0, 88.0)],
        Stroke::new(1.2, Color32::from_rgb(0x58, 0x54, 0x50)),
    );
    g.text(
        at(o, 648.0, 59.0),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(31.0),
        GOLD_TITLE,
    );
    // The carbon band: fine diagonal weave.
    let band = span(o, 31.0, 162.0, 1263.0, 196.0);
    g.rect_filled(
        band,
        CornerRadius::ZERO,
        Color32::from_rgb(0x12, 0x12, 0x13),
    );
    let weave = g.with_clip_rect(band);
    let mut x = 31.0 - 40.0;
    while x < 1263.0 {
        weave.line_segment(
            [at(o, x, 196.0), at(o, x + 34.0, 162.0)],
            Stroke::new(1.4, Color32::from_rgb(0x4c, 0x4a, 0x48)),
        );
        x += 4.0;
    }
    for y in [160.0, 197.0] {
        g.line_segment(
            [at(o, 31.0, y), at(o, 1263.0, y)],
            Stroke::new(1.0, Color32::from_rgb(0x3a, 0x38, 0x36)),
        );
    }
    g.rect_stroke(frame, round, Stroke::new(3.2, EDGE), StrokeKind::Inside);
}

fn button(g: &egui::Painter, r: Rect, fill: Color32, edge: Color32) {
    g.rect_filled(r, CornerRadius::same(7), fill);
    g.rect_stroke(
        r,
        CornerRadius::same(7),
        Stroke::new(1.4, edge),
        StrokeKind::Inside,
    );
}

/// The name row. Returns whether the close button was pressed.
fn header(ui: &mut Ui, o: Pos2, id: egui::Id, edited: &mut Insert, name: &str) -> bool {
    let g = ui.painter().clone();
    g.text(
        at(o, 70.0, 123.0),
        Align2::LEFT_CENTER,
        "Dynamics",
        FontId::proportional(16.0),
        GOLD,
    );
    g.circle_filled(at(o, 172.0, 125.0), 1.0, FAINT);
    g.text(
        at(o, 192.0, 123.0),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(22.0),
        TEXT,
    );
    let byp = span(o, 1006.0, 104.0, 1113.0, 144.0);
    let r = ui.interact(byp, id.with("bypass"), Sense::click());
    button(
        &g,
        byp,
        if edited.bypass {
            Color32::from_rgb(0x5a, 0x48, 0x20)
        } else if r.hovered() {
            Color32::from_rgb(0x30, 0x2f, 0x2e)
        } else {
            Color32::from_rgb(0x24, 0x24, 0x24)
        },
        if r.hovered() {
            SOFT
        } else {
            Color32::from_rgb(0x68, 0x66, 0x62)
        },
    );
    g.text(
        byp.center(),
        Align2::CENTER_CENTER,
        crate::i18n::tr("Bypass"),
        FontId::proportional(16.0),
        SOFT,
    );
    if r.on_hover_text(crate::i18n::tr("Bypass")).clicked() {
        edited.bypass = !edited.bypass;
    }
    let rst = span(o, 1130.0, 104.0, 1228.0, 144.0);
    let r = ui.interact(rst, id.with("reset"), Sense::click());
    button(
        &g,
        rst,
        if r.hovered() {
            Color32::from_rgb(0x3c, 0x3a, 0x38)
        } else {
            Color32::from_rgb(0x30, 0x2e, 0x2c)
        },
        if r.hovered() {
            SOFT
        } else {
            Color32::from_rgb(0x68, 0x66, 0x62)
        },
    );
    g.text(
        rst.center(),
        Align2::CENTER_CENTER,
        crate::i18n::tr("Reset"),
        FontId::proportional(16.0),
        TEXT,
    );
    if r.on_hover_text(crate::i18n::tr("Reset")).clicked() {
        edited.params = edited.kind.defaults();
    }
    let close = Rect::from_center_size(at(o, 1235.0, 57.0), vec2(22.0, 22.0));
    let cr = ui.interact(close, id.with("close"), Sense::click());
    let tint = if cr.hovered() {
        Color32::WHITE
    } else {
        Color32::from_rgb(0xdc, 0xdc, 0xe0)
    };
    let c = close.center();
    for (a, b) in [((-7.0, -7.0), (7.0, 7.0)), ((-7.0, 7.0), (7.0, -7.0))] {
        g.line_segment(
            [c + vec2(a.0, a.1), c + vec2(b.0, b.1)],
            Stroke::new(1.5, tint),
        );
    }
    cr.on_hover_text(crate::i18n::tr("Close")).clicked()
}

/// The transfer curve with the threshold marked, and the gain-reduction meter.
fn graph(ui: &Ui, o: Pos2, params: &[f32; prowave_engine::MAX_FX_PARAMS], reduction: f32) {
    let g = ui.painter();
    let panel = span(o, 60.0, 196.0, 1236.0, 518.0);
    g.rect_filled(
        panel,
        CornerRadius::same(10),
        Color32::from_rgb(0x15, 0x15, 0x17),
    );
    // Two soft beams of light from the top, as the design has.
    for (x0, x1, shift) in [(90.0, 330.0, -20.0), (1010.0, 1225.0, 20.0)] {
        g.add(Shape::convex_polygon(
            vec![
                at(o, x0, 200.0),
                at(o, x1, 200.0),
                at(o, x1 + shift, 500.0),
                at(o, x0 + shift, 500.0),
            ],
            Color32::from_white_alpha(7),
            Stroke::NONE,
        ));
    }
    g.rect_stroke(
        panel,
        CornerRadius::same(10),
        Stroke::new(1.2, Color32::from_rgb(0x38, 0x36, 0x34)),
        StrokeKind::Inside,
    );
    let plot = span(o, PLOT.0, PLOT.1, PLOT.2, PLOT.3);
    let grid = Color32::from_rgb(0x3a, 0x34, 0x2a);
    for k in 0..=4 {
        let t = k as f32 / 4.0;
        let x = plot.left() + plot.width() * t;
        let y = plot.top() + plot.height() * t;
        g.line_segment(
            [pos2(x, plot.top()), pos2(x, plot.bottom())],
            Stroke::new(1.0, grid),
        );
        g.line_segment(
            [pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(1.0, grid),
        );
    }
    // Unity, faint.
    g.line_segment(
        [plot.left_bottom(), plot.right_top()],
        Stroke::new(1.0, Color32::from_rgb(0x74, 0x64, 0x48)),
    );
    let db_x = |x: f32| plot.left() + ((x.clamp(-SPAN_DB, 0.0) + SPAN_DB) / SPAN_DB) * plot.width();
    let db_y =
        |y: f32| plot.bottom() - ((y.clamp(-SPAN_DB, 0.0) + SPAN_DB) / SPAN_DB) * plot.height();
    let (threshold, ratio) = (params[idx::THRESHOLD], params[idx::RATIO].max(1.0));
    let knee = knee_db(params);
    let makeup = params[idx::MAKE_UP] + auto_gain_db(params);
    // The threshold line, with its value.
    let tx = db_x(threshold);
    g.line_segment(
        [pos2(tx, plot.top()), pos2(tx, plot.bottom())],
        Stroke::new(1.0, GOLD_DIM),
    );
    g.text(
        pos2(tx + 7.0, plot.top() + 16.0),
        Align2::LEFT_CENTER,
        format!("{threshold:.0} dB"),
        FontId::monospace(15.0),
        GOLD,
    );
    let curve: Vec<Pos2> = (0..=120)
        .map(|i| {
            let x = -SPAN_DB + SPAN_DB * i as f32 / 120.0;
            let y = x - reduction_for(x, threshold, ratio, knee);
            pos2(db_x(x), db_y(y + makeup))
        })
        .collect();
    for (w, a) in [(8.0, 22), (4.5, 50)] {
        g.add(Shape::line(
            curve.clone(),
            Stroke::new(w, Color32::from_rgba_unmultiplied(0xf0, 0xb8, 0x4a, a)),
        ));
    }
    g.add(Shape::line(
        curve,
        Stroke::new(2.6, Color32::from_rgb(0xf6, 0xc0, 0x58)),
    ));
    g.text(
        at(o, 95.0, 493.0),
        Align2::LEFT_CENTER,
        format!("Gain Reduction: {reduction:.1} dB"),
        FontId::monospace(15.0),
        GOLD,
    );
    // The meter: fills from the top as the gain is pulled down.
    let meter = span(o, 1164.0, 220.0, 1198.0, 489.0);
    g.rect_filled(
        meter,
        CornerRadius::same(4),
        Color32::from_rgb(0x08, 0x08, 0x09),
    );
    g.rect_stroke(
        meter,
        CornerRadius::same(4),
        Stroke::new(1.0, Color32::from_rgb(0x22, 0x22, 0x24)),
        StrokeKind::Inside,
    );
    let amount = reduction.clamp(0.0, 24.0) / 24.0;
    if amount > 0.0 {
        let fill = Rect::from_min_max(
            meter.min + vec2(2.0, 2.0),
            pos2(
                meter.max.x - 2.0,
                meter.min.y + 2.0 + (meter.height() - 4.0) * amount,
            ),
        );
        g.rect_filled(fill, CornerRadius::same(3), GOLD);
    }
}

/// One knob with its label above and its value below. Returns the new value and whether the
/// gesture ended.
#[allow(clippy::too_many_arguments)]
fn knob_widget(
    ui: &mut Ui,
    id: egui::Id,
    c: Pos2,
    label: &str,
    info: &ParamInfo,
    value: f32,
    locked: bool,
    automated: bool,
) -> Option<(f32, bool)> {
    let hit = Rect::from_center_size(c, vec2(90.0, 90.0));
    let response = ui.interact(hit, id, Sense::click_and_drag());
    let mut change = None;
    if !locked {
        let norm = info.to_norm(value);
        let raw_id = id.with("raw");
        if response.drag_started() {
            ui.data_mut(|d| d.insert_temp(raw_id, norm));
        }
        if response.dragged() {
            let fine = ui.input(|i| i.modifiers.shift);
            let per_point = if fine { 0.0012 } else { 0.006 };
            let raw = ui.data(|d| d.get_temp::<f32>(raw_id)).unwrap_or(norm);
            let raw = (raw - response.drag_delta().y * per_point).clamp(0.0, 1.0);
            ui.data_mut(|d| d.insert_temp(raw_id, raw));
            change = Some((info.from_norm(raw), false));
        } else if response.drag_stopped() {
            change = Some((value, true));
        } else if response.double_clicked() {
            change = Some((info.default, true));
        } else if response.hovered() {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel != 0.0 {
                let v =
                    info.from_norm((info.to_norm(value) + wheel.signum() * 0.01).clamp(0.0, 1.0));
                change = Some((v, true));
            }
        }
    }
    let shown = change.map_or(value, |(v, _)| v);
    let g = ui.painter();
    g.text(
        c + vec2(0.0, -53.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(15.0),
        if locked { FAINT } else { SOFT },
    );
    paint_knob(
        g,
        c,
        info.to_norm(shown),
        response.hovered() || response.dragged(),
        locked,
    );
    if automated {
        g.circle_filled(
            c + vec2(-44.0, -40.0),
            2.6,
            Color32::from_rgb(0xf5, 0xd0, 0x5e),
        );
    }
    g.text(
        c + vec2(0.0, 54.0),
        Align2::CENTER_CENTER,
        crate::fx_ui::param_text(FxKind::Compressor, info, shown).replace(" :1", " : 1"),
        FontId::monospace(17.0),
        if locked { FAINT } else { TEXT },
    );
    change
}

/// A graphite knob with a chrome bezel and a blue pointer, inside a gold ring that fills as it
/// turns up, with a small mark at each end of its sweep.
fn paint_knob(g: &egui::Painter, c: Pos2, norm: f32, lit: bool, locked: bool) {
    let dim = |col: Color32| if locked { col.gamma_multiply(0.5) } else { col };
    let r_face = 36.0;
    let r_ring = 43.0;
    g.circle_filled(
        c + vec2(0.0, 4.0),
        r_ring + 5.0,
        Color32::from_black_alpha(150),
    );
    let from = -225f32.to_radians();
    let sweep = 270f32.to_radians();
    let to = from + sweep * norm.clamp(0.0, 1.0);
    let arc = |a: f32, b: f32, w: f32, col: Color32| {
        let n = 64;
        let pts: Vec<Pos2> = (0..=n)
            .map(|k| {
                let t = a + (b - a) * k as f32 / n as f32;
                c + vec2(t.cos(), t.sin()) * r_ring
            })
            .collect();
        g.add(Shape::line(pts, Stroke::new(w, col)));
    };
    arc(
        from,
        from + sweep,
        2.0,
        dim(Color32::from_rgb(0x2a, 0x26, 0x20)),
    );
    for a in [from, from + sweep] {
        let d = vec2(a.cos(), a.sin());
        g.line_segment(
            [c + d * (r_ring + 9.0), c + d * (r_ring + 15.0)],
            Stroke::new(1.4, dim(Color32::from_rgb(0xc8, 0xc4, 0xbc))),
        );
    }
    if norm > 0.002 {
        arc(from, to, 9.0, dim(GOLD).gamma_multiply(0.18));
        arc(from, to, 4.2, dim(Color32::from_rgb(0xd8, 0xa0, 0x40)));
    }
    // The face: a dark rim, a chrome bezel lit from the top left, dark metal finely brushed.
    g.circle_filled(c, r_face + 3.5, Color32::from_rgb(0x08, 0x08, 0x09));
    for k in 0..10 {
        let t = k as f32 / 9.0;
        let col = Color32::from_rgb(0x58, 0x56, 0x54)
            .lerp_to_gamma(Color32::from_rgb(0xc0, 0xbe, 0xb8), 1.0 - t);
        g.circle_stroke(
            c + vec2(-0.6, -0.8) * (1.0 - t),
            r_face + 1.0 - t * 1.6,
            Stroke::new(1.0, dim(col)),
        );
    }
    let steps = 14;
    for k in 0..steps {
        let t = k as f32 / (steps - 1) as f32;
        let col = Color32::from_rgb(0x1a, 0x1a, 0x1c)
            .lerp_to_gamma(Color32::from_rgb(0x4e, 0x4e, 0x52), t);
        g.circle_filled(
            c + vec2(-1.0, -1.5) * t * 7.0,
            (r_face - 3.0) * (1.0 - t * 0.7),
            dim(col),
        );
    }
    for k in 0..48 {
        let a = k as f32 * std::f32::consts::TAU / 48.0;
        g.line_segment(
            [
                c + vec2(a.cos(), a.sin()) * 4.0,
                c + vec2(a.cos(), a.sin()) * (r_face - 5.0),
            ],
            Stroke::new(0.6, Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 18)),
        );
    }
    if lit {
        g.circle_stroke(
            c,
            r_face + 1.5,
            Stroke::new(1.0, Color32::from_rgb(0xd8, 0xd6, 0xd0)),
        );
    }
    // The blue pointer, glowing.
    let d = vec2(to.cos(), to.sin());
    let (base, tip) = (c + d * 2.0, c + d * (r_face - 4.0));
    g.line_segment(
        [base, tip],
        Stroke::new(10.0, dim(POINTER).gamma_multiply(0.18)),
    );
    g.line_segment(
        [base, tip],
        Stroke::new(6.0, dim(POINTER).gamma_multiply(0.4)),
    );
    g.line_segment(
        [base, tip],
        Stroke::new(3.4, dim(Color32::from_rgb(0x5a, 0xb4, 0xff))),
    );
}

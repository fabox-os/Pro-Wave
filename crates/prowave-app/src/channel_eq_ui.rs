//! The Channel EQ's own window (Logic: the Channel EQ): a glass title, the effect's name with
//! Bypass and Reset, the response over 20 Hz to 20 kHz with a node for each band that can be
//! dragged, and the five knobs (Low, Mid, Mid Freq, Mid Q, High).
//!
//! Everything is laid out on the 2000 x 1077 grid of the design and scaled to the window. Every
//! knob is automatable like the other effect windows' (its lane's value shows while one plays),
//! turns by dragging up and down (Shift for fine steps) or with the mouse wheel, and goes back to
//! its default with a double-click.

use crate::fx_ui::Edit;
use crate::model::{AutoTarget, Insert, Track};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui,
};
use prowave_engine::{FxKind, ParamInfo};

/// Points per design unit: the window is 1000 points wide.
const S: f32 = 0.5;
const DESIGN_W: f32 = 2000.0;
const DESIGN_H: f32 = 1077.0;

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

/// The knobs: the parameter, its label and its centre.
const KNOBS: [(usize, &str, f32); 5] = [
    (0, "Low", 204.0),
    (1, "Mid", 508.0),
    (2, "Mid Freq", 805.0),
    (3, "Mid Q", 1103.0),
    (4, "High", 1399.0),
];
const KNOB_Y: f32 = 848.0;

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

/// The Channel EQ's window for the insert in `slot` of `track`. `title` is the glass title.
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
) -> Outcome {
    let mut edited = *insert;
    let mut edits: Vec<Edit> = Vec::new();
    let mut open = true;
    egui::Window::new("channel_eq")
        .id(id)
        .title_bar(false)
        .resizable(false)
        .default_pos(pos2(60.0, 90.0))
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size(), Sense::hover());
            let o = rect.min;
            paint_body(ui, rect, title);
            if header(ui, o, id, &mut edited, name, &mut open) {
                open = false;
            }
            let params = edited.kind.clamp_params(edited.params);
            graph(ui, o, id, track, slot, beat, &edited, &mut edits);
            // The knobs' well.
            let g = ui.painter();
            let well = span(o, 55.0, 730.0, 1945.0, 967.0);
            g.rect_filled(
                well,
                CornerRadius::same(10),
                Color32::from_rgb(0x08, 0x13, 0x1a),
            );
            g.rect_stroke(
                well,
                CornerRadius::same(10),
                Stroke::new(1.0, GRID),
                StrokeKind::Inside,
            );
            for (i, (param, label, x)) in KNOBS.iter().enumerate() {
                let info = &FxKind::ChannelEq.params()[*param];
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
            footer(ui, o);
        });
    Outcome {
        edited,
        edits,
        open,
    }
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
    let h = at(o, 78.0, 1002.0);
    let stroke = Stroke::new(1.3, SOFT);
    g.line_segment([h + vec2(-3.0, -7.0), h + vec2(-3.0, 1.0)], stroke);
    g.line_segment([h + vec2(0.0, -4.0), h + vec2(0.0, 1.0)], stroke);
    g.line_segment([h + vec2(3.0, -4.0), h + vec2(3.0, 1.0)], stroke);
    g.line_segment([h + vec2(-3.0, 1.0), h + vec2(-6.0, -1.0)], stroke);
    g.line_segment([h + vec2(-6.0, -1.0), h + vec2(-3.0, 6.0)], stroke);
    g.line_segment([h + vec2(-3.0, 6.0), h + vec2(4.0, 6.0)], stroke);
    g.line_segment([h + vec2(4.0, 6.0), h + vec2(6.0, -2.0)], stroke);
    g.text(
        at(o, 113.0, 1002.0),
        Align2::LEFT_CENTER,
        "Drag a knob to adjust · Double-click to reset",
        FontId::proportional(13.0),
        SOFT,
    );
}

/// The response graph with a node for each band; the nodes can be dragged (up and down for the
/// gain, the middle one also along for its frequency).
#[allow(clippy::too_many_arguments)]
fn graph(
    ui: &mut Ui,
    o: Pos2,
    id: egui::Id,
    track: &Track,
    slot: usize,
    beat: f64,
    edited: &Insert,
    edits: &mut Vec<Edit>,
) {
    let rect = span(o, GRAPH.0, GRAPH.1, GRAPH.2, GRAPH.3);
    let x_of = |hz: f32| rect.left() + (hz / 20.0).log10() / 3.0 * rect.width();
    let hz_of = |x: f32| 20.0 * 10f32.powf((x - rect.left()) / rect.width() * 3.0);
    let y_of = |db: f32| rect.center().y - db / 18.0 * rect.height() / 2.0;
    let db_of = |y: f32| (rect.center().y - y) / (rect.height() / 2.0) * 18.0;
    {
        let g = ui.painter();
        gradient(
            g,
            rect,
            Color32::from_rgb(0x0b, 0x1c, 0x26),
            Color32::from_rgb(0x07, 0x14, 0x1c),
        );
        let g = g.with_clip_rect(rect);
        // The grid: the design's vertical lines, five horizontal ones.
        for x in [317.0, 509.0, 696.0, 948.0, 1135.0, 1320.0, 1563.0, 1748.0] {
            g.line_segment(
                [at(o, x, GRAPH.1), at(o, x, GRAPH.3)],
                Stroke::new(1.0, GRID),
            );
        }
        for y in [335.0, 408.0, 556.0, 630.0] {
            g.line_segment(
                [at(o, GRAPH.0, y), at(o, GRAPH.2, y)],
                Stroke::new(1.0, GRID),
            );
        }
        // The response itself: a wide glow, a soft one and the line.
        let params = edited.kind.clamp_params(edited.params);
        let n = 200;
        let freqs: Vec<f32> = (0..=n)
            .map(|i| 20.0 * 1000f32.powf(i as f32 / n as f32))
            .collect();
        let curve = prowave_engine::response_db(edited.kind, params, &freqs, RATE);
        let pts: Vec<Pos2> = freqs
            .iter()
            .zip(&curve)
            .map(|(f, db)| pos2(x_of(*f), y_of(db.clamp(-18.0, 18.0))))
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
    // The three nodes: Low shelf, Mid bell, High shelf.
    let nodes = [
        (0usize, None::<usize>, 70.0f32),
        (1, Some(2), 0.0),
        (4, None, 11_000.0),
    ];
    let params = edited.kind.clamp_params(edited.params);
    for (i, (gain_param, freq_param, fixed_hz)) in nodes.iter().enumerate() {
        let hz = freq_param.map_or(*fixed_hz, |p| params[p]);
        let infos = FxKind::ChannelEq.params();
        let gi = &infos[*gain_param];
        let gtarget = AutoTarget::Fx {
            slot: slot as u8,
            param: *gain_param as u8,
        };
        let played = track.auto.played(gtarget, beat);
        let locked = played.is_some() || !crate::automation::editable(track, gtarget);
        let gain = played
            .map(|n| gi.from_norm(n))
            .unwrap_or(params[*gain_param]);
        let c = pos2(x_of(hz), y_of(gain.clamp(-18.0, 18.0)));
        let hit = Rect::from_center_size(c, vec2(30.0, 30.0));
        let r = ui.interact(hit, id.with(("node", i)), Sense::drag());
        if !locked && (r.dragged() || r.drag_stopped()) {
            let ended = r.drag_stopped();
            if let Some(p) = r.interact_pointer_pos().filter(|_| r.dragged()) {
                let v = db_of(p.y).clamp(gi.min, gi.max);
                edits.push(Edit {
                    param: *gain_param,
                    value: v,
                    ended: false,
                });
                if let Some(fp) = freq_param {
                    let fi = &infos[*fp];
                    edits.push(Edit {
                        param: *fp,
                        value: hz_of(p.x).clamp(fi.min, fi.max),
                        ended: false,
                    });
                }
            } else if ended {
                edits.push(Edit {
                    param: *gain_param,
                    value: gain,
                    ended: true,
                });
                if let Some(fp) = freq_param {
                    edits.push(Edit {
                        param: *fp,
                        value: params[*fp],
                        ended: true,
                    });
                }
            }
        }
        let lit = r.hovered() || r.dragged();
        let g = ui.painter();
        for (rad, a) in [(20.0, 26), (14.0, 60)] {
            g.circle_filled(
                c,
                rad * S * 1.4,
                Color32::from_rgba_unmultiplied(0x4f, 0xd0, 0xf2, a),
            );
        }
        g.circle_filled(c, 9.0, Color32::from_rgb(0x07, 0x18, 0x22));
        g.circle_stroke(
            c,
            9.0,
            Stroke::new(
                2.0,
                if lit {
                    ICE
                } else {
                    Color32::from_rgb(0x9a, 0xe4, 0xf8)
                },
            ),
        );
        g.circle_stroke(c, 5.0, Stroke::new(1.4, CYAN));
        g.circle_filled(c, 2.0, ICE);
    }
    let g = ui.painter();
    g.text(
        at(o, 78.0, 300.0),
        Align2::LEFT_CENTER,
        "20 Hz",
        FontId::monospace(13.0),
        SOFT,
    );
    g.text(
        at(o, 1922.0, 300.0),
        Align2::RIGHT_CENTER,
        "20 kHz",
        FontId::monospace(13.0),
        SOFT,
    );
    g.text(
        at(o, 1922.0, 669.0),
        Align2::RIGHT_CENTER,
        "±18 dB",
        FontId::monospace(13.0),
        SOFT,
    );
    g.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.4, Color32::from_rgb(0x2a, 0x78, 0x92)),
        StrokeKind::Inside,
    );
    // WELL is the graph's inner shade at the edges.
    g.rect_stroke(
        rect.shrink(2.0),
        CornerRadius::same(8),
        Stroke::new(1.0, WELL),
        StrokeKind::Inside,
    );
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
    let hit = Rect::from_center_size(c, vec2(64.0, 64.0));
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
        c + vec2(0.0, -42.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(15.0),
        if locked { FAINT } else { TEXT },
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
            c + vec2(-30.0, -28.0),
            2.6,
            Color32::from_rgb(0xf5, 0xd0, 0x5e),
        );
    }
    g.text(
        c + vec2(0.0, 43.0),
        Align2::CENTER_CENTER,
        crate::fx_ui::param_text(FxKind::ChannelEq, info, shown),
        FontId::monospace(17.0),
        if locked { FAINT } else { ICE },
    );
    change
}

/// A steel knob inside a ring that is blue where the value has turned and bronze beyond.
fn paint_knob(g: &egui::Painter, c: Pos2, norm: f32, lit: bool, locked: bool) {
    let dim = |col: Color32| if locked { col.gamma_multiply(0.5) } else { col };
    let r_face = 25.0;
    let r_ring = 30.0;
    g.circle_filled(
        c + vec2(0.0, 3.0),
        r_ring + 4.0,
        Color32::from_black_alpha(140),
    );
    let from = -225f32.to_radians();
    let sweep = 270f32.to_radians();
    let to = from + sweep * norm.clamp(0.0, 1.0);
    let arc = |a: f32, b: f32, w: f32, col: Color32| {
        let n = 48;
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
        4.0,
        dim(Color32::from_rgb(0x7a, 0x66, 0x50)),
    );
    if norm > 0.002 {
        arc(
            from,
            to,
            8.0,
            dim(Color32::from_rgb(0x2a, 0x9c, 0xf0)).gamma_multiply(0.2),
        );
        arc(from, to, 4.0, dim(Color32::from_rgb(0x34, 0xb4, 0xf4)));
    }
    // The face: brushed steel, light at the top left, with a dark rim.
    g.circle_filled(c, r_face + 2.0, Color32::from_rgb(0x10, 0x16, 0x1a));
    let steps = 14;
    for k in 0..steps {
        let t = k as f32 / (steps - 1) as f32;
        let col = Color32::from_rgb(0x4a, 0x52, 0x58)
            .lerp_to_gamma(Color32::from_rgb(0xd8, 0xde, 0xe2), t);
        g.circle_filled(
            c + vec2(-1.0, -1.5) * t * 6.0,
            r_face * (1.0 - t * 0.72),
            dim(col),
        );
    }
    for k in 0..32 {
        let a = k as f32 * std::f32::consts::TAU / 32.0;
        g.line_segment(
            [
                c + vec2(a.cos(), a.sin()) * 4.0,
                c + vec2(a.cos(), a.sin()) * (r_face - 2.0),
            ],
            Stroke::new(0.5, Color32::from_rgba_unmultiplied(0x20, 0x28, 0x2e, 40)),
        );
    }
    g.circle_stroke(
        c,
        r_face,
        Stroke::new(
            1.2,
            if lit {
                ICE
            } else {
                Color32::from_rgb(0x2a, 0x34, 0x3a)
            },
        ),
    );
    // The pointer.
    let tip = c + vec2(to.cos(), to.sin()) * (r_face - 3.0);
    let base = c + vec2(to.cos(), to.sin()) * (r_face - 11.0);
    g.line_segment(
        [base, tip],
        Stroke::new(2.4, dim(Color32::from_rgb(0x0e, 0x14, 0x18))),
    );
}

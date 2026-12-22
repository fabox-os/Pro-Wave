//! The Chorus's own window (Logic: Chorus): a brushed-metal title bar, the effect's name with
//! Bypass and Reset, the two voices that the effect's slow sweep pulls apart and together (their
//! spread is the depth, their pace the rate), and the three knobs (Speed, Depth, Blend: the
//! Rate, Depth and Mix of the effect). The value of a knob shows when the pointer rests on it.
//!
//! Everything is laid out on the 2000 x 1230 grid of the design and scaled to the window. Every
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
const DESIGN_H: f32 = 1230.0;

const CYAN: Color32 = Color32::from_rgb(0x3c, 0xd8, 0xf0);
const GOLD: Color32 = Color32::from_rgb(0xf0, 0xb0, 0x58);
const TEXT: Color32 = Color32::from_rgb(0xea, 0xee, 0xf4);
const SOFT: Color32 = Color32::from_rgb(0xa8, 0xb2, 0xc0);
const FAINT: Color32 = Color32::from_rgb(0x84, 0x8e, 0x9c);

/// The knobs: the parameter, the small label above, the name below, the centre and the ring.
const KNOBS: [(usize, &str, &str, f32, bool); 3] = [
    (0, "Rate", "Speed", 227.0, true),
    (1, "Depth", "Depth", 563.0, false),
    (2, "Mix", "Blend", 895.0, true),
];
const KNOB_Y: f32 = 980.0;

/// The seconds the picture of the sweep spans.
const WINDOW_SECONDS: f32 = 1.5;
/// The widest the two voices part, in design units, at the deepest setting.
const SPREAD: f32 = 130.0;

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

/// The Chorus's window for the insert in `slot` of `track`.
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
    egui::Window::new("chorus")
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
            graph(ui, o, &params);
            for (i, (param, label, word, x, gold)) in KNOBS.iter().enumerate() {
                let info = &FxKind::Chorus.params()[*param];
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
                    (label, word, *gold),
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
            ui.painter().text(
                at(o, 73.0, 1144.0),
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

/// The ground, the brushed-metal title bar and the rule under the name row. Only rounded fills
/// touch the corners.
fn paint_body(ui: &Ui, rect: Rect, title: &str) {
    let g = ui.painter();
    let o = rect.min;
    let frame = span(o, 32.0, 48.0, 1985.0, 1198.0);
    let round = CornerRadius::same(12);
    g.rect_filled(frame, round, Color32::from_rgb(0x0b, 0x11, 0x1b));
    // The brushed ground: fine horizontal lines.
    let brush = g.with_clip_rect(span(o, 40.0, 260.0, 1977.0, 1190.0));
    let mut y = 262.0;
    while y < 1190.0 {
        brush.line_segment(
            [at(o, 40.0, y), at(o, 1977.0, y)],
            Stroke::new(
                1.0,
                Color32::from_white_alpha(if (y as i32 / 6) % 3 == 0 { 7 } else { 3 }),
            ),
        );
        y += 6.0;
    }
    let bar = span(o, 32.0, 48.0, 1985.0, 125.0);
    g.rect_filled(
        bar,
        CornerRadius {
            nw: 12,
            ne: 12,
            sw: 0,
            se: 0,
        },
        Color32::from_rgb(0xa0, 0xa4, 0xaa),
    );
    gradient(
        g,
        span(o, 32.0, 72.0, 1985.0, 125.0),
        Color32::from_rgb(0xa0, 0xa4, 0xaa),
        Color32::from_rgb(0x6c, 0x72, 0x7a),
    );
    // The sheen along the bar: a lighter band across the middle.
    for k in 0..6 {
        let t = k as f32 / 5.0;
        g.line_segment(
            [
                at(o, 300.0, 60.0 + t * 55.0),
                at(o, 1700.0, 60.0 + t * 55.0),
            ],
            Stroke::new(1.0, Color32::from_white_alpha(10)),
        );
    }
    g.line_segment(
        [at(o, 35.0, 124.0), at(o, 1982.0, 124.0)],
        Stroke::new(2.0, Color32::from_rgb(0x4c, 0xb8, 0xd0)),
    );
    g.text(
        at(o, 1008.0, 85.0),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(29.0),
        Color32::from_rgb(0x14, 0x1c, 0x2a),
    );
    // The metal rule under the name row.
    gradient(
        g,
        span(o, 35.0, 243.0, 1982.0, 255.0),
        Color32::from_rgb(0x84, 0x88, 0x90),
        Color32::from_rgb(0x30, 0x34, 0x3c),
    );
    g.rect_stroke(
        frame,
        round,
        Stroke::new(2.4, Color32::from_rgb(0x4a, 0x54, 0x64)),
        StrokeKind::Inside,
    );
}

/// A dark button with a glowing edge.
fn button(g: &egui::Painter, r: Rect, edge: Color32, hot: bool) {
    g.rect_filled(
        r,
        CornerRadius::same(9),
        Color32::from_rgb(0x0c, 0x12, 0x1c),
    );
    for (grow, a) in [(4.0, 26), (2.0, 60)] {
        g.rect_stroke(
            r.expand(grow * 0.5),
            CornerRadius::same(10),
            Stroke::new(
                grow,
                edge.gamma_multiply(a as f32 / 255.0 * if hot { 1.6 } else { 1.0 }),
            ),
            StrokeKind::Outside,
        );
    }
    g.rect_stroke(
        r,
        CornerRadius::same(9),
        Stroke::new(2.0, edge),
        StrokeKind::Inside,
    );
}

/// The name row. Returns whether the close button was pressed.
fn header(ui: &mut Ui, o: Pos2, id: egui::Id, edited: &mut Insert, name: &str) -> bool {
    let g = ui.painter().clone();
    g.text(
        at(o, 80.0, 183.0),
        Align2::LEFT_CENTER,
        "Time",
        FontId::proportional(16.0),
        Color32::from_rgb(0x84, 0x84, 0xee),
    );
    g.circle_filled(at(o, 173.0, 185.0), 1.0, FAINT);
    g.text(
        at(o, 198.0, 183.0),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(23.0),
        Color32::from_rgb(0xd8, 0xde, 0xea),
    );
    let byp = span(o, 1582.0, 148.0, 1758.0, 217.0);
    let r = ui.interact(byp, id.with("bypass"), Sense::click());
    button(
        &g,
        byp,
        if edited.bypass { GOLD } else { CYAN },
        r.hovered(),
    );
    g.text(
        byp.center(),
        Align2::CENTER_CENTER,
        crate::i18n::tr("Bypass"),
        FontId::proportional(17.0),
        TEXT,
    );
    if r.on_hover_text(crate::i18n::tr("Bypass")).clicked() {
        edited.bypass = !edited.bypass;
    }
    let rst = span(o, 1776.0, 148.0, 1942.0, 217.0);
    let r = ui.interact(rst, id.with("reset"), Sense::click());
    button(&g, rst, GOLD, r.hovered());
    g.text(
        rst.center(),
        Align2::CENTER_CENTER,
        crate::i18n::tr("Reset"),
        FontId::proportional(17.0),
        TEXT,
    );
    if r.on_hover_text(crate::i18n::tr("Reset")).clicked() {
        edited.params = edited.kind.defaults();
    }
    let close = Rect::from_center_size(at(o, 1950.0, 87.0), vec2(26.0, 26.0));
    let cr = ui.interact(close, id.with("close"), Sense::click());
    let tint = if cr.hovered() {
        Color32::BLACK
    } else {
        Color32::from_rgb(0x26, 0x2c, 0x38)
    };
    let c = close.center();
    for (a, b) in [((-9.0, -9.0), (9.0, 9.0)), ((-9.0, 9.0), (9.0, -9.0))] {
        g.line_segment(
            [c + vec2(a.0, a.1), c + vec2(b.0, b.1)],
            Stroke::new(1.8, tint),
        );
    }
    cr.on_hover_text(crate::i18n::tr("Close")).clicked()
}

/// The two voices of the chorus: from the one point they start at, they part and meet again as
/// the sweep goes, as far as the depth lets them, as often as the rate says.
fn graph(ui: &Ui, o: Pos2, params: &[f32; prowave_engine::MAX_FX_PARAMS]) {
    let g = ui.painter();
    let panel = span(o, 73.0, 306.0, 1943.0, 809.0);
    g.rect_filled(
        panel,
        CornerRadius::same(9),
        Color32::from_rgb(0x07, 0x0c, 0x16),
    );
    // The soft light at the top middle.
    let lamp = g.with_clip_rect(panel);
    let centre = at(o, 990.0, 300.0);
    for k in 0..16 {
        let t = k as f32 / 15.0;
        lamp.circle_filled(
            centre,
            (560.0 - t * 520.0) * S,
            Color32::from_rgba_unmultiplied(0x6a, 0x84, 0xa0, 5),
        );
    }
    // The glowing edge.
    for (w, a) in [(10.0, 20), (6.0, 50)] {
        g.rect_stroke(
            panel,
            CornerRadius::same(9),
            Stroke::new(
                w * S * 2.0,
                Color32::from_rgba_unmultiplied(0x3c, 0xd8, 0xf0, a),
            ),
            StrokeKind::Inside,
        );
    }
    g.rect_stroke(
        panel,
        CornerRadius::same(9),
        Stroke::new(2.0, CYAN),
        StrokeKind::Inside,
    );
    let (rate, depth) = (params[0], params[1]);
    let (x0, x1, mid) = (107.0, 1908.0, 556.0);
    g.line_segment(
        [at(o, x0, mid), at(o, x1, mid)],
        Stroke::new(1.0, Color32::from_white_alpha(40)),
    );
    let amp = SPREAD * depth / 8.0;
    let n = 240;
    for sign in [-1.0f32, 1.0] {
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let u = i as f32 / n as f32;
                let phase = std::f32::consts::TAU * rate * WINDOW_SECONDS * u;
                at(o, x0 + (x1 - x0) * u, mid + sign * amp * phase.sin())
            })
            .collect();
        for (w, a) in [(14.0, 18), (8.0, 44)] {
            g.add(Shape::line(
                pts.clone(),
                Stroke::new(w * S, Color32::from_rgba_unmultiplied(0x3c, 0xd8, 0xf0, a)),
            ));
        }
        g.add(Shape::line(
            pts,
            Stroke::new(2.4, Color32::from_rgb(0x58, 0xe0, 0xff)),
        ));
    }
    g.text(
        at(o, 118.0, 764.0),
        Align2::LEFT_CENTER,
        format!("{rate:.2} Hz · depth {depth:.1} ms"),
        FontId::monospace(14.0),
        Color32::from_rgb(0xc4, 0xcc, 0xd8),
    );
}

/// One knob with its small label above and its name below. Returns the new value and whether
/// the gesture ended.
#[allow(clippy::too_many_arguments)]
fn knob_widget(
    ui: &mut Ui,
    id: egui::Id,
    c: Pos2,
    (label, word, gold): (&str, &str, bool),
    info: &ParamInfo,
    value: f32,
    locked: bool,
    automated: bool,
) -> Option<(f32, bool)> {
    let hit = Rect::from_center_size(c, vec2(80.0, 80.0));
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
    let text = crate::fx_ui::param_text(FxKind::Chorus, info, shown);
    let response = response.on_hover_text(text);
    let g = ui.painter();
    g.text(
        c + vec2(0.0, -50.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(15.0),
        if locked { FAINT } else { SOFT },
    );
    paint_knob(
        g,
        c,
        info.to_norm(shown),
        gold,
        response.hovered() || response.dragged(),
        locked,
    );
    if automated {
        g.circle_filled(
            c + vec2(-40.0, -34.0),
            2.6,
            Color32::from_rgb(0xf5, 0xd0, 0x5e),
        );
    }
    g.text(
        c + vec2(0.0, 51.0),
        Align2::CENTER_CENTER,
        word,
        FontId::proportional(19.0),
        if locked { FAINT } else { TEXT },
    );
    change
}

/// A chrome knob in a glowing ring (gold or cyan), with a white pointer.
fn paint_knob(g: &egui::Painter, c: Pos2, norm: f32, gold: bool, lit: bool, locked: bool) {
    let dim = |col: Color32| if locked { col.gamma_multiply(0.5) } else { col };
    let ring = if gold { GOLD } else { CYAN };
    let r_face = 25.0;
    let r_ring = 36.0;
    g.circle_filled(
        c + vec2(0.0, 3.0),
        r_ring + 4.0,
        Color32::from_black_alpha(140),
    );
    // The dark well and the glow of the ring.
    g.circle_filled(c, r_ring, Color32::from_rgb(0x08, 0x10, 0x1a));
    for (w, a) in [(10.0, 24), (6.0, 56)] {
        g.circle_stroke(
            c,
            r_ring - 1.0,
            Stroke::new(
                w,
                dim(ring).gamma_multiply(a as f32 / 255.0 * if lit { 1.5 } else { 1.0 }),
            ),
        );
    }
    g.circle_stroke(c, r_ring - 1.0, Stroke::new(2.2, dim(ring)));
    g.circle_stroke(
        c,
        r_ring - 7.0,
        Stroke::new(1.0, Color32::from_rgb(0x1c, 0x28, 0x38)),
    );
    // The chrome face, lit from the top left.
    let steps = 14;
    for k in 0..steps {
        let t = k as f32 / (steps - 1) as f32;
        let col = Color32::from_rgb(0x58, 0x5c, 0x62)
            .lerp_to_gamma(Color32::from_rgb(0xe4, 0xe6, 0xea), t);
        g.circle_filled(
            c + vec2(-1.0, -1.5) * t * 6.0,
            r_face * (1.0 - t * 0.72),
            dim(col),
        );
    }
    for k in 0..40 {
        let a = k as f32 * std::f32::consts::TAU / 40.0;
        g.line_segment(
            [
                c + vec2(a.cos(), a.sin()) * 3.0,
                c + vec2(a.cos(), a.sin()) * (r_face - 2.0),
            ],
            Stroke::new(0.5, Color32::from_rgba_unmultiplied(0x30, 0x34, 0x3a, 36)),
        );
    }
    // The pointer: a white line from the middle to the rim, over 270 degrees of turn.
    let a = -225f32.to_radians() + 270f32.to_radians() * norm.clamp(0.0, 1.0);
    let d = vec2(a.cos(), a.sin());
    g.line_segment(
        [c + d * 5.0, c + d * (r_face - 3.0)],
        Stroke::new(2.4, dim(Color32::from_rgb(0xf6, 0xf8, 0xfc))),
    );
}

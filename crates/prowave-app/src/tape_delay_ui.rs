//! The Tape Delay's own window (Logic: Tape Delay): a steel title bar, the effect's name with
//! Bypass and Reset, the line of the dry sound with a tap for each repeat (where it falls in
//! milliseconds, fainter as the feedback fades it), and the five knobs (Time, Feedback, Tone,
//! Ping-Pong, Mix).
//!
//! Everything is laid out on the 2000 x 1058 grid of the design and scaled to the window. Every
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
const DESIGN_H: f32 = 1058.0;

const STEEL: Color32 = Color32::from_rgb(0x5c, 0x6e, 0x84);
const BLUE: Color32 = Color32::from_rgb(0x3d, 0x8b, 0xff);
const BLUE_SOFT: Color32 = Color32::from_rgb(0x6a, 0xa6, 0xff);
const TEXT: Color32 = Color32::from_rgb(0xe4, 0xea, 0xf2);
const SOFT: Color32 = Color32::from_rgb(0xa4, 0xb0, 0xc2);
const FAINT: Color32 = Color32::from_rgb(0x70, 0x7e, 0x92);

/// The knobs: the parameter, its label and its centre.
const KNOBS: [(usize, &str, f32); 5] = [
    (0, "Time", 220.0),
    (1, "Feedback", 510.0),
    (2, "Tone", 800.0),
    (3, "Ping-Pong", 1090.0),
    (4, "Mix", 1380.0),
];
const KNOB_Y: f32 = 846.0;

/// The line's ends in design units, and the milliseconds the first tap of the design sits at.
const LINE_X0: f32 = 130.0;
const LINE_X1: f32 = 1662.0;
const LINE_Y: f32 = 486.0;
/// The line starts at 0 ms at `LINE_ZERO`; a millisecond is `PX_PER_MS` design units.
const LINE_ZERO: f32 = 161.0;
const PX_PER_MS: f32 = 0.9787;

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

/// The Tape Delay's window for the insert in `slot` of `track`.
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
    egui::Window::new("tape_delay")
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
            for (i, (param, label, x)) in KNOBS.iter().enumerate() {
                let info = &FxKind::Delay.params()[*param];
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
            ui.painter().text(
                at(o, 84.0, 991.0),
                Align2::LEFT_CENTER,
                "Drag a knob to adjust · double-click to reset",
                FontId::proportional(13.0),
                FAINT,
            );
        });
    Outcome {
        edited,
        edits,
        open,
    }
}

/// The ground, the steel title bar with its name and the glowing edge.
fn paint_body(ui: &Ui, rect: Rect, title: &str) {
    let g = ui.painter();
    let o = rect.min;
    let frame = span(o, 47.0, 50.0, 1953.0, 1038.0);
    let round = CornerRadius::same(12);
    // The glow round the window.
    for (grow, a) in [(10.0, 10), (6.0, 18), (3.0, 30)] {
        g.rect_stroke(
            frame.expand(grow),
            CornerRadius::same(12 + grow as u8),
            Stroke::new(2.0, Color32::from_rgba_unmultiplied(0x3d, 0x8b, 0xff, a)),
            StrokeKind::Outside,
        );
    }
    g.rect_filled(
        rect,
        CornerRadius::ZERO,
        Color32::from_rgb(0x08, 0x0e, 0x16),
    );
    gradient(
        g,
        frame,
        Color32::from_rgb(0x0b, 0x14, 0x24),
        Color32::from_rgb(0x06, 0x0b, 0x16),
    );
    g.rect_filled(
        span(o, 47.0, 50.0, 1953.0, 115.0),
        CornerRadius {
            nw: 12,
            ne: 12,
            sw: 0,
            se: 0,
        },
        Color32::from_rgb(0x2a, 0x37, 0x48),
    );
    gradient(
        g,
        span(o, 47.0, 50.0, 1953.0, 115.0),
        Color32::from_rgb(0x36, 0x44, 0x58),
        Color32::from_rgb(0x1c, 0x27, 0x36),
    );
    g.line_segment(
        [at(o, 47.0, 115.0), at(o, 1953.0, 115.0)],
        Stroke::new(1.6, Color32::from_rgb(0x5a, 0x80, 0xb8)),
    );
    g.text(
        at(o, 1002.0, 82.0),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(23.0),
        Color32::from_rgb(0xd4, 0xdc, 0xe6),
    );
    // The lines under the name row.
    g.line_segment(
        [at(o, 50.0, 212.0), at(o, 1950.0, 212.0)],
        Stroke::new(1.2, Color32::from_rgb(0x24, 0x40, 0x70)),
    );
    g.line_segment(
        [at(o, 50.0, 226.0), at(o, 1950.0, 226.0)],
        Stroke::new(1.0, Color32::from_rgb(0x16, 0x26, 0x40)),
    );
    g.rect_stroke(frame, round, Stroke::new(2.2, STEEL), StrokeKind::Inside);
    g.rect_stroke(
        frame.shrink(3.0),
        CornerRadius::same(10),
        Stroke::new(1.0, Color32::from_rgb(0x1c, 0x3c, 0x6c)),
        StrokeKind::Inside,
    );
}

fn button(g: &egui::Painter, r: Rect, top: Color32, bottom: Color32, edge: Color32) {
    gradient(g, r, top, bottom);
    g.rect_stroke(
        r,
        CornerRadius::same(7),
        Stroke::new(1.6, edge),
        StrokeKind::Inside,
    );
}

/// The name row. Returns whether the close button was pressed.
fn header(ui: &mut Ui, o: Pos2, id: egui::Id, edited: &mut Insert, name: &str) -> bool {
    let g = ui.painter().clone();
    g.text(
        at(o, 90.0, 165.0),
        Align2::LEFT_CENTER,
        "Time",
        FontId::proportional(16.0),
        BLUE_SOFT,
    );
    g.circle_filled(at(o, 171.0, 168.0), 1.0, FAINT);
    g.text(
        at(o, 192.0, 165.0),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(19.0),
        TEXT,
    );
    let byp = span(o, 1603.0, 135.0, 1754.0, 193.0);
    let r = ui.interact(byp, id.with("bypass"), Sense::click());
    button(
        &g,
        byp,
        if edited.bypass {
            Color32::from_rgb(0x5a, 0x48, 0x20)
        } else {
            Color32::from_rgb(0x2a, 0x2e, 0x34)
        },
        if edited.bypass {
            Color32::from_rgb(0x3a, 0x2c, 0x10)
        } else {
            Color32::from_rgb(0x12, 0x14, 0x18)
        },
        if r.hovered() {
            TEXT
        } else {
            Color32::from_rgb(0xa8, 0xb0, 0xba)
        },
    );
    g.text(
        byp.center(),
        Align2::CENTER_CENTER,
        crate::i18n::tr("Bypass"),
        FontId::proportional(17.0),
        SOFT,
    );
    if r.on_hover_text(crate::i18n::tr("Bypass")).clicked() {
        edited.bypass = !edited.bypass;
    }
    let rst = span(o, 1773.0, 135.0, 1911.0, 193.0);
    let r = ui.interact(rst, id.with("reset"), Sense::click());
    button(
        &g,
        rst,
        Color32::from_rgb(0x58, 0x5e, 0x68),
        Color32::from_rgb(0x34, 0x39, 0x42),
        if r.hovered() {
            TEXT
        } else {
            Color32::from_rgb(0xb4, 0xbc, 0xc6)
        },
    );
    g.text(
        rst.center(),
        Align2::CENTER_CENTER,
        crate::i18n::tr("Reset"),
        FontId::proportional(17.0),
        Color32::from_rgb(0xd8, 0xde, 0xe6),
    );
    if r.on_hover_text(crate::i18n::tr("Reset")).clicked() {
        edited.params = edited.kind.defaults();
    }
    let close = Rect::from_center_size(at(o, 1921.0, 81.0), vec2(24.0, 24.0));
    let cr = ui.interact(close, id.with("close"), Sense::click());
    let tint = if cr.hovered() {
        Color32::WHITE
    } else {
        Color32::from_rgb(0xc8, 0xd2, 0xde)
    };
    let c = close.center();
    for (a, b) in [((-8.0, -8.0), (8.0, 8.0)), ((-8.0, 8.0), (8.0, -8.0))] {
        g.line_segment(
            [c + vec2(a.0, a.1), c + vec2(b.0, b.1)],
            Stroke::new(1.5, tint),
        );
    }
    cr.on_hover_text(crate::i18n::tr("Close")).clicked()
}

/// The dry sound on a glowing line, with a tap for each repeat: where it falls, in
/// milliseconds, and fainter the more the feedback has faded it.
fn graph(ui: &Ui, o: Pos2, params: &[f32; prowave_engine::MAX_FX_PARAMS]) {
    let g = ui.painter();
    let panel = span(o, 85.0, 272.0, 1706.0, 702.0);
    gradient(
        g,
        panel,
        Color32::from_rgb(0x0a, 0x14, 0x26),
        Color32::from_rgb(0x07, 0x0f, 0x1c),
    );
    g.rect_stroke(
        panel,
        CornerRadius::same(9),
        Stroke::new(1.2, Color32::from_rgb(0x1c, 0x2c, 0x48)),
        StrokeKind::Inside,
    );
    g.line_segment(
        [at(o, 100.0, 272.0), at(o, 1690.0, 272.0)],
        Stroke::new(1.4, Color32::from_rgb(0x24, 0x44, 0x80)),
    );
    let (time, feedback) = (params[0], params[1]);
    // The line: a wide glow, a soft one and the line itself.
    for (w, a) in [(14.0, 16), (7.0, 40)] {
        g.line_segment(
            [at(o, LINE_X0, LINE_Y), at(o, LINE_X1, LINE_Y)],
            Stroke::new(w, Color32::from_rgba_unmultiplied(0x3d, 0x8b, 0xff, a)),
        );
    }
    g.line_segment(
        [at(o, LINE_X0, LINE_Y), at(o, LINE_X1, LINE_Y)],
        Stroke::new(2.4, Color32::from_rgb(0x4a, 0x94, 0xff)),
    );
    g.text(
        at(o, 135.0, 444.0),
        Align2::LEFT_CENTER,
        "dry",
        FontId::monospace(14.0),
        SOFT,
    );
    g.text(
        at(o, 1660.0, 444.0),
        Align2::RIGHT_CENTER,
        format!("{:.0} ms · fb {:.0}%", time, feedback * 100.0),
        FontId::monospace(14.0),
        SOFT,
    );
    // The taps: one for each repeat that falls on the line.
    let mut k = 1;
    loop {
        let ms = time * k as f32;
        let x = LINE_ZERO + ms * PX_PER_MS;
        if x > LINE_X1 + 4.0 || k > 64 {
            break;
        }
        // The first tap is as loud as the feedback lets it be; each next one fainter.
        let strength = feedback.powi(k - 1).clamp(0.0, 1.0);
        let level = 0.35 + 0.65 * strength;
        let c = at(o, x, LINE_Y);
        // A soft swell on the line where the repeat falls.
        g.circle_filled(
            c,
            9.0 * level,
            Color32::from_rgba_unmultiplied(0x3d, 0x8b, 0xff, (60.0 * level) as u8),
        );
        let tip = at(o, x, LINE_Y + 40.0 * level.max(0.8));
        g.line_segment(
            [c, tip],
            Stroke::new(
                1.6,
                Color32::from_rgb(0xc4, 0xda, 0xff).gamma_multiply(0.45 + 0.55 * level),
            ),
        );
        g.circle_filled(
            tip + vec2(0.0, -2.0),
            6.0,
            Color32::from_rgba_unmultiplied(0x2a, 0x5c, 0xb0, (150.0 * level) as u8),
        );
        g.circle_filled(
            tip + vec2(0.0, -2.0),
            1.6,
            Color32::from_rgb(0xe0, 0xec, 0xff),
        );
        g.text(
            at(o, x, 562.0),
            Align2::CENTER_CENTER,
            format!("{ms:.0}"),
            FontId::monospace(14.0),
            SOFT,
        );
        k += 1;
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
        c + vec2(0.0, -41.0),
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
            c + vec2(-31.0, -28.0),
            2.6,
            Color32::from_rgb(0xf5, 0xd0, 0x5e),
        );
    }
    g.text(
        c + vec2(0.0, 41.0),
        Align2::CENTER_CENTER,
        crate::fx_ui::param_text(FxKind::Delay, info, shown),
        FontId::monospace(17.0),
        if locked { FAINT } else { TEXT },
    );
    change
}

/// A blue-steel knob with a white pointer, inside a glowing ring that fills as it turns up.
fn paint_knob(g: &egui::Painter, c: Pos2, norm: f32, lit: bool, locked: bool) {
    let dim = |col: Color32| if locked { col.gamma_multiply(0.5) } else { col };
    let r_face = 24.0;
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
        3.0,
        dim(Color32::from_rgb(0x1c, 0x2c, 0x48)),
    );
    if norm > 0.002 {
        arc(from, to, 9.0, dim(BLUE).gamma_multiply(0.16));
        arc(from, to, 5.0, dim(BLUE).gamma_multiply(0.35));
        arc(from, to, 2.6, dim(Color32::from_rgb(0x5a, 0xa4, 0xff)));
    }
    // The face: blue steel, light at the top left.
    g.circle_filled(c, r_face + 2.0, Color32::from_rgb(0x0a, 0x12, 0x20));
    let steps = 14;
    for k in 0..steps {
        let t = k as f32 / (steps - 1) as f32;
        let col = Color32::from_rgb(0x2a, 0x3c, 0x5c)
            .lerp_to_gamma(Color32::from_rgb(0xa8, 0xc4, 0xe4), t);
        g.circle_filled(
            c + vec2(-1.0, -1.5) * t * 6.0,
            r_face * (1.0 - t * 0.7),
            dim(col),
        );
    }
    g.circle_stroke(
        c,
        r_face,
        Stroke::new(
            1.2,
            if lit {
                Color32::from_rgb(0x9a, 0xc4, 0xff)
            } else {
                Color32::from_rgb(0x2a, 0x44, 0x70)
            },
        ),
    );
    let tip = c + vec2(to.cos(), to.sin()) * (r_face - 3.0);
    let base = c + vec2(to.cos(), to.sin()) * 4.0;
    g.line_segment(
        [base, tip],
        Stroke::new(2.6, dim(Color32::from_rgb(0xf2, 0xf6, 0xfc))),
    );
}

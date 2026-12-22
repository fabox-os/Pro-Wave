//! Vortex Pulse's window: the pedal itself (Logic: a Pedalboard pedal's face).
//!
//! A blue pedal with a glass panel on top: four knobs (Level, Tone, Attack, Sustain), the VCA
//! selector between the two parts, and a lamp that shows the pedal is on and how hard it is
//! compressing. Below the panel are the Output and Input labels, the name, and the footswitch.
//!
//! The pedal is drawn on a 544 x 864 grid and scaled to the window, so its parts keep their
//! proportions. The knobs turn by dragging up and down (Shift for fine steps), by the mouse
//! wheel, and go back to noon with a double-click. The VCA selector is a switch: click it, one
//! of its two labels, or the arrows beside it. The footswitch (the tread plate) bypasses the
//! effect. Every control is automatable like the other effect windows' (its lane's value shows
//! while one plays), and the cross at the top right closes the window.

use crate::fx_ui::Edit;
use crate::hornet_ui::Outcome;
use crate::model::{AutoTarget, Insert, Track};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui,
};
use prowave_engine::vortex_pulse::{idx, METER_FULL_DB, VCA_NAMES};
use prowave_engine::{FxKind, ParamInfo};

/// Points per design unit: the window is 340 points wide.
const S: f32 = 0.625;
const DESIGN_W: f32 = 544.0;
const DESIGN_H: f32 = 864.0;

const CYAN: Color32 = Color32::from_rgb(0x58, 0xd2, 0xff);
const CYAN_DIM: Color32 = Color32::from_rgb(0x2c, 0x62, 0x92);
const ICE: Color32 = Color32::from_rgb(0xe4, 0xf3, 0xff);
const SOFT: Color32 = Color32::from_rgb(0xa9, 0xd0, 0xf0);
const FAINT: Color32 = Color32::from_rgb(0x6d, 0x9c, 0xc6);

/// A knob of the panel: its parameter, label, where it sits and its two end labels.
struct Knob {
    param: usize,
    label: &'static str,
    x: f32,
    ends: (&'static str, &'static str),
}

const KNOBS: [Knob; 4] = [
    Knob {
        param: idx::LEVEL,
        label: "LEVEL",
        x: 92.0,
        ends: ("MIN", "MAX"),
    },
    Knob {
        param: idx::TONE,
        label: "TONE",
        x: 212.0,
        ends: ("LO", "HI"),
    },
    Knob {
        param: idx::ATTACK,
        label: "ATTACK",
        x: 330.0,
        ends: ("MIN", "MAX"),
    },
    Knob {
        param: idx::SUSTAIN,
        label: "SUSTAIN",
        x: 450.0,
        ends: ("MIN", "MAX"),
    },
];
const KNOB_Y: f32 = 225.0;
const SWITCH_Y: f32 = 362.0;

/// A point of the design grid, in points, for a window whose top left is `o`.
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

/// The place of knob `i` (0 to 3, in the order of [`KNOBS`]) for a window at `o`.
pub(crate) fn knob_center(o: Pos2, i: usize) -> Pos2 {
    at(o, KNOBS[i].x, KNOB_Y)
}

#[cfg(test)]
pub(crate) fn knob_param(i: usize) -> usize {
    KNOBS[i].param
}

/// The VCA selector's slide switch, its two arrows and its two labels.
pub(crate) fn switch_rect(o: Pos2) -> Rect {
    span(o, 236.0, SWITCH_Y - 18.0, 306.0, SWITCH_Y + 18.0)
}

pub(crate) fn left_arrow_rect(o: Pos2) -> Rect {
    span(o, 126.0, SWITCH_Y - 22.0, 178.0, SWITCH_Y + 22.0)
}

pub(crate) fn right_arrow_rect(o: Pos2) -> Rect {
    span(o, 366.0, SWITCH_Y - 22.0, 418.0, SWITCH_Y + 22.0)
}

pub(crate) fn label_1986_rect(o: Pos2) -> Rect {
    span(o, 184.0, SWITCH_Y - 16.0, 234.0, SWITCH_Y + 16.0)
}

pub(crate) fn label_later_rect(o: Pos2) -> Rect {
    span(o, 308.0, SWITCH_Y - 16.0, 364.0, SWITCH_Y + 16.0)
}

/// The footswitch: the tread plate and its frame.
pub(crate) fn foot_rect(o: Pos2) -> Rect {
    span(o, 143.0, 653.0, 402.0, 832.0)
}

pub(crate) fn close_rect(o: Pos2) -> Rect {
    span(o, 492.0, 0.0, 544.0, 40.0)
}

/// Draws the window. `reduction` is the gain reduction in dB.
#[allow(clippy::too_many_arguments)]
pub(crate) fn window(
    ctx: &egui::Context,
    insert: &Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    id: egui::Id,
    reduction: f32,
) -> Outcome {
    let mut edited = *insert;
    let mut edits: Vec<Edit> = Vec::new();
    let mut open = true;
    egui::Window::new("vortex")
        .id(id)
        .title_bar(false)
        .resizable(false)
        .default_pos(pos2(70.0, 80.0))
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size(), Sense::hover());
            let o = rect.min;
            paint_pedal(ui, o, rect);
            let g = ui.painter().clone();
            // The values the controls show: a lane that plays, else the setting.
            let value_of = |param: usize| {
                let info = &FxKind::VortexPulse.params()[param];
                let target = AutoTarget::Fx {
                    slot: slot as u8,
                    param: param as u8,
                };
                let played = track.auto.played(target, beat);
                let value = played
                    .map(|n| info.from_norm(n))
                    .unwrap_or(edited.params[param]);
                let locked = played.is_some() || !crate::automation::editable(track, target);
                let automated = !track.auto.lane(target).is_empty();
                (value, locked, automated)
            };
            // The knobs.
            for (i, knob) in KNOBS.iter().enumerate() {
                let info = &FxKind::VortexPulse.params()[knob.param];
                let (value, locked, automated) = value_of(knob.param);
                let change = knob_widget(
                    ui,
                    id.with(("knob", i)),
                    o,
                    i,
                    info,
                    (value, locked, automated),
                );
                if let Some((value, ended)) = change {
                    edits.push(Edit {
                        param: knob.param,
                        value,
                        ended,
                    });
                }
            }
            // The VCA selector.
            let (vca, vca_locked, vca_automated) = value_of(idx::VCA);
            let later = vca >= 0.5;
            let mut pick: Option<f32> = None;
            if !vca_locked {
                let hit = |ui: &mut Ui, name: &str, r: Rect| {
                    ui.interact(r, id.with(name), Sense::click()).clicked()
                };
                if hit(ui, "vca_switch", switch_rect(o)) {
                    pick = Some(if later { 0.0 } else { 1.0 });
                }
                if hit(ui, "vca_left", left_arrow_rect(o))
                    || hit(ui, "vca_1986", label_1986_rect(o))
                {
                    pick = Some(0.0);
                }
                if hit(ui, "vca_right", right_arrow_rect(o))
                    || hit(ui, "vca_later", label_later_rect(o))
                {
                    pick = Some(1.0);
                }
            }
            if let Some(v) = pick {
                edits.push(Edit {
                    param: idx::VCA,
                    value: v,
                    ended: true,
                });
            }
            let shown_later = pick.map_or(later, |v| v >= 0.5);
            paint_selector(&g, o, shown_later, vca_locked, vca_automated);
            // The lamp: on while the pedal is, and lit further as it compresses.
            paint_lamp(&g, o, !edited.bypass, reduction);
            // The footswitch.
            let foot = ui
                .interact(foot_rect(o), id.with("foot"), Sense::click())
                .on_hover_text(crate::i18n::tr("Bypass"));
            if foot.clicked() {
                edited.bypass = !edited.bypass;
            }
            paint_footswitch(&g, o, !edited.bypass, foot.hovered());
            // The close button.
            let close = ui.interact(close_rect(o), id.with("close"), Sense::click());
            let cc = at(o, 516.0, 20.0);
            let tint = if close.hovered() { ICE } else { SOFT };
            for (a, b) in [((-5.0, -5.0), (5.0, 5.0)), ((-5.0, 5.0), (5.0, -5.0))] {
                g.line_segment(
                    [cc + vec2(a.0, a.1), cc + vec2(b.0, b.1)],
                    Stroke::new(1.6, tint),
                );
            }
            if close.on_hover_text(crate::i18n::tr("Close")).clicked() {
                open = false;
            }
        });
    Outcome {
        edited,
        edits,
        open,
    }
}

/// A rounded rectangle filled with a vertical gradient (a strip of quads, one per row).
fn gradient(g: &egui::Painter, rect: Rect, radius: f32, top: Color32, bottom: Color32) {
    let rows = 40usize;
    let mut mesh = Mesh::default();
    let radius = radius.min(rect.height() * 0.5).min(rect.width() * 0.5);
    for i in 0..=rows {
        let t = i as f32 / rows as f32;
        let y = rect.top() + rect.height() * t;
        // How far the corner arcs pull the sides in at this height.
        let from_edge = (y - rect.top()).min(rect.bottom() - y);
        let inset = if from_edge < radius {
            radius
                - (radius * radius - (radius - from_edge).powi(2))
                    .max(0.0)
                    .sqrt()
        } else {
            0.0
        };
        let c = Color32::from_rgba_premultiplied(
            lerp(top.r(), bottom.r(), t),
            lerp(top.g(), bottom.g(), t),
            lerp(top.b(), bottom.b(), t),
            lerp(top.a(), bottom.a(), t),
        );
        mesh.colored_vertex(pos2(rect.left() + inset, y), c);
        mesh.colored_vertex(pos2(rect.right() - inset, y), c);
    }
    for i in 0..rows as u32 {
        let k = 2 * i;
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
    g.add(Shape::mesh(mesh));
}

fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8
}

/// Text with a soft glow behind it.
fn glow_text(
    g: &egui::Painter,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: FontId,
    colour: Color32,
) {
    for (d, a) in [(1.6, 26), (0.9, 40)] {
        for off in [vec2(d, 0.0), vec2(-d, 0.0), vec2(0.0, d), vec2(0.0, -d)] {
            g.text(
                pos + off,
                anchor,
                text,
                font.clone(),
                Color32::from_rgba_unmultiplied(0x58, 0xd2, 0xff, a),
            );
        }
    }
    g.text(pos, anchor, text, font, colour);
}

/// The pedal's body, the glass panel, the labels and the name: everything that does not move.
fn paint_pedal(ui: &Ui, o: Pos2, rect: Rect) {
    let g = ui.painter();
    // The body.
    gradient(
        g,
        rect,
        18.0,
        Color32::from_rgb(0x34, 0x72, 0xb4),
        Color32::from_rgb(0x1e, 0x4a, 0x82),
    );
    g.rect_stroke(
        rect,
        CornerRadius::same(18),
        Stroke::new(1.5, Color32::from_rgb(0x12, 0x30, 0x58)),
        StrokeKind::Inside,
    );
    g.rect_stroke(
        rect.shrink(2.0),
        CornerRadius::same(16),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x9c, 0xcc, 0xff, 70)),
        StrokeKind::Inside,
    );
    // The lower body's side rails.
    for x in [10.0, 534.0] {
        g.line_segment(
            [at(o, x, 500.0), at(o, x, 800.0)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x9c, 0xcc, 0xff, 50)),
        );
    }
    // The glass panel.
    let glass = span(o, 22.0, 20.0, 522.0, 418.0);
    gradient(
        g,
        glass,
        14.0,
        Color32::from_rgb(0x32, 0x5c, 0x90),
        Color32::from_rgb(0x1f, 0x42, 0x70),
    );
    // A diagonal gloss across the top left of the glass.
    g.add(Shape::convex_polygon(
        vec![
            at(o, 30.0, 26.0),
            at(o, 330.0, 26.0),
            at(o, 120.0, 240.0),
            at(o, 30.0, 240.0),
        ],
        Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 12),
        Stroke::NONE,
    ));
    g.rect_stroke(
        glass,
        CornerRadius::same(14),
        Stroke::new(1.6, Color32::from_rgba_unmultiplied(0x8f, 0xd4, 0xff, 170)),
        StrokeKind::Inside,
    );
    for (x, y) in [(47.0, 45.0), (497.0, 45.0), (33.0, 832.0), (511.0, 832.0)] {
        screw(g, at(o, x, y));
    }
    // CHECK and the circuit-like brackets beside it.
    g.text(
        at(o, 272.0, 40.0),
        Align2::CENTER_CENTER,
        "CHECK",
        FontId::proportional(10.0),
        ICE,
    );
    for sign in [-1.0f32, 1.0] {
        let x0 = 272.0 + sign * 84.0;
        let pts = vec![
            at(o, x0, 72.0),
            at(o, x0 + sign * 22.0, 72.0),
            at(o, x0 + sign * 38.0, 60.0),
            at(o, x0 + sign * 62.0, 60.0),
        ];
        g.add(Shape::line(pts, Stroke::new(1.6, CYAN)));
    }
    // The knobs' labels and ends.
    for (i, knob) in KNOBS.iter().enumerate() {
        g.text(
            at(o, knob.x, 140.0),
            Align2::CENTER_CENTER,
            knob.label,
            FontId::proportional(13.5),
            ICE,
        );
        g.text(
            at(o, knob.x - 38.0, 285.0),
            Align2::CENTER_CENTER,
            knob.ends.0,
            FontId::proportional(8.4),
            SOFT,
        );
        g.text(
            at(o, knob.x + 38.0, 285.0),
            Align2::CENTER_CENTER,
            knob.ends.1,
            FontId::proportional(8.4),
            SOFT,
        );
        g.circle_filled(at(o, knob.x, 285.0), 1.2, FAINT);
        let _ = i;
    }
    // The Output / Input strip.
    let strip = span(o, 22.0, 435.0, 522.0, 475.0);
    gradient(
        g,
        strip,
        8.0,
        Color32::from_rgb(0x2b, 0x55, 0x8c),
        Color32::from_rgb(0x1b, 0x3c, 0x6a),
    );
    g.rect_stroke(
        strip,
        CornerRadius::same(8),
        Stroke::new(1.2, Color32::from_rgba_unmultiplied(0x8f, 0xd4, 0xff, 150)),
        StrokeKind::Inside,
    );
    g.text(
        at(o, 75.0, 455.0),
        Align2::LEFT_CENTER,
        "OUTPUT",
        FontId::proportional(13.5),
        ICE,
    );
    g.text(
        at(o, 470.0, 455.0),
        Align2::RIGHT_CENTER,
        "INPUT",
        FontId::proportional(13.5),
        ICE,
    );
    double_chevron(g, at(o, 46.0, 455.0), -1.0);
    double_chevron(g, at(o, 498.0, 455.0), 1.0);
    // The name.
    let title = FontId::proportional(40.0);
    let ink = Color32::from_rgb(0xea, 0xf6, 0xff);
    glow_text(
        g,
        at(o, 272.0, 537.0),
        Align2::CENTER_CENTER,
        "VORTEX PULSE",
        title.clone(),
        ink,
    );
    // Passes a little to each side make the strokes heavier.
    for off in [vec2(0.8, 0.0), vec2(-0.8, 0.0), vec2(0.0, 0.8)] {
        g.text(
            at(o, 272.0, 537.0) + off,
            Align2::CENTER_CENTER,
            "VORTEX PULSE",
            title.clone(),
            ink,
        );
    }
    let plate = span(o, 58.0, 585.0, 487.0, 616.0);
    g.rect_filled(
        plate,
        CornerRadius::same(6),
        Color32::from_rgb(0x1a, 0x3a, 0x66),
    );
    g.rect_stroke(
        plate,
        CornerRadius::same(6),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x8f, 0xd4, 0xff, 110)),
        StrokeKind::Inside,
    );
    g.text(
        plate.center(),
        Align2::CENTER_CENTER,
        "COMPRESSION SUSTAINER",
        FontId::proportional(12.0),
        Color32::from_rgb(0xd4, 0xea, 0xff),
    );
}

/// A screw head with its slot.
fn screw(g: &egui::Painter, c: Pos2) {
    g.circle_filled(c + vec2(0.0, 0.8), 6.4, Color32::from_black_alpha(90));
    g.circle_filled(c, 6.0, Color32::from_rgb(0x8c, 0x98, 0xa6));
    g.circle_filled(
        c + vec2(-1.0, -1.2),
        4.0,
        Color32::from_rgb(0xb4, 0xbf, 0xcb),
    );
    g.circle_stroke(
        c,
        6.0,
        Stroke::new(1.0, Color32::from_rgb(0x4a, 0x56, 0x64)),
    );
    g.line_segment(
        [c + vec2(-3.4, 2.4), c + vec2(3.4, -2.4)],
        Stroke::new(1.4, Color32::from_rgb(0x4a, 0x56, 0x64)),
    );
}

/// Two chevrons pointing the same way, in cyan.
fn double_chevron(g: &egui::Painter, c: Pos2, dir: f32) {
    for k in [-4.0f32, 3.0] {
        let x = c.x - k * dir.signum();
        let pts = vec![
            pos2(x - 3.5 * dir, c.y - 6.5),
            pos2(x + 3.5 * dir, c.y),
            pos2(x - 3.5 * dir, c.y + 6.5),
        ];
        for (w, a) in [(5.0, 34), (2.4, 255)] {
            g.add(Shape::line(
                pts.clone(),
                Stroke::new(w, Color32::from_rgba_unmultiplied(0x58, 0xd2, 0xff, a)),
            ));
        }
    }
}

/// One knob: the ring with its lit arc, the knurled metal knob and its pointer, and the
/// gestures. Returns a change of the value, and whether the gesture ended.
fn knob_widget(
    ui: &mut Ui,
    id: egui::Id,
    o: Pos2,
    i: usize,
    info: &ParamInfo,
    (value, locked, automated): (f32, bool, bool),
) -> Option<(f32, bool)> {
    let c = knob_center(o, i);
    let hit = Rect::from_center_size(c, vec2(66.0, 66.0));
    let response = ui.interact(hit, id, Sense::click_and_drag());
    let mut change = None;
    if !locked {
        let norm = info.to_norm(value);
        if response.dragged() {
            let per_point = if ui.input(|inp| inp.modifiers.shift) {
                0.0012
            } else {
                0.006
            };
            let n = (norm - response.drag_delta().y * per_point).clamp(0.0, 1.0);
            change = Some((info.from_norm(n), false));
        } else if response.drag_stopped() {
            change = Some((value, true));
        } else if response.double_clicked() {
            change = Some((info.default, true));
        } else if response.hovered() {
            let wheel = ui.input(|inp| inp.smooth_scroll_delta.y);
            if wheel != 0.0 {
                let n = (norm + wheel * 0.0015).clamp(0.0, 1.0);
                change = Some((info.from_norm(n), true));
            }
        }
    }
    let shown = change.map_or(value, |(v, _)| v);
    paint_knob(
        ui.painter(),
        c,
        info.to_norm(shown),
        response.hovered() || response.dragged(),
        locked,
    );
    if automated {
        ui.painter()
            .circle_filled(c + vec2(-27.0, -27.0), 2.4, CYAN);
    }
    response.on_hover_text(format!("{} {:.1}", KNOBS[i].label, shown));
    change
}

/// The knob: a ring whose lit arc grows with the value, and the knurled metal knob.
fn paint_knob(g: &egui::Painter, c: Pos2, norm: f32, lit: bool, locked: bool) {
    let ring = 32.0;
    let from = -225f32.to_radians();
    let to = (-225.0 + 270.0 * norm.clamp(0.0, 1.0)).to_radians();
    let arc = |a: f32, b: f32, w: f32, colour: Color32| {
        let n = 48;
        let pts: Vec<Pos2> = (0..=n)
            .map(|k| {
                let t = a + (b - a) * k as f32 / n as f32;
                c + vec2(t.cos(), t.sin()) * ring
            })
            .collect();
        g.add(Shape::line(pts, Stroke::new(w, colour)));
    };
    arc(
        from,
        45f32.to_radians(),
        2.4,
        Color32::from_rgba_unmultiplied(0x2c, 0x62, 0x92, 140),
    );
    let accent = if locked {
        Color32::from_rgb(0x6c, 0x9a, 0xbc)
    } else {
        CYAN
    };
    if norm > 0.002 {
        arc(
            from,
            to,
            9.0,
            Color32::from_rgba_unmultiplied(0x58, 0xd2, 0xff, if lit { 46 } else { 28 }),
        );
        arc(from, to, 3.2, accent);
    }
    // The two ends of the ring.
    for a in [from, 45f32.to_radians()] {
        g.circle_filled(c + vec2(a.cos(), a.sin()) * ring, 1.8, accent);
    }
    // The body: a shadow, the knurled edge (a ring of teeth) and the brushed face.
    g.circle_filled(c + vec2(0.0, 2.0), 27.0, Color32::from_black_alpha(100));
    let teeth = 40;
    let rim: Vec<Pos2> = (0..teeth * 2)
        .map(|k| {
            let a = k as f32 / (teeth * 2) as f32 * std::f32::consts::TAU;
            let r = if k % 2 == 0 { 25.5 } else { 24.0 };
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    g.add(Shape::convex_polygon(
        rim,
        Color32::from_rgb(0x8a, 0x93, 0x9e),
        Stroke::new(1.0, Color32::from_rgb(0x3d, 0x46, 0x52)),
    ));
    for (r, col, off) in [
        (22.0, 0x6a, 0.0),
        (20.0, 0x80, 0.5),
        (17.0, 0x96, 1.0),
        (13.0, 0xad, 1.6),
        (8.0, 0xc2, 2.2),
        (4.0, 0xd6, 2.8),
    ] {
        g.circle_filled(
            c + vec2(-off * 0.5, -off),
            r,
            Color32::from_rgb(col, col + 6, col + 14),
        );
    }
    g.circle_stroke(
        c,
        22.5,
        Stroke::new(
            1.0,
            if lit {
                Color32::from_rgb(0xc4, 0xe6, 0xff)
            } else {
                Color32::from_rgb(0x58, 0x62, 0x70)
            },
        ),
    );
    // The pointer, a lit ridge from the middle towards the edge.
    let d = vec2(to.cos(), to.sin());
    g.line_segment(
        [c + d * 8.0, c + d * 21.0],
        Stroke::new(5.0, Color32::from_rgba_unmultiplied(0x58, 0xd2, 0xff, 40)),
    );
    g.line_segment(
        [c + d * 8.0, c + d * 21.0],
        Stroke::new(2.4, Color32::from_rgb(0xea, 0xf8, 0xff)),
    );
}

/// The VCA selector: its panel, the two labels, the switch, and the arrows beside it.
fn paint_selector(g: &egui::Painter, o: Pos2, later: bool, locked: bool, automated: bool) {
    let panel = span(o, 148.0, 312.0, 395.0, 405.0);
    g.rect_filled(
        panel,
        CornerRadius::same(14),
        Color32::from_rgba_unmultiplied(0x10, 0x2c, 0x52, 150),
    );
    g.rect_stroke(
        panel,
        CornerRadius::same(14),
        Stroke::new(1.3, Color32::from_rgba_unmultiplied(0x8f, 0xd4, 0xff, 170)),
        StrokeKind::Inside,
    );
    g.text(
        at(o, 272.0, 332.0),
        Align2::CENTER_CENTER,
        "VCA SELECTOR",
        FontId::proportional(10.4),
        ICE,
    );
    // The lines that run out from the arrows.
    for (x0, x1) in [(86.0, 130.0), (414.0, 458.0)] {
        g.line_segment(
            [at(o, x0, SWITCH_Y), at(o, x1, SWITCH_Y)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x58, 0xd2, 0xff, 110)),
        );
    }
    double_chevron(g, at(o, 152.0, SWITCH_Y), -1.0);
    double_chevron(g, at(o, 392.0, SWITCH_Y), 1.0);
    let name_font = FontId::proportional(10.0);
    let on = |lit: bool| if lit { ICE } else { FAINT };
    g.text(
        at(o, 208.0, SWITCH_Y),
        Align2::CENTER_CENTER,
        VCA_NAMES[0],
        name_font.clone(),
        on(!later),
    );
    g.text(
        at(o, 336.0, SWITCH_Y),
        Align2::CENTER_CENTER,
        VCA_NAMES[1].to_uppercase(),
        name_font,
        on(later),
    );
    // The switch: a track with a wave on its right half, and the handle.
    let track = span(o, 240.0, SWITCH_Y - 13.0, 302.0, SWITCH_Y + 13.0);
    g.rect_filled(
        track,
        CornerRadius::same(255),
        Color32::from_rgb(0x13, 0x2e, 0x54),
    );
    g.rect_stroke(
        track,
        CornerRadius::same(255),
        Stroke::new(1.2, if locked { FAINT } else { CYAN }),
        StrokeKind::Inside,
    );
    let wave: Vec<Pos2> = (0..=16)
        .map(|k| {
            let t = k as f32 / 16.0;
            pos2(
                track.left() + track.width() * (0.56 + 0.34 * t),
                track.center().y - (t * std::f32::consts::TAU * 1.5).sin() * 3.4,
            )
        })
        .collect();
    g.add(Shape::line(wave, Stroke::new(1.3, CYAN)));
    let hx = if later {
        track.right() - track.height() * 0.5 - 2.0
    } else {
        track.left() + track.height() * 0.5 + 2.0
    };
    let handle = Rect::from_center_size(pos2(hx, track.center().y), vec2(14.0, 14.5));
    g.rect_filled(
        handle,
        CornerRadius::same(4),
        Color32::from_rgb(0xc8, 0xd2, 0xdc),
    );
    g.rect_stroke(
        handle,
        CornerRadius::same(4),
        Stroke::new(1.0, Color32::from_rgb(0x58, 0x64, 0x72)),
        StrokeKind::Inside,
    );
    for dx in [-2.5, 0.0, 2.5] {
        g.line_segment(
            [
                pos2(hx + dx, handle.top() + 3.5),
                pos2(hx + dx, handle.bottom() - 3.5),
            ],
            Stroke::new(1.0, Color32::from_rgb(0x70, 0x7c, 0x8a)),
        );
    }
    if automated {
        g.circle_filled(at(o, 262.0, 326.0), 2.4, CYAN);
    }
    // The model year under the plate, and rules each side of it.
    let year = if later { "LATER" } else { "1986" };
    g.text(
        at(o, 272.0, 630.0),
        Align2::CENTER_CENTER,
        year,
        FontId::proportional(9.0),
        FAINT,
    );
    for (x0, x1) in [(196.0, 244.0), (300.0, 348.0)] {
        g.line_segment(
            [at(o, x0, 630.0), at(o, x1, 630.0)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x8f, 0xd4, 0xff, 80)),
        );
    }
}

/// The lamp under CHECK: a row of nine segments. The first shows the pedal is on, and the rest
/// light as the gain reduction grows.
fn paint_lamp(g: &egui::Painter, o: Pos2, on: bool, reduction: f32) {
    let pill = span(o, 190.0, 58.0, 355.0, 86.0);
    g.rect_filled(
        pill,
        CornerRadius::same(255),
        Color32::from_rgb(0x12, 0x2c, 0x50),
    );
    g.rect_stroke(
        pill,
        CornerRadius::same(255),
        Stroke::new(1.2, Color32::from_rgba_unmultiplied(0x8f, 0xd4, 0xff, 170)),
        StrokeKind::Inside,
    );
    let lit = if on {
        1 + ((reduction.clamp(0.0, METER_FULL_DB) / METER_FULL_DB) * 8.0).ceil() as usize
    } else {
        0
    };
    for k in 0..9usize {
        let seg = Rect::from_center_size(at(o, 208.0 + k as f32 * 16.8, 72.0), vec2(6.4, 7.6));
        let colour = if k < lit { CYAN } else { CYAN_DIM };
        if k < lit {
            g.rect_filled(
                seg.expand(2.0),
                CornerRadius::same(3),
                Color32::from_rgba_unmultiplied(0x58, 0xd2, 0xff, 40),
            );
        }
        g.rect_filled(seg, CornerRadius::same(2), colour);
    }
}

/// The footswitch: the tread plate in a glass frame, with the brand plate. A cyan glow shows
/// the pedal is on.
fn paint_footswitch(g: &egui::Painter, o: Pos2, on: bool, hover: bool) {
    let frame = foot_rect(o);
    if on {
        for (grow, a) in [(8.0, 14), (5.0, 24), (2.5, 40)] {
            g.rect_stroke(
                frame.expand(grow),
                CornerRadius::same(24),
                Stroke::new(2.5, Color32::from_rgba_unmultiplied(0x58, 0xd2, 0xff, a)),
                StrokeKind::Outside,
            );
        }
    }
    gradient(
        g,
        frame,
        20.0,
        Color32::from_rgb(0x56, 0x86, 0xb6),
        Color32::from_rgb(0x2a, 0x56, 0x8c),
    );
    g.rect_stroke(
        frame,
        CornerRadius::same(20),
        Stroke::new(
            1.5,
            Color32::from_rgba_unmultiplied(0xc4, 0xe6, 0xff, if hover { 220 } else { 160 }),
        ),
        StrokeKind::Inside,
    );
    let plate = span(o, 158.0, 668.0, 387.0, 818.0);
    gradient(
        g,
        plate,
        16.0,
        Color32::from_rgb(0x4a, 0x56, 0x64),
        Color32::from_rgb(0x2c, 0x36, 0x42),
    );
    // The tread: crossed diagonal lines.
    let pg = g.with_clip_rect(plate.shrink(1.0));
    let step = 7.5;
    let mut x = plate.left() - plate.height();
    while x < plate.right() + plate.height() {
        pg.line_segment(
            [
                pos2(x, plate.bottom()),
                pos2(x + plate.height(), plate.top()),
            ],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0xa8, 0xb8, 0xc8, 60)),
        );
        pg.line_segment(
            [
                pos2(x, plate.top()),
                pos2(x + plate.height(), plate.bottom()),
            ],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x10, 0x18, 0x22, 90)),
        );
        x += step;
    }
    g.rect_stroke(
        plate,
        CornerRadius::same(16),
        Stroke::new(1.2, Color32::from_rgb(0x1a, 0x22, 0x2e)),
        StrokeKind::Inside,
    );
    // The brand plate.
    let brand = span(o, 170.0, 722.0, 375.0, 768.0);
    gradient(
        g,
        brand,
        6.0,
        Color32::from_rgb(0x3a, 0x6a, 0x9a),
        Color32::from_rgb(0x24, 0x4a, 0x78),
    );
    g.rect_stroke(
        brand,
        CornerRadius::same(6),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(0xc4, 0xe6, 0xff, 120)),
        StrokeKind::Inside,
    );
    g.text(
        brand.center(),
        Align2::CENTER_CENTER,
        "PRO WAVE",
        FontId::proportional(18.0),
        Color32::from_rgb(0xe8, 0xf4, 0xff),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_keeps_the_designs_proportions() {
        let s = size();
        assert!((s.x / s.y - DESIGN_W / DESIGN_H).abs() < 1e-3);
        assert!((s.x - 340.0).abs() < 1e-3 && (s.y - 540.0).abs() < 1e-3);
        let o = pos2(5.0, 7.0);
        // The four knobs sit in a row inside the glass, in the order of the pedal.
        let xs: Vec<f32> = (0..4).map(|i| knob_center(o, i).x).collect();
        assert!(xs.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(
            (0..4).map(knob_param).collect::<Vec<_>>(),
            [idx::LEVEL, idx::TONE, idx::ATTACK, idx::SUSTAIN]
        );
        // Every control has room of its own: the hit areas do not overlap.
        let rects = [
            left_arrow_rect(o),
            label_1986_rect(o),
            switch_rect(o),
            label_later_rect(o),
            right_arrow_rect(o),
        ];
        for (a, b) in rects.iter().zip(rects.iter().skip(1)) {
            assert!(!a.intersects(*b), "{a:?} {b:?}");
        }
        assert!(!close_rect(o).intersects(foot_rect(o)));
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;
    use crate::mixer::Meters;
    use crate::model::Project;
    use crate::ui_test::Harness;
    use crate::UiState;
    use egui::PointerButton;
    use prowave_engine::FxKind;

    fn id() -> egui::Id {
        #[allow(deprecated)]
        egui::Id::new(("vortex_window", 0usize, 0usize))
    }

    fn setup() -> (Project, UiState, Harness, Pos2) {
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::VortexPulse)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let mut h = Harness::new(1000.0, 800.0);
        let meters = Meters::default();
        for _ in 0..3 {
            h.frame(vec![], |ui| {
                crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &meters)
            });
        }
        let o = h
            .ctx
            .memory(|m| m.area_rect(id()))
            .expect("the pedal is drawn")
            .min;
        (p, s, h, o)
    }

    fn param(p: &Project, i: usize) -> f32 {
        p.tracks[0].inserts[0].params[i]
    }

    fn click_at(h: &mut Harness, p: &mut Project, s: &mut UiState, at: Pos2) {
        let meters = Meters::default();
        let mut ui = |ui: &mut Ui| crate::fx_ui::show(ui.ctx(), p, s, &meters);
        h.click(at, &mut ui);
    }

    fn drag_knob(h: &mut Harness, p: &mut Project, s: &mut UiState, o: Pos2, i: usize, up: f32) {
        let c = knob_center(o, i);
        let path: Vec<Pos2> = (0..=10)
            .map(|k| c - vec2(0.0, up * k as f32 / 10.0))
            .collect();
        let meters = Meters::default();
        let mut ui = |ui: &mut Ui| crate::fx_ui::show(ui.ctx(), p, s, &meters);
        h.drag(&path, PointerButton::Primary, &mut ui);
    }

    #[test]
    fn every_knob_turns_its_own_pot_only() {
        let defaults = FxKind::VortexPulse.defaults();
        for i in 0..4 {
            let (mut p, mut s, mut h, o) = setup();
            drag_knob(&mut h, &mut p, &mut s, o, i, 60.0);
            let k = knob_param(i);
            assert!(param(&p, k) > defaults[k], "knob {i} turned up");
            for (j, default) in defaults.iter().enumerate().take(idx::COUNT) {
                if j != k {
                    assert_eq!(param(&p, j), *default, "knob {i} moved {j}");
                }
            }
        }
    }

    #[test]
    fn knobs_stay_within_zero_to_ten() {
        let (mut p, mut s, mut h, o) = setup();
        drag_knob(&mut h, &mut p, &mut s, o, 2, 400.0);
        assert!(param(&p, idx::ATTACK) <= 10.0);
        drag_knob(&mut h, &mut p, &mut s, o, 2, -800.0);
        assert!(param(&p, idx::ATTACK) >= 0.0);
    }

    #[test]
    fn double_click_returns_a_knob_to_noon() {
        let (mut p, mut s, mut h, o) = setup();
        drag_knob(&mut h, &mut p, &mut s, o, 3, 80.0);
        assert_ne!(param(&p, idx::SUSTAIN), 5.0);
        let c = knob_center(o, 3);
        let meters = Meters::default();
        let mut ui = |ui: &mut Ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &meters);
        h.click(c, &mut ui);
        h.click(c, &mut ui);
        assert_eq!(param(&p, idx::SUSTAIN), 5.0);
    }

    #[test]
    fn the_vca_selector_switches_between_its_parts() {
        let (mut p, mut s, mut h, o) = setup();
        assert_eq!(param(&p, idx::VCA), 0.0);
        click_at(&mut h, &mut p, &mut s, switch_rect(o).center());
        assert_eq!(param(&p, idx::VCA), 1.0, "the switch goes to Later");
        click_at(&mut h, &mut p, &mut s, left_arrow_rect(o).center());
        assert_eq!(param(&p, idx::VCA), 0.0, "the left arrow goes back to 1986");
        click_at(&mut h, &mut p, &mut s, label_later_rect(o).center());
        assert_eq!(param(&p, idx::VCA), 1.0, "the Later label picks it");
        click_at(&mut h, &mut p, &mut s, label_1986_rect(o).center());
        assert_eq!(param(&p, idx::VCA), 0.0, "and the 1986 label picks it back");
    }

    #[test]
    fn the_footswitch_bypasses_and_the_cross_closes() {
        let (mut p, mut s, mut h, o) = setup();
        click_at(&mut h, &mut p, &mut s, foot_rect(o).center());
        assert!(p.tracks[0].inserts[0].bypass, "the footswitch bypasses");
        click_at(&mut h, &mut p, &mut s, foot_rect(o).center());
        assert!(!p.tracks[0].inserts[0].bypass, "and turns it back on");
        click_at(&mut h, &mut p, &mut s, close_rect(o).center());
        assert!(s.mixer.fx_window.is_none(), "the cross closes the pedal");
    }

    #[test]
    fn a_playing_lane_holds_its_knob() {
        let (mut p, mut s, mut h, o) = setup();
        let target = AutoTarget::Fx {
            slot: 0,
            param: idx::LEVEL as u8,
        };
        p.tracks[0]
            .auto
            .lane_mut(target)
            .push(crate::model::AutoPoint::new(0.0, 0.75));
        p.tracks[0].auto.mode = crate::model::AutoMode::Read;
        let before = param(&p, idx::LEVEL);
        drag_knob(&mut h, &mut p, &mut s, o, 0, 60.0);
        assert_eq!(param(&p, idx::LEVEL), before, "the lane holds the knob");
        drag_knob(&mut h, &mut p, &mut s, o, 1, 60.0);
        assert!(param(&p, idx::TONE) > 5.0, "other knobs still turn");
    }

    #[test]
    fn the_pedal_draws_for_any_setting_and_reduction() {
        let mut p = Project::empty();
        let mut ins = Insert::new(FxKind::VortexPulse);
        ins.params = [f32::NAN; prowave_engine::MAX_FX_PARAMS];
        p.tracks[0].inserts = vec![ins];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let mut h = Harness::new(1000.0, 800.0);
        let mut meters = Meters::default();
        for reduction in [0.0f32, 4.0, 24.0, 99.0, f32::NAN, -3.0] {
            meters.reduction = vec![reduction; 4];
            h.frame(vec![], |ui| {
                crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &meters)
            });
        }
        assert_eq!(s.mixer.fx_window, Some((0, 0)));
    }
}

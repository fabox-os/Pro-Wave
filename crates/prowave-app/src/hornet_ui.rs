//! The Hornet Compressor's window (Logic: the Compressor's plug-in window, Vintage FET).
//!
//! Its own faceplate instead of the generic effect window: a title bar with the logo, the
//! strip's name and the effect's name; the Dynamics breadcrumb with Bypass and Reset; the
//! compression curve with the threshold marker and the gain reduction in a segmented meter;
//! and the seven dials in three groups (Input & Drive, Dynamics & Timing, Output & Stereo).
//!
//! Everything is laid out on the 1024 x 725 grid of the design and scaled to the window, so the
//! parts keep their proportions. Every dial is automatable like the generic windows' (its
//! lane's value shows while one plays), turns by dragging up and down (Shift for fine steps),
//! and goes back to its default with a double-click. Ratio steps through its five settings,
//! and Stereo Link is a switch: a click flips it.

use crate::fx_ui::Edit;
use crate::model::{AutoTarget, Insert, Track};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui,
};
use prowave_engine::hornet::{idx, static_out_db, THRESHOLD_DB};
use prowave_engine::{FxKind, ParamInfo};

/// Points per design unit: the window is 640 points wide.
const S: f32 = 0.625;
const DESIGN_W: f32 = 1024.0;
const DESIGN_H: f32 = 725.0;
/// The design height of the title bar and the breadcrumb row, which stay when it is folded.
const FOLDED_H: f32 = 148.0;

const AMBER: Color32 = Color32::from_rgb(0xf5, 0xb0, 0x42);
const AMBER_HOT: Color32 = Color32::from_rgb(0xe2, 0x58, 0x2a);
const BODY: Color32 = Color32::from_rgb(0x15, 0x17, 0x1b);
const BAR: Color32 = Color32::from_rgb(0x1b, 0x1d, 0x22);
const PANEL: Color32 = Color32::from_rgb(0x1a, 0x1c, 0x21);
const WELL: Color32 = Color32::from_rgb(0x0f, 0x10, 0x14);
const EDGE: Color32 = Color32::from_rgb(0x2c, 0x2f, 0x36);
const EDGE_LIGHT: Color32 = Color32::from_rgb(0x44, 0x48, 0x50);
const TEXT: Color32 = Color32::from_rgb(0xee, 0xec, 0xe6);
const SOFT: Color32 = Color32::from_rgb(0xb4, 0xb8, 0xc0);
const FAINT: Color32 = Color32::from_rgb(0x6d, 0x72, 0x7c);

/// A dial of the faceplate: its parameter, its label and where it sits (design units).
struct Dial {
    param: usize,
    label: &'static str,
    x: f32,
}

const DIALS: [Dial; 7] = [
    Dial {
        param: idx::INPUT,
        label: "INPUT",
        x: 96.0,
    },
    Dial {
        param: idx::MIX,
        label: "MIX",
        x: 214.0,
    },
    Dial {
        param: idx::ATTACK,
        label: "ATTACK",
        x: 358.0,
    },
    Dial {
        param: idx::RELEASE,
        label: "RELEASE",
        x: 497.0,
    },
    Dial {
        param: idx::RATIO,
        label: "RATIO",
        x: 636.0,
    },
    Dial {
        param: idx::OUTPUT,
        label: "OUTPUT",
        x: 808.0,
    },
    Dial {
        param: idx::LINK,
        label: "STEREO LINK",
        x: 927.0,
    },
];
const DIAL_Y: f32 = 572.0;

/// The three groups: title, body span, and the span of the tab that carries the title.
const GROUPS: [(&str, f32, f32, f32, f32); 3] = [
    ("INPUT & DRIVE", 28.0, 283.0, 48.0, 262.0),
    ("DYNAMICS & TIMING", 305.0, 718.0, 392.0, 630.0),
    ("OUTPUT & STEREO", 740.0, 996.0, 760.0, 975.0),
];

/// How a dial turns.
#[derive(Clone, Copy, PartialEq)]
enum Turn {
    Smooth,
    /// Whole numbers: Ratio's five settings.
    Steps,
    /// Off or on: Stereo Link.
    Switch,
}

fn turn_of(param: usize) -> Turn {
    match param {
        idx::RATIO => Turn::Steps,
        idx::LINK => Turn::Switch,
        _ => Turn::Smooth,
    }
}

/// A point of the design grid, in points, for a window whose top left is `o`.
fn at(o: Pos2, x: f32, y: f32) -> Pos2 {
    o + vec2(x * S, y * S)
}

fn span(o: Pos2, x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
    Rect::from_min_max(at(o, x0, y0), at(o, x1, y1))
}

/// The window's size in points, whole or folded.
pub(crate) fn size(folded: bool) -> egui::Vec2 {
    vec2(DESIGN_W * S, if folded { FOLDED_H } else { DESIGN_H } * S)
}

/// The place of dial `i` (0 to 6, in the order of [`DIALS`]) for a window at `o`.
pub(crate) fn dial_center(o: Pos2, i: usize) -> Pos2 {
    at(o, DIALS[i].x, DIAL_Y)
}

/// The parameter dial `i` sets.
#[cfg(test)]
pub(crate) fn dial_param(i: usize) -> usize {
    DIALS[i].param
}

pub(crate) fn bypass_rect(o: Pos2) -> Rect {
    span(o, 813.0, 94.0, 903.0, 124.0)
}

pub(crate) fn reset_rect(o: Pos2) -> Rect {
    span(o, 918.0, 94.0, 996.0, 124.0)
}

pub(crate) fn close_rect(o: Pos2) -> Rect {
    span(o, 960.0, 14.0, 1012.0, 62.0)
}

pub(crate) fn fold_rect(o: Pos2) -> Rect {
    span(o, 66.0, 14.0, 104.0, 62.0)
}

/// What the window asks of its caller.
pub(crate) struct Outcome {
    pub edited: Insert,
    pub edits: Vec<Edit>,
    pub open: bool,
}

/// Draws the window. `title` is the strip's name, `reduction` the gain reduction in dB.
#[allow(clippy::too_many_arguments)]
pub(crate) fn window(
    ctx: &egui::Context,
    insert: &Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    id: egui::Id,
    title: &str,
    reduction: f32,
) -> Outcome {
    let mut edited = *insert;
    let mut edits: Vec<Edit> = Vec::new();
    let mut open = true;
    let fold_id = id.with("folded");
    let mut folded: bool = ctx.data_mut(|d| d.get_temp(fold_id).unwrap_or(false));
    egui::Window::new("hornet")
        .id(id)
        .title_bar(false)
        .resizable(false)
        .default_pos(pos2(70.0, 110.0))
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size(folded), Sense::hover());
            let o = rect.min;
            paint_body(ui, rect, folded);
            if header(ui, o, id, title, folded, &mut edited, &mut folded) {
                open = false;
            }
            if !folded {
                let params = edited.kind.clamp_params(edited.params);
                curve(ui, o, &params, reduction);
                groups(ui, o);
                for (i, dial) in DIALS.iter().enumerate() {
                    let info = &FxKind::FetComp.params()[dial.param];
                    let target = AutoTarget::Fx {
                        slot: slot as u8,
                        param: dial.param as u8,
                    };
                    let played = track.auto.played(target, beat);
                    let value = played
                        .map(|n| info.from_norm(n))
                        .unwrap_or(edited.params[dial.param]);
                    let locked = played.is_some() || !crate::automation::editable(track, target);
                    let automated = !track.auto.lane(target).is_empty();
                    let change = dial_widget(
                        ui,
                        id.with(("dial", i)),
                        o,
                        i,
                        info,
                        value,
                        locked,
                        automated,
                    );
                    if let Some((value, ended)) = change {
                        edits.push(Edit {
                            param: dial.param,
                            value,
                            ended,
                        });
                    }
                }
                let foot = at(o, 37.0, 700.0);
                link_icon(ui, foot);
                ui.painter().text(
                    at(o, 58.0, 700.0),
                    Align2::LEFT_CENTER,
                    "DRAG A KNOB TO ADJUST  ·  DOUBLE-CLICK TO RESET",
                    FontId::proportional(8.6),
                    FAINT,
                );
            }
        });
    ctx.data_mut(|d| d.insert_temp(fold_id, folded));
    Outcome {
        edited,
        edits,
        open,
    }
}

/// The window's body and the lighter title bar.
fn paint_body(ui: &Ui, rect: Rect, folded: bool) {
    let g = ui.painter();
    let o = rect.min;
    g.rect_filled(rect, CornerRadius::same(9), BODY);
    let bar = span(o, 0.0, 0.0, DESIGN_W, 72.0);
    g.rect_filled(
        bar,
        CornerRadius {
            nw: 9,
            ne: 9,
            sw: 0,
            se: 0,
        },
        BAR,
    );
    g.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0, EDGE),
    );
    g.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0, EDGE_LIGHT),
        StrokeKind::Inside,
    );
    if folded {
        return;
    }
    // A hairline above the footer.
    let y = at(o, 0.0, 676.0).y;
    g.line_segment(
        [pos2(rect.left() + 12.0, y), pos2(rect.right() - 12.0, y)],
        Stroke::new(1.0, Color32::from_rgb(0x20, 0x22, 0x27)),
    );
}

/// The title bar and the breadcrumb row. Returns whether the close button was pressed.
fn header(
    ui: &mut Ui,
    o: Pos2,
    id: egui::Id,
    title: &str,
    folded_now: bool,
    edited: &mut Insert,
    folded: &mut bool,
) -> bool {
    let g = ui.painter().clone();
    // The logo: a triangle in a triangle, glowing.
    logo(&g, at(o, 47.0, 40.0), 15.0);
    // The fold chevron.
    let fold = ui.interact(fold_rect(o), id.with("fold"), Sense::click());
    let fc = at(o, 85.0, 38.0);
    let tint = if fold.hovered() { TEXT } else { SOFT };
    let (dx, dy) = (5.0, 3.0);
    let pts = if folded_now {
        vec![
            fc + vec2(-dy, -dx),
            fc + vec2(dy + 0.5, 0.0),
            fc + vec2(-dy, dx),
        ]
    } else {
        vec![
            fc + vec2(-dx, -dy),
            fc + vec2(0.0, dy + 0.5),
            fc + vec2(dx, -dy),
        ]
    };
    g.add(Shape::line(pts, Stroke::new(1.6, tint)));
    if fold.clicked() {
        *folded = !*folded;
    }
    // The title: the strip's name, a dot, and the effect's name in heavier type.
    let big = FontId::proportional(16.0);
    let name = title.to_uppercase();
    let effect = edited.label().to_uppercase();
    let name_w = g.layout_no_wrap(name.clone(), big.clone(), SOFT).size().x;
    let eff_w = g.layout_no_wrap(effect.clone(), big.clone(), TEXT).size().x;
    let gap = 22.0;
    let total = name_w + gap + eff_w;
    let mut x = at(o, 512.0, 0.0).x - total * 0.5;
    let cy = at(o, 0.0, 38.0).y;
    g.text(
        pos2(x, cy),
        Align2::LEFT_CENTER,
        &name,
        big.clone(),
        Color32::from_rgb(0xd4, 0xd7, 0xdc),
    );
    x += name_w + gap * 0.5;
    g.circle_filled(pos2(x, cy), 2.6, AMBER);
    x += gap * 0.5;
    for dx in [0.0, 0.55] {
        g.text(
            pos2(x + dx, cy),
            Align2::LEFT_CENTER,
            &effect,
            big.clone(),
            TEXT,
        );
    }
    // The close button.
    let close = ui.interact(close_rect(o), id.with("close"), Sense::click());
    let cc = at(o, 985.0, 38.0);
    let tint = if close.hovered() { TEXT } else { SOFT };
    for (a, b) in [((-6.0, -6.0), (6.0, 6.0)), ((-6.0, 6.0), (6.0, -6.0))] {
        g.line_segment(
            [cc + vec2(a.0, a.1), cc + vec2(b.0, b.1)],
            Stroke::new(1.6, tint),
        );
    }
    let closed = close.on_hover_text(crate::i18n::tr("Close")).clicked();

    // The breadcrumb.
    let crumb = span(o, 28.0, 92.0, 333.0, 126.0);
    g.rect_filled(crumb, CornerRadius::same(255), PANEL);
    g.rect_stroke(
        crumb,
        CornerRadius::same(255),
        Stroke::new(1.0, EDGE_LIGHT),
        StrokeKind::Inside,
    );
    let small = FontId::proportional(9.4);
    let label = edited.label().to_uppercase();
    let mut x = crumb.left() + 11.0;
    let cy = crumb.center().y;
    for (text, colour) in [
        ("DYNAMICS", AMBER),
        ("//", FAINT),
        (label.as_str(), Color32::from_rgb(0xd4, 0xd7, 0xdc)),
    ] {
        let r = g.text(
            pos2(x, cy),
            Align2::LEFT_CENTER,
            text,
            small.clone(),
            colour,
        );
        x = r.right() + 6.0;
    }
    // Bypass: an amber outline while the effect is on, filled amber while it is bypassed.
    let byp = bypass_rect(o);
    let r = ui.interact(byp, id.with("bypass"), Sense::click());
    let on = edited.bypass;
    g.rect_filled(
        byp,
        CornerRadius::same(255),
        if on {
            AMBER
        } else if r.hovered() {
            Color32::from_rgb(0x3a, 0x2f, 0x1a)
        } else {
            Color32::from_rgb(0x2a, 0x23, 0x16)
        },
    );
    g.rect_stroke(
        byp,
        CornerRadius::same(255),
        Stroke::new(1.2, AMBER),
        StrokeKind::Inside,
    );
    g.text(
        byp.center(),
        Align2::CENTER_CENTER,
        crate::i18n::tr("Bypass").to_uppercase(),
        small.clone(),
        if on { Color32::BLACK } else { AMBER },
    );
    if r.on_hover_text(crate::i18n::tr("Bypass")).clicked() {
        edited.bypass = !edited.bypass;
    }
    // Reset.
    let rst = reset_rect(o);
    let r = ui.interact(rst, id.with("reset"), Sense::click());
    g.rect_filled(
        rst,
        CornerRadius::same(255),
        if r.hovered() {
            Color32::from_rgb(0x27, 0x29, 0x2f)
        } else {
            PANEL
        },
    );
    g.rect_stroke(
        rst,
        CornerRadius::same(255),
        Stroke::new(1.0, EDGE_LIGHT),
        StrokeKind::Inside,
    );
    g.text(
        rst.center(),
        Align2::CENTER_CENTER,
        crate::i18n::tr("Reset").to_uppercase(),
        small,
        SOFT,
    );
    if r.on_hover_text(crate::i18n::tr("Reset")).clicked() {
        edited.params = edited.kind.defaults();
    }
    closed
}

/// The logo: a rounded triangle with a smaller solid one inside it.
fn logo(g: &egui::Painter, c: Pos2, r: f32) {
    let tri = |k: f32| -> Vec<Pos2> {
        (0..3)
            .map(|i| {
                let a = (-90.0 + 120.0 * i as f32).to_radians();
                c + vec2(a.cos(), a.sin()) * r * k + vec2(0.0, r * 0.12)
            })
            .collect()
    };
    for (w, a) in [(7.0, 22), (4.5, 48)] {
        g.add(Shape::closed_line(
            tri(1.0),
            Stroke::new(w, Color32::from_rgba_unmultiplied(0xf5, 0xb0, 0x42, a)),
        ));
    }
    g.add(Shape::closed_line(tri(1.0), Stroke::new(2.2, AMBER)));
    g.add(Shape::convex_polygon(
        tri(0.46),
        Color32::from_rgba_unmultiplied(0xf5, 0xb0, 0x42, 200),
        Stroke::new(1.0, AMBER),
    ));
}

/// A small chain link before the footer's text.
fn link_icon(ui: &Ui, c: Pos2) {
    let g = ui.painter();
    let s = Stroke::new(1.3, FAINT);
    for dx in [-3.2, 3.2] {
        g.rect_stroke(
            Rect::from_center_size(c + vec2(dx, 0.0), vec2(8.0, 5.0)),
            CornerRadius::same(255),
            s,
            StrokeKind::Middle,
        );
    }
}

/// The curve panel: the transfer curve, the threshold marker and the gain reduction meter.
fn curve(ui: &mut Ui, o: Pos2, params: &[f32; prowave_engine::MAX_FX_PARAMS], reduction: f32) {
    let g = ui.painter().clone();
    let panel = span(o, 28.0, 145.0, 996.0, 400.0);
    g.rect_filled(panel, CornerRadius::same(11), WELL);
    g.rect_stroke(
        panel,
        CornerRadius::same(11),
        Stroke::new(1.0, EDGE),
        StrokeKind::Inside,
    );
    let plot = span(o, 46.0, 162.0, 895.0, 380.0);
    let grid = Color32::from_rgb(0x24, 0x27, 0x2d);
    g.rect_stroke(
        plot,
        CornerRadius::same(2),
        Stroke::new(1.0, grid),
        StrokeKind::Inside,
    );
    for k in [0.25f32, 0.5, 0.75] {
        let x = plot.left() + plot.width() * k;
        let y = plot.top() + plot.height() * k;
        g.line_segment(
            [pos2(x, plot.top()), pos2(x, plot.bottom())],
            Stroke::new(1.0, grid),
        );
        g.line_segment(
            [pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(1.0, grid),
        );
    }
    // The unity line, faint.
    g.line_segment(
        [plot.left_bottom(), plot.right_top()],
        Stroke::new(1.0, Color32::from_rgb(0x3a, 0x3d, 0x44)),
    );
    let pg = g.with_clip_rect(plot.expand(1.0));
    let span_db = 60.0;
    let x_of = |db: f32| plot.left() + (db.clamp(-span_db, 0.0) + span_db) / span_db * plot.width();
    let y_of =
        |db: f32| plot.bottom() - (db.clamp(-span_db, 0.0) + span_db) / span_db * plot.height();
    let pts: Vec<Pos2> = (0..=160)
        .map(|i| {
            let x = -span_db + span_db * i as f32 / 160.0;
            pos2(x_of(x), y_of(static_out_db(x, params)))
        })
        .collect();
    // The area under the curve, fading downwards.
    let mut mesh = egui::Mesh::default();
    for p in &pts {
        mesh.colored_vertex(*p, Color32::from_rgba_unmultiplied(0xf5, 0xb0, 0x42, 58));
        mesh.colored_vertex(
            pos2(p.x, plot.bottom()),
            Color32::from_rgba_unmultiplied(0xf5, 0xb0, 0x42, 6),
        );
    }
    for i in 0..pts.len() as u32 - 1 {
        let k = 2 * i;
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
    pg.add(Shape::mesh(mesh));
    // The curve with its glow.
    for (w, a) in [(8.0, 18), (5.0, 40)] {
        pg.add(Shape::line(
            pts.clone(),
            Stroke::new(w, Color32::from_rgba_unmultiplied(0xf5, 0xb0, 0x42, a)),
        ));
    }
    pg.add(Shape::line(pts, Stroke::new(2.2, AMBER)));
    // The threshold: it does not move; Input moves the sound towards it.
    let threshold = THRESHOLD_DB - params[idx::INPUT];
    let tx = x_of(threshold);
    pg.line_segment(
        [pos2(tx, plot.top()), pos2(tx, plot.bottom())],
        Stroke::new(1.6, AMBER),
    );
    let label = format!("{threshold:.0} dB");
    let tag_w = 11.0 + label.len() as f32 * 5.2;
    let mut tag = Rect::from_min_size(pos2(tx + 6.0, plot.top() + 6.0), vec2(tag_w, 17.0));
    if tag.right() > plot.right() - 2.0 {
        tag = tag.translate(vec2(-(tag_w + 12.0), 0.0));
    }
    g.rect_filled(
        tag,
        CornerRadius::same(5),
        Color32::from_rgb(0x33, 0x29, 0x16),
    );
    g.rect_stroke(
        tag,
        CornerRadius::same(5),
        Stroke::new(1.0, Color32::from_rgb(0x7a, 0x5c, 0x26)),
        StrokeKind::Inside,
    );
    g.text(
        tag.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(9.2),
        AMBER,
    );
    // The gain reduction meter: 18 segments, 24 dB at the top, lit from the bottom.
    g.text(
        at(o, 943.0, 172.0),
        Align2::CENTER_CENTER,
        "GR",
        FontId::proportional(9.0),
        FAINT,
    );
    let gr = reduction.clamp(0.0, 24.0);
    let lit = ((gr / 24.0) * 18.0).ceil() as usize;
    for i in 0..18usize {
        let y1 = 355.0 - i as f32 * 9.4;
        let seg = span(o, 930.0, y1 - 6.6, 958.0, y1);
        let colour = if i < lit {
            let t = i as f32 / (lit.max(2) - 1) as f32;
            Color32::from_rgb(
                lerp(AMBER_HOT.r(), AMBER.r(), t),
                lerp(AMBER_HOT.g(), AMBER.g(), t),
                lerp(AMBER_HOT.b(), AMBER.b(), t),
            )
        } else {
            Color32::from_rgb(0x2a, 0x2d, 0x33)
        };
        g.rect_filled(seg, CornerRadius::same(1), colour);
    }
    g.text(
        at(o, 944.0, 376.0),
        Align2::CENTER_CENTER,
        format!("+{gr:.1} dB"),
        FontId::proportional(9.8),
        AMBER,
    );
}

fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8
}

/// The three groups, each with a tab carrying its title.
fn groups(ui: &mut Ui, o: Pos2) {
    let g = ui.painter().clone();
    for (title, x0, x1, t0, t1) in GROUPS {
        let body = span(o, x0, 470.0, x1, 653.0);
        g.rect_filled(body, CornerRadius::same(11), PANEL);
        g.rect_stroke(
            body,
            CornerRadius::same(11),
            Stroke::new(1.0, EDGE),
            StrokeKind::Inside,
        );
        // The tab: a trapezoid sitting on the body's top edge.
        let (top, bottom) = (at(o, 0.0, 424.0).y, at(o, 0.0, 474.0).y);
        let slope = 18.0 * S;
        let (l, r) = (at(o, t0, 0.0).x, at(o, t1, 0.0).x);
        let tab = vec![
            pos2(l - slope, bottom),
            pos2(l + 2.0, top + 3.0),
            pos2(l + 6.0, top),
            pos2(r - 6.0, top),
            pos2(r - 2.0, top + 3.0),
            pos2(r + slope, bottom),
        ];
        g.add(Shape::convex_polygon(tab.clone(), PANEL, Stroke::NONE));
        g.add(Shape::line(tab, Stroke::new(1.0, EDGE)));
        // Hide the body's top edge under the tab.
        g.line_segment(
            [pos2(l - slope + 1.0, bottom), pos2(r + slope - 1.0, bottom)],
            Stroke::new(1.5, PANEL),
        );
        let cx = (l + r) * 0.5;
        let cy = (top + bottom) * 0.5 - 1.0;
        for dx in [0.0, 0.5] {
            g.text(
                pos2(cx + dx, cy),
                Align2::CENTER_CENTER,
                title,
                FontId::proportional(10.4),
                TEXT,
            );
        }
    }
}

/// One dial: its label, the arc and knob, and its value. Returns a change of the value, and
/// whether the gesture ended.
#[allow(clippy::too_many_arguments)]
fn dial_widget(
    ui: &mut Ui,
    id: egui::Id,
    o: Pos2,
    i: usize,
    info: &ParamInfo,
    value: f32,
    locked: bool,
    automated: bool,
) -> Option<(f32, bool)> {
    let dial = &DIALS[i];
    let c = dial_center(o, i);
    let hit = Rect::from_center_size(c, vec2(60.0, 60.0));
    let response = ui.interact(hit, id, Sense::click_and_drag());
    let turn = turn_of(dial.param);
    let mut change = None;
    if !locked {
        let norm = info.to_norm(value);
        // Ratio steps through whole numbers; the pointer travel is kept while it is dragged.
        let raw_id = id.with("raw");
        if response.drag_started() {
            ui.data_mut(|d| d.insert_temp(raw_id, norm));
        }
        if response.dragged() {
            let per_point = sensitivity(turn, ui.input(|inp| inp.modifiers.shift));
            let raw = ui.data(|d| d.get_temp::<f32>(raw_id)).unwrap_or(norm);
            let raw = (raw - response.drag_delta().y * per_point).clamp(0.0, 1.0);
            ui.data_mut(|d| d.insert_temp(raw_id, raw));
            let v = settle(turn, info, info.from_norm(raw));
            change = Some((v, false));
        } else if response.drag_stopped() {
            change = Some((value, true));
        } else if response.double_clicked() {
            change = Some((info.default, true));
        } else if response.clicked() && turn == Turn::Switch {
            change = Some((if value >= 0.5 { 0.0 } else { 1.0 }, true));
        }
    }
    let shown = change.map_or(value, |(v, _)| v);
    let g = ui.painter();
    let tint = if locked { FAINT } else { SOFT };
    g.text(
        at(o, dial.x, 504.0),
        Align2::CENTER_CENTER,
        dial.label,
        FontId::proportional(9.2),
        tint,
    );
    // A stepped dial rests in the middle of its step, so its first setting already shows a
    // little of the arc.
    let norm = if turn == Turn::Steps {
        (shown.round().clamp(info.min, info.max) - info.min + 0.5) / (info.max - info.min + 1.0)
    } else {
        info.to_norm(shown)
    };
    paint_knob(g, c, norm, response.hovered() || response.dragged(), locked);
    if automated {
        g.circle_filled(c + vec2(-24.0, -22.0), 2.4, AMBER);
    }
    let value_text = crate::fx_ui::param_text(FxKind::FetComp, info, shown);
    for dx in [0.0, 0.45] {
        g.text(
            at(o, dial.x, 624.0) + vec2(dx, 0.0),
            Align2::CENTER_CENTER,
            &value_text,
            FontId::proportional(10.2),
            if locked { FAINT } else { TEXT },
        );
    }
    change
}

/// How far a dial turns (of its whole range) for each point the pointer moves; Shift is the
/// fine setting.
fn sensitivity(turn: Turn, fine: bool) -> f32 {
    let normal = match turn {
        Turn::Smooth => 0.006,
        Turn::Steps => 0.012,
        Turn::Switch => 0.02,
    };
    if fine {
        normal * 0.2
    } else {
        normal
    }
}

/// The value a gesture lands on: whole numbers for Ratio, 0 or 1 for Stereo Link.
fn settle(turn: Turn, info: &ParamInfo, v: f32) -> f32 {
    match turn {
        Turn::Smooth => v,
        Turn::Steps => v.round().clamp(info.min, info.max),
        Turn::Switch => {
            if v >= 0.5 {
                1.0
            } else {
                0.0
            }
        }
    }
}

/// A knob with its amber arc: dark metal, a pointer, and a track that fills as it turns up.
fn paint_knob(g: &egui::Painter, c: Pos2, norm: f32, lit: bool, locked: bool) {
    let ring = 25.5;
    let from = -225f32.to_radians();
    let to = (-225.0 + 270.0 * norm.clamp(0.0, 1.0)).to_radians();
    let arc = |a: f32, b: f32, w: f32, colour: Color32| {
        let n = 40;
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
        (45.0f32).to_radians(),
        3.2,
        Color32::from_rgb(0x2c, 0x2a, 0x26),
    );
    let accent = if locked {
        Color32::from_rgb(0x8a, 0x70, 0x42)
    } else {
        AMBER
    };
    if norm > 0.002 {
        arc(
            from,
            to,
            8.0,
            Color32::from_rgba_unmultiplied(0xf5, 0xb0, 0x42, if lit { 40 } else { 22 }),
        );
        arc(from, to, 3.2, accent);
    }
    // The body.
    g.circle_filled(c + vec2(0.0, 1.5), 20.5, Color32::from_black_alpha(110));
    g.circle_filled(c, 19.5, Color32::from_rgb(0x1e, 0x20, 0x25));
    g.circle_filled(
        c + vec2(-1.5, -2.0),
        16.0,
        Color32::from_rgb(0x31, 0x34, 0x3b),
    );
    g.circle_filled(
        c + vec2(-3.0, -4.5),
        8.5,
        Color32::from_rgb(0x3b, 0x3e, 0x46),
    );
    g.circle_stroke(
        c,
        19.5,
        Stroke::new(
            1.0,
            if lit {
                Color32::from_rgb(0x66, 0x6a, 0x73)
            } else {
                Color32::from_rgb(0x4a, 0x4d, 0x55)
            },
        ),
    );
    // The pointer.
    let d = vec2(to.cos(), to.sin());
    g.line_segment([c + d * 5.0, c + d * 16.0], Stroke::new(2.4, accent));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_keeps_the_designs_proportions() {
        let s = size(false);
        assert!((s.x / s.y - DESIGN_W / DESIGN_H).abs() < 1e-3);
        assert!(size(true).y < s.y * 0.3);
        let o = pos2(10.0, 20.0);
        // The first dial sits inside the first group, the last inside the third.
        let first = dial_center(o, 0);
        let last = dial_center(o, 6);
        assert!(first.x > at(o, 28.0, 0.0).x && first.x < at(o, 283.0, 0.0).x);
        assert!(last.x > at(o, 740.0, 0.0).x && last.x < at(o, 996.0, 0.0).x);
        assert_eq!(dial_param(0), idx::INPUT);
        assert_eq!(dial_param(6), idx::LINK);
        // Every parameter has exactly one dial.
        let mut seen = [false; idx::COUNT];
        for i in 0..DIALS.len() {
            seen[dial_param(i)] = true;
        }
        assert!(seen.iter().all(|s| *s));
    }

    #[test]
    fn shift_makes_the_fine_setting() {
        for t in [Turn::Smooth, Turn::Steps, Turn::Switch] {
            assert!(sensitivity(t, true) < sensitivity(t, false) * 0.3);
        }
    }

    #[test]
    fn dials_settle_on_their_own_values() {
        let ratio = &FxKind::FetComp.params()[idx::RATIO];
        assert_eq!(settle(Turn::Steps, ratio, 2.4), 2.0);
        assert_eq!(settle(Turn::Steps, ratio, 9.0), 4.0);
        let link = &FxKind::FetComp.params()[idx::LINK];
        assert_eq!(settle(Turn::Switch, link, 0.49), 0.0);
        assert_eq!(settle(Turn::Switch, link, 0.5), 1.0);
        let input = &FxKind::FetComp.params()[idx::INPUT];
        assert_eq!(settle(Turn::Smooth, input, 3.3), 3.3);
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

    fn id() -> egui::Id {
        #[allow(deprecated)]
        egui::Id::new(("hornet_window", 0usize, 0usize))
    }

    /// A project with a Hornet on the first track's first slot, its window open, and a harness
    /// that has drawn it once. Returns the window's top left.
    fn setup() -> (Project, UiState, Harness, Pos2) {
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::FetComp)];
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
            .expect("the window is drawn")
            .min;
        (p, s, h, o)
    }

    fn param(p: &Project, i: usize) -> f32 {
        p.tracks[0].inserts[0].params[i]
    }

    fn run(
        h: &mut Harness,
        p: &mut Project,
        s: &mut UiState,
        f: impl FnOnce(&mut Harness, &mut dyn FnMut(&mut Ui)),
    ) {
        let meters = Meters::default();
        let mut ui = |ui: &mut Ui| crate::fx_ui::show(ui.ctx(), p, s, &meters);
        f(h, &mut ui);
    }

    /// A drag of dial `i` up by `up` points (down when negative).
    fn turn(h: &mut Harness, p: &mut Project, s: &mut UiState, o: Pos2, i: usize, up: f32) {
        let c = dial_center(o, i);
        let path: Vec<Pos2> = (0..=10)
            .map(|k| c - vec2(0.0, up * k as f32 / 10.0))
            .collect();
        let meters = Meters::default();
        let mut ui = |ui: &mut Ui| crate::fx_ui::show(ui.ctx(), p, s, &meters);
        h.drag(&path, PointerButton::Primary, &mut ui);
    }

    #[test]
    fn every_dial_turns_the_parameter_it_is_named_for() {
        for (i, dial) in DIALS.iter().enumerate() {
            let (mut p, mut s, mut h, o) = setup();
            let before = param(&p, dial.param);
            // Mix and Stereo Link start at the top of their range, so they turn down.
            let info = &FxKind::FetComp.params()[dial.param];
            let down = before > 0.5 * (info.min + info.max);
            turn(
                &mut h,
                &mut p,
                &mut s,
                o,
                i,
                if down { -60.0 } else { 60.0 },
            );
            let after = param(&p, dial.param);
            assert!(
                if down { after < before } else { after > before },
                "{}: {before} -> {after}",
                dial.label
            );
            // Nothing else moved.
            let defaults = FxKind::FetComp.defaults();
            for (k, default) in defaults.iter().enumerate().take(idx::COUNT) {
                if k != dial.param {
                    assert_eq!(param(&p, k), *default, "{} moved {k}", dial.label);
                }
            }
        }
    }

    #[test]
    fn dragging_down_turns_down_and_input_follows_the_pointer() {
        let (mut p, mut s, mut h, o) = setup();
        turn(&mut h, &mut p, &mut s, o, 0, 40.0);
        let up = param(&p, idx::INPUT);
        // 40 points at 0.006 of 48 dB per point: about 11.5 dB.
        assert!((up - 11.5).abs() < 1.5, "{up}");
        turn(&mut h, &mut p, &mut s, o, 0, -40.0);
        assert!(param(&p, idx::INPUT) < 0.5, "{}", param(&p, idx::INPUT));
    }

    #[test]
    fn a_double_click_puts_a_dial_back_to_its_default() {
        let (mut p, mut s, mut h, o) = setup();
        turn(&mut h, &mut p, &mut s, o, 2, 50.0);
        assert_ne!(param(&p, idx::ATTACK), 4.0);
        let c = dial_center(o, 2);
        run(&mut h, &mut p, &mut s, |h, ui| {
            h.click(c, &mut *ui);
            h.click(c, &mut *ui);
        });
        assert_eq!(param(&p, idx::ATTACK), 4.0);
    }

    #[test]
    fn ratio_steps_through_its_five_settings() {
        let (mut p, mut s, mut h, o) = setup();
        let mut seen = std::collections::BTreeSet::new();
        for up in [10.0, 25.0, 45.0, 70.0, 120.0] {
            let (mut p2, mut s2, mut h2, o2) = setup();
            turn(&mut h2, &mut p2, &mut s2, o2, 4, up);
            let v = param(&p2, idx::RATIO);
            assert_eq!(v, v.round(), "whole steps: {v}");
            assert!((0.0..=4.0).contains(&v));
            seen.insert(v as i32);
        }
        assert!(seen.len() >= 4, "{seen:?}");
        assert!(seen.contains(&4), "a long drag reaches All");
        let _ = (&mut p, &mut s, &mut h, o);
    }

    #[test]
    fn stereo_link_is_a_switch() {
        let (mut p, mut s, mut h, o) = setup();
        assert_eq!(param(&p, idx::LINK), 1.0);
        let c = dial_center(o, 6);
        run(&mut h, &mut p, &mut s, |h, ui| h.click(c, ui));
        assert_eq!(param(&p, idx::LINK), 0.0, "a click turns it off");
        run(&mut h, &mut p, &mut s, |h, ui| h.click(c, ui));
        assert_eq!(param(&p, idx::LINK), 1.0, "and on again");
        // Dragging down turns it off, up turns it on.
        turn(&mut h, &mut p, &mut s, o, 6, -60.0);
        assert_eq!(param(&p, idx::LINK), 0.0);
        turn(&mut h, &mut p, &mut s, o, 6, 60.0);
        assert_eq!(param(&p, idx::LINK), 1.0);
    }

    #[test]
    fn bypass_flips_and_reset_restores_every_default() {
        let (mut p, mut s, mut h, o) = setup();
        assert!(!p.tracks[0].inserts[0].bypass);
        run(&mut h, &mut p, &mut s, |h, ui| {
            h.click(bypass_rect(o).center(), ui)
        });
        assert!(p.tracks[0].inserts[0].bypass, "Bypass is on");
        run(&mut h, &mut p, &mut s, |h, ui| {
            h.click(bypass_rect(o).center(), ui)
        });
        assert!(!p.tracks[0].inserts[0].bypass, "and off again");
        for i in 0..DIALS.len() {
            turn(&mut h, &mut p, &mut s, o, i, 30.0);
        }
        assert_ne!(p.tracks[0].inserts[0].params, FxKind::FetComp.defaults());
        run(&mut h, &mut p, &mut s, |h, ui| {
            h.click(reset_rect(o).center(), ui)
        });
        assert_eq!(p.tracks[0].inserts[0].params, FxKind::FetComp.defaults());
    }

    #[test]
    fn the_close_button_closes_and_the_chevron_folds() {
        let (mut p, mut s, mut h, o) = setup();
        let tall = h.ctx.memory(|m| m.area_rect(id())).unwrap().height();
        run(&mut h, &mut p, &mut s, |h, ui| {
            h.click(fold_rect(o).center(), ui)
        });
        let short = h.ctx.memory(|m| m.area_rect(id())).unwrap().height();
        assert!(short < tall * 0.3, "{short} vs {tall}");
        // Folded, the dials are not there to turn.
        let before = param(&p, idx::INPUT);
        turn(&mut h, &mut p, &mut s, o, 0, 40.0);
        assert_eq!(param(&p, idx::INPUT), before);
        run(&mut h, &mut p, &mut s, |h, ui| {
            h.click(fold_rect(o).center(), ui)
        });
        let again = h.ctx.memory(|m| m.area_rect(id())).unwrap().height();
        assert!((again - tall).abs() < 1.0);
        assert!(s.mixer.fx_window.is_some());
        run(&mut h, &mut p, &mut s, |h, ui| {
            h.click(close_rect(o).center(), ui)
        });
        assert!(s.mixer.fx_window.is_none(), "the window closed");
    }

    #[test]
    fn automation_that_plays_locks_its_dial() {
        let (mut p, mut s, mut h, o) = setup();
        // A lane on Input that is being read: its value shows and the dial does not turn.
        let target = AutoTarget::Fx {
            slot: 0,
            param: idx::INPUT as u8,
        };
        p.tracks[0]
            .auto
            .lane_mut(target)
            .push(crate::model::AutoPoint::new(0.0, 0.75));
        p.tracks[0].auto.mode = crate::model::AutoMode::Read;
        let before = param(&p, idx::INPUT);
        turn(&mut h, &mut p, &mut s, o, 0, 40.0);
        assert_eq!(
            param(&p, idx::INPUT),
            before,
            "a playing lane holds the dial"
        );
        // Other dials still turn.
        turn(&mut h, &mut p, &mut s, o, 5, 40.0);
        assert!(param(&p, idx::OUTPUT) > 0.0);
    }

    #[test]
    fn the_window_draws_for_any_setting_and_reduction() {
        let mut p = Project::empty();
        let mut ins = Insert::new(FxKind::FetComp);
        ins.params = [f32::NAN; prowave_engine::MAX_FX_PARAMS];
        p.tracks[0].inserts = vec![ins];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let mut h = Harness::new(1000.0, 800.0);
        let mut meters = Meters::default();
        for reduction in [0.0f32, 3.0, 24.0, 99.0, f32::NAN, -5.0] {
            meters.reduction = vec![reduction; 4];
            h.frame(vec![], |ui| {
                crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &meters)
            });
        }
        assert_eq!(s.mixer.fx_window, Some((0, 0)));
    }
}

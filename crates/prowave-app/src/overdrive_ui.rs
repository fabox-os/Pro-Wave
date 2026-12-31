//! The Overdrive's window (Logic: Overdrive): a tube stomp box in red light on black, with a
//! valve at each side of the waveshaper's curve and the four knobs under it. All knobs are
//! automatable, like the sliders of the other effects.
//!
//! Everything is painted here. Places are given in the design's own units (1635 x 962) and
//! scaled to the screen.

use crate::fx_ui::{knob_text, Edit};
use crate::i18n::tr;
use crate::model::{AutoTarget, Insert, Track};
use crate::painted_panel::{
    self, alpha, bars, editable, lit_to, mix, shown, turn_knob, Bars, Canvas,
};
use egui::epaint::{Mesh, PathStroke};
use egui::text::{LayoutJob, TextFormat};
use egui::{vec2, Align2, Color32, FontId, Pos2, Sense, Shape, Stroke, Ui};
use std::f32::consts::{PI, TAU};

/// The design's size.
const WIDTH: f32 = 1635.0;
const HEIGHT: f32 = 962.0;

/// The knobs' middles across, their shared height, and the width of each one's value field.
const KNOB_X: [f32; 4] = [324.0, 654.0, 988.0, 1317.0];
const KNOB_Y: f32 = 683.0;
const FIELD_W: [f32; 4] = [148.0, 171.0, 157.0, 130.0];

/// The curve's graph: where an input of -1 to 1 and an output of -1 to 1 are drawn.
const PLOT_LEFT: f32 = 213.0;
const PLOT_RIGHT: f32 = 1425.0;
const PLOT_TOP: f32 = 225.0;
const PLOT_BOTTOM: f32 = 485.0;

const RED: Color32 = Color32::from_rgb(0xff, 0x4a, 0x42);
const GLOW: Color32 = Color32::from_rgb(0xff, 0x24, 0x1c);
const HOT: Color32 = Color32::from_rgb(0xff, 0xb4, 0x9c);
const EMBER: Color32 = Color32::from_rgb(0xff, 0x6a, 0x14);
const CREAM: Color32 = Color32::from_rgb(0xf6, 0xf2, 0xf0);

const BARS: Bars = Bars {
    title_x: 258.0,
    title_size: 52.0,
    close_x: 1591.0,
    family: "Drive",
    family_x: 56.0,
    family_y: 127.0,
    accent: RED,
    reset_right: 1592.0,
    reset_width: 141.0,
    bypass_width: 155.0,
    gap: 14.0,
    button_top: 101.0,
    button_bottom: 153.0,
    reset_fill: [
        Color32::from_rgb(0x3a, 0x0f, 0x10),
        Color32::from_rgb(0x58, 0x16, 0x16),
    ],
    reset_ring: Color32::from_rgb(0xff, 0x55, 0x4a),
    bypass_fill: [
        Color32::from_rgb(0x23, 0x1f, 0x20),
        Color32::from_rgb(0x32, 0x2c, 0x2e),
    ],
    bypass_ring: Color32::from_rgb(0x55, 0x4e, 0x50),
};

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// A soft spot of light: an ellipse that is `strength` opaque in the middle and clear at the rim.
pub(crate) fn glow(cv: &Canvas, c: (f32, f32), rx: f32, ry: f32, color: Color32, strength: u8) {
    const SLICES: u32 = 48;
    const RINGS: u32 = 6;
    let mut mesh = Mesh::default();
    for ring in 0..=RINGS {
        let f = ring as f32 / RINGS as f32;
        let a = (f32::from(strength) * (1.0 - f) * (1.0 - f)) as u8;
        for i in 0..SLICES {
            let t = i as f32 / SLICES as f32 * TAU;
            mesh.colored_vertex(
                cv.p(c.0 + rx * f * t.cos(), c.1 + ry * f * t.sin()),
                alpha(color, a),
            );
        }
    }
    for ring in 0..RINGS {
        for i in 0..SLICES {
            let (a, b) = (ring * SLICES + i, ring * SLICES + (i + 1) % SLICES);
            mesh.add_triangle(a, b, a + SLICES);
            mesh.add_triangle(b, b + SLICES, a + SLICES);
        }
    }
    cv.g.add(Shape::mesh(mesh));
}

/// The points of joined cubic Bezier curves.
pub(crate) fn bezier(curves: &[[(f32, f32); 4]]) -> Vec<(f32, f32)> {
    let mut points = Vec::new();
    for c in curves {
        for i in 0..=32 {
            let t = i as f32 / 32.0;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            points.push((
                (0..4).map(|n| w[n] * c[n].0).sum(),
                (0..4).map(|n| w[n] * c[n].1).sum(),
            ));
        }
    }
    points
}

/// A red filament of light along `points`, brightest about `peak` (a design x) and fading over
/// `spread` to each side.
fn beam(cv: &Canvas, points: &[(f32, f32)], peak: f32, spread: f32, strength: f32) {
    let points: Vec<Pos2> = points.iter().map(|(x, y)| cv.p(*x, *y)).collect();
    let peak = cv.p(peak, 0.0).x;
    let spread = (spread * cv.k).max(1.0);
    for (width, a) in [
        (34.0, 7.0),
        (18.0, 14.0),
        (9.0, 36.0),
        (4.2, 150.0),
        (1.6, 255.0),
    ] {
        let core = width < 2.0;
        let stroke = PathStroke::new_uv(width * cv.k, move |_, pos| {
            let d = (pos.x - peak) / spread;
            let lit = (-d * d).exp();
            let color = if core {
                mix(RED, HOT, lit)
            } else {
                mix(rgb(0x9a, 0x0e, 0x0c), GLOW, lit)
            };
            alpha(color, (a * strength * (0.2 + 0.8 * lit)).min(255.0) as u8)
        });
        cv.g.add(Shape::line(points.clone(), stroke));
    }
}

/// The outline of a rounded rectangle, clockwise from the middle of the bottom edge.
pub(crate) fn rounded(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Vec<(f32, f32)> {
    let mut points = Vec::new();
    let mut side = |a: (f32, f32), b: (f32, f32)| {
        for i in 0..=24 {
            let t = i as f32 / 24.0;
            points.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
    };
    // Each edge is cut into pieces so that the light along it can vary.
    let corners = [
        ((x0 + r, y1 - r), PI / 2.0),
        ((x0 + r, y0 + r), PI),
        ((x1 - r, y0 + r), PI * 1.5),
        ((x1 - r, y1 - r), 0.0),
    ];
    let mut from = ((x0 + x1) / 2.0, y1);
    for (centre, start) in corners {
        let at = |a: f32| (centre.0 + r * a.cos(), centre.1 + r * a.sin());
        side(from, at(start));
        for i in 1..12 {
            let p = at(start + PI / 2.0 * i as f32 / 12.0);
            side(p, p);
        }
        from = at(start + PI / 2.0);
    }
    side(from, ((x0 + x1) / 2.0, y1));
    points.dedup();
    points
}

/// A glowing red edge round a rounded rectangle, strongest along the bottom and in the lower
/// corners.
fn red_edge(cv: &Canvas, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, strength: f32) {
    let points: Vec<Pos2> = rounded(x0, y0, x1, y1, r)
        .iter()
        .map(|(x, y)| cv.p(*x, *y))
        .collect();
    let (top, bottom) = (cv.p(x0, y0).y, cv.p(x0, y1).y);
    for (width, a) in [(20.0, 10.0), (11.0, 24.0), (5.5, 66.0), (2.6, 235.0)] {
        let stroke = PathStroke::new_uv(width * cv.k, move |_, pos| {
            let low = ((pos.y - top) / (bottom - top).max(1.0)).clamp(0.0, 1.0);
            let shine = 0.45 + 0.55 * low * low;
            let color = mix(rgb(0xb8, 0x26, 0x24), RED, low);
            alpha(color, (a * strength * shine).min(255.0) as u8)
        });
        cv.g.add(Shape::line(points.clone(), stroke));
    }
}

/// A rectangle shaded from `top` to `bottom`, its corners cut round.
fn shaded(cv: &Canvas, rect: [f32; 4], radius: f32, top: Color32, bottom: Color32) {
    let [x0, y0, x1, y1] = rect;
    let mut mesh = Mesh::default();
    let shade = |y: f32| mix(top, bottom, (y - y0) / (y1 - y0));
    let middle = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    mesh.colored_vertex(cv.p(middle.0, middle.1), shade(middle.1));
    let points = rounded(x0, y0, x1, y1, radius);
    for (x, y) in &points {
        mesh.colored_vertex(cv.p(*x, *y), shade(*y));
    }
    let n = points.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    cv.g.add(Shape::mesh(mesh));
}

/// The background, the title bar's ribbon of light and the two marks beside the title.
fn backdrop(cv: &Canvas) {
    cv.fill(cv.r(0.0, 0.0, WIDTH, HEIGHT), 24.0, rgb(0x11, 0x0e, 0x0f));
    cv.fill(cv.r(0.0, 0.0, WIDTH, 87.0), 24.0, rgb(0x0e, 0x0a, 0x0b));
    cv.fill(cv.r(0.0, 40.0, WIDTH, 87.0), 0.0, rgb(0x0e, 0x0a, 0x0b));
    cv.fill(cv.r(0.0, 88.0, WIDTH, 165.0), 0.0, rgb(0x13, 0x10, 0x11));

    // The ribbon rising across the title bar.
    glow(cv, (1200.0, 24.0), 300.0, 46.0, GLOW, 52);
    let ribbon = bezier(&[
        [(760.0, 86.0), (930.0, 86.0), (1020.0, 54.0), (1120.0, 28.0)],
        [(1120.0, 28.0), (1200.0, 8.0), (1270.0, 8.0), (1350.0, 18.0)],
        [
            (1350.0, 18.0),
            (1430.0, 28.0),
            (1480.0, 52.0),
            (1550.0, 72.0),
        ],
    ]);
    beam(cv, &ribbon, 1110.0, 240.0, 1.0);
    let veil = bezier(&[[(800.0, 86.0), (1010.0, 80.0), (1050.0, 6.0), (1340.0, 8.0)]]);
    beam(cv, &veil, 1150.0, 150.0, 0.45);
    cv.line((0.0, 87.0), (WIDTH, 87.0), 2.0, rgb(0x34, 0x26, 0x28));
    let under_bar = bezier(&[[(600.0, 87.0), (800.0, 87.0), (1000.0, 87.0), (1200.0, 87.0)]]);
    beam(cv, &under_bar, 880.0, 110.0, 0.7);
    cv.line((0.0, 165.0), (WIDTH, 165.0), 2.0, rgb(0x2c, 0x25, 0x27));
    cv.outline(
        cv.r(1.0, 1.0, WIDTH - 1.0, HEIGHT - 1.0),
        24.0,
        2.0,
        rgb(0x2a, 0x22, 0x24),
    );

    valve(cv, 96.0, 10.0, 0.32);

    // A pulse of signal.
    let pulse = bezier(&[
        [(157.0, 44.0), (163.0, 44.0), (168.0, 44.0), (173.0, 43.0)],
        [(173.0, 43.0), (183.0, 41.0), (185.0, 27.0), (193.0, 27.0)],
        [(193.0, 27.0), (201.0, 27.0), (204.0, 56.0), (212.0, 56.0)],
        [(212.0, 56.0), (218.0, 56.0), (217.0, 43.0), (224.0, 43.0)],
        [(224.0, 43.0), (228.0, 43.0), (231.0, 43.0), (235.0, 43.0)],
    ]);
    let pulse: Vec<Pos2> = pulse.iter().map(|(x, y)| cv.p(*x, *y)).collect();
    for (width, color) in [(12.0, alpha(GLOW, 30)), (7.0, alpha(GLOW, 70)), (3.4, RED)] {
        cv.g.add(Shape::line(pulse.clone(), Stroke::new(width * cv.k, color)));
    }
}

/// A glowing vacuum tube whose middle is at `x` and whose tip is at `top`; `s` is its size (1
/// for the tubes beside the graph, 216 units tall).
fn valve(cv: &Canvas, x: f32, top: f32, s: f32) {
    let at = |dx: f32, dy: f32| (x + dx * s, top + dy * s);
    let point = |dx: f32, dy: f32| {
        let (px, py) = at(dx, dy);
        cv.p(px, py)
    };
    let area = |x0: f32, y0: f32, x1: f32, y1: f32| {
        let (a, b) = (at(x0, y0), at(x1, y1));
        cv.r(a.0, a.1, b.0, b.1)
    };
    let line = |a: (f32, f32), b: (f32, f32), w: f32, c: Color32| {
        cv.line(at(a.0, a.1), at(b.0, b.1), w * s, c);
    };
    let light = |c: (f32, f32), rx: f32, ry: f32, color: Color32, strength: u8| {
        glow(cv, at(c.0, c.1), rx * s, ry * s, color, strength);
    };

    light((0.0, 125.0), 92.0, 136.0, GLOW, 115);

    // The glass: straight sides under a dome, with a nipple on top.
    let mut glass = vec![point(-39.0, 182.0), point(-39.0, 62.0)];
    for i in 0..=20 {
        let a = PI + PI * i as f32 / 20.0;
        glass.push(point(39.0 * a.cos(), 62.0 + 40.0 * a.sin()));
    }
    glass.push(point(39.0, 182.0));
    cv.g.add(Shape::convex_polygon(
        glass.clone(),
        rgb(0x26, 0x0c, 0x0a),
        Stroke::NONE,
    ));
    light((0.0, 130.0), 39.0, 74.0, EMBER, 215);
    light((0.0, 148.0), 34.0, 46.0, EMBER, 245);
    cv.g.add(Shape::line(
        glass,
        Stroke::new(2.4 * s * cv.k, rgb(0x8c, 0x4a, 0x42)),
    ));
    cv.fill(area(-5.0, 0.0, 5.0, 26.0), 5.0 * s, rgb(0x6a, 0x42, 0x40));

    // The cap on the plate, and the plate's posts.
    cv.dot(at(0.0, 44.0), 17.0 * s, rgb(0x4a, 0x35, 0x34));
    cv.dot(at(-4.0, 39.0), 9.0 * s, rgb(0xa8, 0x98, 0x96));
    cv.dot(at(-6.0, 37.0), 3.6 * s, rgb(0xff, 0xf4, 0xf0));
    for dx in [-23.0, 23.0] {
        line((dx, 62.0), (dx, 182.0), 2.2, rgb(0x6e, 0x30, 0x24));
    }
    cv.outline(
        area(-14.0, 70.0, 14.0, 178.0),
        4.0 * s,
        2.0 * s,
        rgb(0xb0, 0x4a, 0x26),
    );
    line((-23.0, 66.0), (23.0, 66.0), 3.0, rgb(0x8a, 0x52, 0x44));
    line((-23.0, 112.0), (23.0, 112.0), 2.4, rgb(0xa8, 0x44, 0x22));

    // The filament.
    light((0.0, 140.0), 17.0, 50.0, rgb(0xff, 0xc0, 0x50), 230);
    for dx in [-6.0, 6.0] {
        line((dx, 118.0), (dx, 170.0), 5.0, alpha(EMBER, 170));
        line((dx, 120.0), (dx, 168.0), 2.2, rgb(0xff, 0xe6, 0x9a));
    }
    line((0.0, 92.0), (0.0, 168.0), 3.0, rgb(0xff, 0xc8, 0x6a));
    line((-11.0, 170.0), (11.0, 170.0), 4.0, rgb(0xff, 0xb0, 0x3c));

    // The light the glass catches.
    line(
        (-31.0, 68.0),
        (-31.0, 174.0),
        4.0,
        alpha(Color32::WHITE, 46),
    );
    line((31.0, 74.0), (31.0, 170.0), 2.0, alpha(Color32::WHITE, 30));

    // The socket.
    cv.fill(
        area(-42.0, 180.0, 42.0, 216.0),
        7.0 * s,
        rgb(0x3a, 0x2a, 0x28),
    );
    cv.fill(
        area(-42.0, 180.0, 42.0, 188.0),
        3.0 * s,
        rgb(0x8a, 0x62, 0x56),
    );
    line((-38.0, 192.0), (38.0, 192.0), 2.0, rgb(0x1a, 0x10, 0x10));
    line(
        (-20.0, 196.0),
        (-20.0, 212.0),
        7.0,
        alpha(Color32::WHITE, 26),
    );
    line((-40.0, 216.0), (40.0, 216.0), 3.0, alpha(RED, 120));
}

/// A screw head in the case.
fn screw(cv: &Canvas, c: (f32, f32)) {
    cv.dot(c, 11.0, rgb(0x0a, 0x08, 0x09));
    cv.circle(c, 9.5, 2.2, rgb(0x66, 0x58, 0x58));
    cv.dot(c, 5.0, rgb(0x24, 0x1e, 0x1f));
    cv.line(
        (c.0 - 3.5, c.1 + 3.5),
        (c.0 + 3.5, c.1 - 3.5),
        2.0,
        rgb(0x0a, 0x08, 0x09),
    );
}

/// A ventilation slot cut into the case.
fn slot(cv: &Canvas, a: (f32, f32), b: (f32, f32)) {
    cv.line(a, b, 11.0, rgb(0x08, 0x06, 0x07));
    cv.line(
        (a.0, a.1 + 6.0),
        (b.0, b.1 + 6.0),
        1.6,
        rgb(0x3c, 0x34, 0x36),
    );
}

/// The case around the graph, with its vents, screws and the two tubes.
fn case(cv: &Canvas) {
    cv.fill(
        cv.r(30.0, 192.0, 1610.0, 868.0),
        54.0,
        Color32::from_black_alpha(150),
    );
    shaded(
        cv,
        [33.0, 187.0, 1606.0, 858.0],
        52.0,
        rgb(0x2a, 0x25, 0x26),
        rgb(0x17, 0x13, 0x14),
    );
    cv.outline(
        cv.r(33.0, 187.0, 1606.0, 858.0),
        52.0,
        2.0,
        rgb(0x4e, 0x44, 0x46),
    );
    for y in [238.0, 261.0, 284.0] {
        slot(cv, (80.0, y), (137.0, y));
        slot(cv, (1501.0, y), (1558.0, y));
    }
    screw(cv, (81.0, 223.0));
    screw(cv, (1554.0, 223.0));
    valve(cv, 104.0, 306.0, 1.0);
    valve(cv, 1531.0, 306.0, 1.0);
}

/// The screen with the waveshaper's transfer curve, as the engine shapes it: tanh of the input
/// times the drive, scaled so that full level stays full level.
fn screen(cv: &Canvas, drive_db: f32, tone_hz: f32) {
    let outer = [181.0, 204.0, 1455.0, 529.0];
    let [x0, y0, x1, y1] = outer;
    cv.fill(cv.r(x0, y0, x1, y1), 28.0, rgb(0x16, 0x0c, 0x0e));
    cv.fill(
        cv.r(x0 + 14.0, y0 + 10.0, x1 - 14.0, y1 - 10.0),
        18.0,
        rgb(0x0f, 0x0b, 0x0d),
    );
    red_edge(cv, x0, y0, x1, y1, 28.0, 1.0);
    cv.outline(
        cv.r(x0 + 9.0, y0 + 8.0, x1 - 9.0, y1 - 8.0),
        21.0,
        1.4,
        alpha(RED, 60),
    );
    let along = bezier(&[[(420.0, y1), (660.0, y1), (980.0, y1), (1220.0, y1)]]);
    beam(cv, &along, 818.0, 190.0, 0.9);

    glow(cv, (1010.0, 285.0), 360.0, 92.0, GLOW, 34);

    // The grid: quarters, with fainter divisions between them.
    let (w, h) = (PLOT_RIGHT - PLOT_LEFT, PLOT_BOTTOM - PLOT_TOP);
    for i in 0..=16u8 {
        let x = PLOT_LEFT + w * f32::from(i) / 16.0;
        let strong = i % 4 == 0;
        cv.line(
            (x, PLOT_TOP - 2.0),
            (x, PLOT_BOTTOM + 4.0),
            if strong { 1.8 } else { 1.0 },
            alpha(HOT, if strong { 40 } else { 15 }),
        );
    }
    for i in 0..=4u8 {
        let y = PLOT_TOP + h * f32::from(i) / 4.0;
        cv.line((PLOT_LEFT, y), (PLOT_RIGHT, y), 1.2, alpha(HOT, 28));
    }
    // Straight through: what the signal would be untouched.
    cv.line(
        (PLOT_LEFT, PLOT_BOTTOM),
        (PLOT_RIGHT, PLOT_TOP),
        2.0,
        alpha(HOT, 90),
    );

    let drive = 10f32.powf(drive_db.clamp(0.0, 40.0) / 20.0);
    let norm = drive.tanh().max(1e-3);
    let curve: Vec<(f32, f32)> = (0..=240)
        .map(|i| {
            let x = -1.0 + 2.0 * i as f32 / 240.0;
            let y = (x * drive).tanh() / norm;
            (
                PLOT_LEFT + w * (x + 1.0) / 2.0,
                PLOT_BOTTOM - h * (y + 1.0) / 2.0,
            )
        })
        .collect();
    beam(cv, &curve, 900.0, 900.0, 1.15);
    let line: Vec<Pos2> = curve.iter().map(|(x, y)| cv.p(*x, *y)).collect();
    for (width, color) in [(5.0, RED), (1.8, HOT)] {
        cv.g.add(Shape::line(line.clone(), Stroke::new(width * cv.k, color)));
    }

    cv.g.text(
        cv.p(219.0, 504.0),
        Align2::LEFT_CENTER,
        format!("Drive {drive_db:.0} dB  ·  Tone {tone_hz:.0} Hz"),
        FontId::monospace(20.0 * cv.k),
        rgb(0xd6, 0xc8, 0xc8),
    );
}

/// The panel the knobs stand in, with its screws, slanted vents and dividers.
fn knob_panel(cv: &Canvas) {
    let [x0, y0, x1, y1] = [44.0, 548.0, 1592.0, 846.0];
    shaded(
        cv,
        [x0, y0, x1, y1],
        40.0,
        rgb(0x1d, 0x18, 0x1a),
        rgb(0x14, 0x0f, 0x11),
    );
    glow(cv, (818.0, y1), 760.0, 62.0, GLOW, 40);
    red_edge(cv, x0, y0, x1, y1, 40.0, 1.05);
    cv.outline(
        cv.r(x0 + 10.0, y0 + 9.0, x1 - 10.0, y1 - 9.0),
        32.0,
        1.2,
        alpha(HOT, 22),
    );
    let along = bezier(&[[(180.0, y1), (500.0, y1), (1100.0, y1), (1460.0, y1)]]);
    beam(cv, &along, 818.0, 420.0, 0.75);

    for y in [585.0, 803.0] {
        screw(cv, (83.0, y));
        screw(cv, (1553.0, y));
    }
    for i in 0..6u8 {
        let y = 634.0 + f32::from(i) * 20.0;
        slot(cv, (85.0, y), (119.0, y + 19.0));
        slot(cv, (1518.0, y + 19.0), (1552.0, y));
    }
    for x in [489.0, 820.0, 1152.0] {
        cv.line((x, 588.0), (x, 797.0), 1.8, rgb(0x3a, 0x30, 0x32));
    }
}

/// The colour of a knob's light at `turn` (0 to 1): a deep red low down, through the panel's
/// red, to a hot orange at the top.
fn heat(turn: f32) -> Color32 {
    let turn = turn.clamp(0.0, 1.0);
    if turn < 0.5 {
        mix(rgb(0xc4, 0x14, 0x22), RED, turn * 2.0)
    } else {
        mix(RED, rgb(0xff, 0x8c, 0x2a), turn * 2.0 - 1.0)
    }
}

/// One knob at `x`, turned to `turn` (0 to 1): the ring is lit up to the pointer, and the
/// light's colour and strength follow the turn.
fn knob(cv: &Canvas, x: f32, turn: f32) {
    let c = (x, KNOB_Y);
    let color = heat(turn);
    let halo = (26.0 + 46.0 * turn.clamp(0.0, 1.0)) as u8;
    glow(cv, c, 92.0, 92.0, color, halo);
    cv.dot((c.0, c.1 + 8.0), 67.0, Color32::from_black_alpha(160));
    cv.dot(c, 65.0, rgb(0x0a, 0x07, 0x08));
    let (from, to, end) = (lit_to(0.0), lit_to(turn), lit_to(1.0));
    cv.arc(c, 67.0, from, end, 5.0, rgb(0x3a, 0x20, 0x20));
    if to - from > 0.01 {
        for (width, color) in [
            (18.0, alpha(color, 24)),
            (11.5, alpha(color, 62)),
            (6.4, color),
            (2.0, mix(color, Color32::WHITE, 0.55)),
        ] {
            cv.arc(c, 67.0, from, to, width, color);
        }
    }

    // The skirt, then the brushed metal cap.
    cv.disc(c, 57.0, |a, _| {
        let lit = 0.5 + 0.5 * (a + 0.6).cos();
        mix(rgb(0x1c, 0x17, 0x17), rgb(0x8a, 0x7c, 0x78), lit * lit)
    });
    cv.dot(c, 52.0, rgb(0x14, 0x0f, 0x10));
    cv.disc(c, 50.0, |a, f| {
        let lit = 0.5 + 0.5 * ((a + 0.6) * 2.0).cos();
        let metal = mix(rgb(0x5a, 0x50, 0x4c), rgb(0xd2, 0xc6, 0xc0), lit * lit);
        mix(rgb(0x96, 0x8a, 0x84), metal, f.sqrt())
    });
    for i in 1..12u8 {
        let shade = if i % 2 == 0 {
            Color32::from_white_alpha(14)
        } else {
            Color32::from_black_alpha(22)
        };
        cv.circle(c, f32::from(i) * 4.1, 1.0, shade);
    }
    cv.circle(c, 49.5, 1.4, rgb(0xd8, 0xcc, 0xc6));

    let a = lit_to(turn);
    let at = |r: f32| (c.0 + r * a.sin(), c.1 - r * a.cos());
    cv.line(at(14.0), at(50.0), 10.0, alpha(color, 70));
    cv.line(at(14.0), at(50.0), 4.6, mix(color, Color32::WHITE, 0.72));
}

/// Draws the window. Returns the insert as the user left it (Bypass, Reset), the knobs they
/// moved, and whether the window stays open.
pub(crate) fn window(
    ctx: &egui::Context,
    insert: &Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    owner: &str,
) -> (Insert, Vec<Edit>, bool) {
    let mut edited = *insert;
    let mut edits = Vec::new();
    let mut open = true;
    let title = format!("{owner} · {}", insert.label());
    painted_panel::window(
        ctx,
        "overdrive_window",
        title,
        vec2(WIDTH, HEIGHT),
        |ui: &mut Ui, cv| {
            backdrop(cv);
            open = !bars(ui, cv, &mut edited, owner, &BARS);
            case(cv);

            let value = |edited: &Insert, param| shown(edited, track, slot, param, beat);
            screen(cv, value(&edited, 0), value(&edited, 1));

            knob_panel(cv);
            let params = edited.kind.params();
            for (param, info) in params.iter().enumerate().take(KNOB_X.len()) {
                let v = value(&edited, param);
                let x = KNOB_X[param];
                let free = editable(track, slot, param);
                let target = AutoTarget::Fx {
                    slot: slot as u8,
                    param: param as u8,
                };
                let ink = if free { CREAM } else { rgb(0x7c, 0x70, 0x72) };
                cv.text(
                    (x, 589.0),
                    Align2::CENTER_CENTER,
                    28.0,
                    ink,
                    info.name,
                    true,
                );
                knob(cv, x, info.to_norm(v));
                // A dot by a knob that has a lane, as on the other effects' knobs.
                if !track.auto.lane(target).is_empty() {
                    cv.dot((x - 70.0, 620.0), 5.0, RED);
                    ui.interact(
                        cv.r(x - 80.0, 575.0, x + 80.0, 610.0),
                        ui.scope_id().with(("drive_automated", slot, param)),
                        Sense::hover(),
                    )
                    .on_hover_text(tr("Automated"));
                }
                let half = FIELD_W[param] / 2.0;
                let field = cv.r(x - half, 765.0, x + half, 811.0);
                cv.fill(field, 23.0, rgb(0x21, 0x14, 0x17));
                cv.outline(field, 23.0, 2.0, rgb(0x66, 0x3c, 0x40));
                cv.text(
                    (x, 788.0),
                    Align2::CENTER_CENTER,
                    27.0,
                    ink,
                    &knob_text(info, v),
                    true,
                );
                if free {
                    turn_knob(
                        ui,
                        cv.r(x - 72.0, KNOB_Y - 72.0, x + 72.0, KNOB_Y + 72.0),
                        ("drive_knob", slot, param),
                        info,
                        v,
                        &mut edits,
                    );
                }
            }

            hint(cv);
        },
    );
    (edited, edits, open)
}

/// The line under the panel that says how the knobs work.
fn hint(cv: &Canvas) {
    let mut job = LayoutJob::default();
    job.append(
        "Drag a knob to adjust · double-click to reset",
        0.0,
        TextFormat {
            font_id: FontId::proportional(26.0 * cv.k),
            italics: true,
            color: rgb(0x8e, 0x88, 0x8a),
            ..Default::default()
        },
    );
    let galley = cv.g.layout_job(job);
    let at: Pos2 = cv.p(56.0, 913.0) - vec2(0.0, galley.size().y / 2.0);
    cv.g.galley(at, galley, CREAM);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::Meters;
    use crate::model::{AutoMode, Project};
    use crate::ui_test::Harness;
    use crate::UiState;
    use egui::{PointerButton, Rect};
    use prowave_engine::FxKind;

    const SCREEN: (f32, f32) = (1200.0, 800.0);

    /// Where a design place is on the test screen: the window opens in the middle of it.
    fn on_screen(size: (f32, f32), x: f32, y: f32) -> Pos2 {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
        let k = painted_panel::scale_for(screen, vec2(WIDTH, HEIGHT));
        screen.center() + (vec2(x, y) - vec2(WIDTH, HEIGHT) / 2.0) * k
    }

    fn knob_at(param: usize) -> Pos2 {
        on_screen(SCREEN, KNOB_X[param], KNOB_Y)
    }

    struct Window {
        h: Harness,
        p: Project,
        s: UiState,
    }

    impl Window {
        fn open() -> Self {
            let mut p = Project::empty();
            p.tracks[0].inserts = vec![Insert::new(FxKind::Overdrive)];
            let mut s = UiState::new();
            s.mixer.fx_window = Some((0, 0));
            let mut w = Window {
                h: Harness::new(SCREEN.0, SCREEN.1),
                p,
                s,
            };
            for _ in 0..3 {
                w.frame(vec![]);
            }
            w
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            let (p, s) = (&mut self.p, &mut self.s);
            self.h.frame(events, |ui| {
                crate::fx_ui::show(ui.ctx(), p, s, &Meters::default())
            });
        }

        fn click(&mut self, pos: Pos2) {
            let (p, s) = (&mut self.p, &mut self.s);
            self.h.click(pos, |ui| {
                crate::fx_ui::show(ui.ctx(), p, s, &Meters::default())
            });
        }

        fn drag(&mut self, from: Pos2, by: egui::Vec2) {
            let (p, s) = (&mut self.p, &mut self.s);
            let path: Vec<Pos2> = (0..=20).map(|i| from + by * (i as f32 / 20.0)).collect();
            self.h.drag(&path, PointerButton::Primary, |ui| {
                crate::fx_ui::show(ui.ctx(), p, s, &Meters::default())
            });
        }

        /// A second passes, so that the next click is not the second of a double click.
        fn wait(&mut self) {
            for _ in 0..60 {
                self.frame(vec![]);
            }
        }

        fn param(&self, n: usize) -> f32 {
            self.p.tracks[0].inserts[0].params[n]
        }
    }

    #[test]
    fn every_knob_turns_to_both_ends_and_resets() {
        let mut w = Window::open();
        for (param, info) in FxKind::Overdrive.params().iter().enumerate() {
            assert_eq!(w.param(param), info.default, "{}", info.name);
            w.wait();
            w.drag(knob_at(param), vec2(0.0, -300.0));
            assert!(
                (w.param(param) - info.max).abs() < info.max.abs().max(1.0) * 1e-4,
                "{} reaches {}: {}",
                info.name,
                info.max,
                w.param(param)
            );
            w.wait();
            w.drag(knob_at(param), vec2(0.0, 300.0));
            assert!(
                (w.param(param) - info.min).abs() < 1e-3,
                "{} reaches {}: {}",
                info.name,
                info.min,
                w.param(param)
            );
            w.wait();
            w.click(knob_at(param));
            w.click(knob_at(param));
            assert_eq!(w.param(param), info.default, "{} resets", info.name);
        }
    }

    #[test]
    fn bypass_reset_and_close_work() {
        let mut w = Window::open();
        w.drag(knob_at(0), vec2(0.0, -30.0));
        assert!(w.param(0) > 6.0);
        w.wait();
        w.click(on_screen(SCREEN, 1360.0, 127.0));
        assert!(w.p.tracks[0].inserts[0].bypass, "Bypass");
        w.wait();
        w.click(on_screen(SCREEN, 1521.0, 127.0));
        assert_eq!(w.param(0), 6.0, "Reset");
        w.wait();
        w.click(on_screen(SCREEN, 1591.0, 42.0));
        assert_eq!(w.s.mixer.fx_window, None, "the close button");
    }

    #[test]
    fn a_played_lane_locks_its_knob_in_read_mode() {
        let mut w = Window::open();
        let drive = AutoTarget::Fx { slot: 0, param: 0 };
        w.p.tracks[0].auto.mode = AutoMode::Read;
        w.p.tracks[0].auto.set_point(drive, 0.0, 0.5);
        w.frame(vec![]);
        w.drag(knob_at(0), vec2(0.0, -40.0));
        assert_eq!(w.param(0), 6.0);
        assert_eq!(w.p.tracks[0].auto.lane(drive).len(), 1);
    }
}

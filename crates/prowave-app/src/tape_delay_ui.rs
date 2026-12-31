//! The Tape Delay's window (Logic: Tape Delay): a tape machine in amber light on navy, with
//! its two reels, the echoes on a line and the five knobs under them. All knobs are
//! automatable, like the sliders of the other effects.
//!
//! Everything is painted here. Places are given in the design's own units (1627 x 950) and
//! scaled to the screen.

use crate::fx_ui::{knob_text, Edit};
use crate::model::{Insert, Track};
use crate::painted_panel::{
    self, alpha, bars, editable, lit_to, mix, shown, turn_knob, Bars, Canvas,
};
use egui::epaint::Mesh;
use egui::text::{LayoutJob, TextFormat};
use egui::{vec2, Align2, Color32, FontId, Pos2, Shape, Stroke, Ui};
use std::f32::consts::{PI, TAU};

/// The design's size.
const WIDTH: f32 = 1627.0;
const HEIGHT: f32 = 950.0;

/// The knobs' middles across, their shared height, and the width of each one's value field.
const KNOB_X: [f32; 5] = [232.0, 527.0, 819.0, 1112.0, 1404.0];
const KNOB_Y: f32 = 678.0;
const FIELD_W: [f32; 5] = [160.0, 128.0, 171.0, 128.0, 126.0];

/// Where the echoes are on the line, the first four repeats at even times.
const ECHO_X: [f32; 4] = [456.0, 789.0, 1116.0, 1471.0];
const LINE_Y: f32 = 427.0;
/// How far an echo of a full ping-pong stands above the line.
const PING_RISE: f32 = 24.0;

const AMBER: Color32 = Color32::from_rgb(0xf5, 0xab, 0x3e);
const GLOW: Color32 = Color32::from_rgb(0xff, 0x9d, 0x2e);
const HOT: Color32 = Color32::from_rgb(0xff, 0xe2, 0x8a);
const CREAM: Color32 = Color32::from_rgb(0xf7, 0xf3, 0xea);
const NAVY: Color32 = Color32::from_rgb(0x07, 0x0d, 0x15);

const BARS: Bars = Bars {
    title_x: 282.0,
    title_size: 52.0,
    close_x: 1584.0,
    family: "Time",
    family_x: 56.0,
    family_y: 126.0,
    accent: AMBER,
    reset_right: 1586.0,
    reset_width: 141.0,
    bypass_width: 142.0,
    gap: 18.0,
    button_top: 101.0,
    button_bottom: 151.0,
    reset_fill: [
        Color32::from_rgb(0x2e, 0x22, 0x12),
        Color32::from_rgb(0x46, 0x33, 0x18),
    ],
    reset_ring: Color32::from_rgb(0xff, 0xbd, 0x57),
    bypass_fill: [
        Color32::from_rgb(0x14, 0x1b, 0x26),
        Color32::from_rgb(0x22, 0x2a, 0x37),
    ],
    bypass_ring: Color32::from_rgb(0x55, 0x59, 0x63),
};

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// The background, the light along the title bar and the two marks beside the title.
fn backdrop(cv: &Canvas) {
    cv.fill(cv.r(0.0, 0.0, WIDTH, HEIGHT), 24.0, rgb(0x04, 0x0b, 0x14));
    cv.fill(cv.r(0.0, 0.0, WIDTH, 83.0), 24.0, NAVY);
    cv.fill(cv.r(0.0, 40.0, WIDTH, 83.0), 0.0, NAVY);
    cv.fill(cv.r(0.0, 84.0, WIDTH, 167.0), 0.0, rgb(0x08, 0x0f, 0x18));

    // The wave of light over the title bar, with the warm air above its crest.
    ellipse(cv, (1105.0, 42.0), 270.0, 41.0, |_, f| {
        alpha(GLOW, (44.0 * (1.0 - f) * (1.0 - f)) as u8)
    });
    let wave = [
        [(780.0, 82.0), (880.0, 78.0), (940.0, 28.0), (1050.0, 28.0)],
        [
            (1050.0, 28.0),
            (1150.0, 28.0),
            (1200.0, 73.0),
            (1310.0, 73.0),
        ],
        [
            (1310.0, 73.0),
            (1420.0, 73.0),
            (1470.0, 26.0),
            (1575.0, 12.0),
        ],
    ];
    cv.light(&wave, 1120.0, 230.0, 1.6);
    cv.light(&wave, 1140.0, 120.0, 1.1);
    // A second ribbon just under it gives the crest its body.
    let under = wave.map(|curve| curve.map(|(x, y)| (x, y + 2.2)));
    cv.light(&under, 1120.0, 190.0, 1.1);
    cv.line((0.0, 83.0), (WIDTH, 83.0), 2.0, rgb(0x3b, 0x3e, 0x46));
    cv.line((0.0, 167.0), (WIDTH, 167.0), 2.0, rgb(0x2b, 0x31, 0x3b));
    cv.outline(
        cv.r(1.0, 1.0, WIDTH - 1.0, HEIGHT - 1.0),
        24.0,
        2.0,
        rgb(0x1c, 0x24, 0x30),
    );

    // Two tape reels and a wave.
    for x in [87.0, 140.0] {
        let c = (x, 43.0);
        for (width, a) in [(12.0, 30u8), (8.0, 60)] {
            cv.circle(c, 24.0, width, alpha(GLOW, a));
        }
        cv.circle(c, 24.0, 4.2, rgb(0xff, 0xcf, 0x76));
        cv.circle(c, 18.0, 1.4, alpha(AMBER, 150));
        cv.circle(c, 6.5, 2.8, rgb(0xff, 0xd8, 0x8c));
        for n in 0..3u8 {
            let a = f32::from(n) * TAU / 3.0 + 0.5;
            cv.line(
                (x + 8.0 * a.sin(), 43.0 - 8.0 * a.cos()),
                (x + 19.0 * a.sin(), 43.0 - 19.0 * a.cos()),
                2.6,
                AMBER,
            );
        }
    }
    cv.dot((166.0, 64.0), 3.0, HOT);
    let wave = [
        (190.0, 43.5),
        (205.0, 43.5),
        (210.0, 38.0),
        (218.0, 22.0),
        (225.0, 62.0),
        (231.0, 39.0),
        (236.0, 50.0),
        (241.0, 43.0),
        (256.0, 43.0),
    ];
    let wave: Vec<Pos2> = wave.iter().map(|(x, y)| cv.p(*x, *y)).collect();
    for (width, color) in [
        (11.0, alpha(GLOW, 26)),
        (7.0, alpha(GLOW, 55)),
        (3.4, rgb(0xff, 0xd2, 0x7c)),
    ] {
        cv.g.add(Shape::line(wave.clone(), Stroke::new(width * cv.k, color)));
    }
}

/// A filled ellipse whose colour is `shade(angle, distance)`, the angle clockwise from the
/// right and the distance 0 at the middle, 1 at the rim.
fn ellipse(cv: &Canvas, c: (f32, f32), rx: f32, ry: f32, shade: impl Fn(f32, f32) -> Color32) {
    sector(cv, c, (rx, ry), (0.0, 1.0), (0.0, TAU), shade);
}

/// The part of an ellipse between two distances from its middle and two angles.
fn sector(
    cv: &Canvas,
    c: (f32, f32),
    (rx, ry): (f32, f32),
    (near, far): (f32, f32),
    (from, to): (f32, f32),
    shade: impl Fn(f32, f32) -> Color32,
) {
    const SLICES: u32 = 96;
    const RINGS: u32 = 5;
    let slices = (((to - from) / TAU * SLICES as f32).ceil() as u32).max(6);
    let mut mesh = Mesh::default();
    for ring in 0..=RINGS {
        let f = near + (far - near) * ring as f32 / RINGS as f32;
        for i in 0..=slices {
            let a = from + (to - from) * i as f32 / slices as f32;
            let at = cv.p(c.0 + rx * f * a.cos(), c.1 + ry * f * a.sin());
            mesh.colored_vertex(at, shade(a, f));
        }
    }
    let row = slices + 1;
    for ring in 0..RINGS {
        for i in 0..slices {
            let a = ring * row + i;
            mesh.add_triangle(a, a + 1, a + row);
            mesh.add_triangle(a + 1, a + row + 1, a + row);
        }
    }
    cv.g.add(Shape::mesh(mesh));
}

/// The edge of an ellipse between two angles.
fn rim(
    cv: &Canvas,
    c: (f32, f32),
    (rx, ry): (f32, f32),
    (from, to): (f32, f32),
    width: f32,
    col: Color32,
) {
    let points: Vec<Pos2> = (0..=64)
        .map(|i| {
            let a = from + (to - from) * i as f32 / 64.0;
            cv.p(c.0 + rx * a.cos(), c.1 + ry * a.sin())
        })
        .collect();
    cv.g.add(Shape::line(points, Stroke::new(width * cv.k, col)));
}

/// How brightly a place of a reel's face at `angle` catches the light, which comes from the
/// front: brightest at the bottom.
fn lit_face(angle: f32, distance: f32) -> Color32 {
    let front = (0.5 + 0.5 * (angle - PI / 2.0).cos()).powi(3);
    let brushed = 0.5 + 0.5 * (angle * 2.0 + 0.7).cos();
    let base = mix(rgb(0x7d, 0x5a, 0x39), rgb(0xc4, 0x9a, 0x6a), brushed);
    mix(
        base,
        rgb(0xff, 0xdc, 0x9c),
        front * (0.35 + 0.65 * distance),
    )
}

/// One tape reel, seen from a little above, with its middle at `x`.
fn reel(cv: &Canvas, x: f32) {
    let c = (x, 237.5);
    let (rx, ry) = (196.0, 50.5);
    let under = (x, 258.0);
    // Its shadow, the lower flange and the wound tape between the two.
    ellipse(cv, (x, 270.0), rx + 8.0, ry + 4.0, |_, f| {
        Color32::from_black_alpha((190.0 * (1.0 - f * f * 0.6)) as u8)
    });
    ellipse(cv, under, rx, ry, |a, _| {
        let front = (0.5 + 0.5 * (a - PI / 2.0).cos()).powi(4);
        mix(rgb(0x24, 0x17, 0x0f), rgb(0x8a, 0x5c, 0x30), front)
    });
    rim(cv, under, (rx, ry), (0.0, PI), 3.0, rgb(0xa9, 0x78, 0x45));
    ellipse(cv, (x, 248.0), rx - 12.0, ry - 4.0, |_, _| {
        rgb(0x1a, 0x10, 0x0a)
    });

    ellipse(cv, c, rx, ry, lit_face);
    // The three openings, showing the tape inside.
    for (middle, half, near, far) in [
        (168.0f32, 30.0f32, 0.34, 0.78),
        (12.0, 30.0, 0.34, 0.78),
        (270.0, 22.0, 0.58, 0.82),
    ] {
        let span = ((middle - half).to_radians(), (middle + half).to_radians());
        sector(cv, c, (rx, ry), (near, far), span, |_, f| {
            mix(
                rgb(0x10, 0x09, 0x05),
                rgb(0x3c, 0x20, 0x12),
                (f - near) / (far - near),
            )
        });
        sector(cv, c, (rx, ry), (0.62, 0.65), span, |_, _| {
            rgb(0x4a, 0x2a, 0x17)
        });
    }
    rim(cv, c, (rx, ry), (0.0, TAU), 2.0, rgb(0xc7, 0x99, 0x66));
    rim(
        cv,
        c,
        (rx - 16.0, ry - 4.5),
        (0.0, TAU),
        1.0,
        rgb(0xa3, 0x7a, 0x50),
    );
    rim(
        cv,
        c,
        (rx, ry),
        (0.15, PI - 0.15),
        3.4,
        rgb(0xff, 0xcf, 0x82),
    );
    ellipse(cv, (x, 286.0), 92.0, 8.0, |_, f| {
        alpha(HOT, (190.0 * (1.0 - f)) as u8)
    });

    // The hub and the spindle on it.
    let hub = (x - 2.0, 226.0);
    ellipse(cv, (hub.0, hub.1 + 8.0), 58.0, 17.0, |a, _| {
        let front = (0.5 + 0.5 * (a - PI / 2.0).cos()).powi(3);
        mix(rgb(0x4d, 0x33, 0x1f), rgb(0xf0, 0xbc, 0x7a), front)
    });
    ellipse(cv, hub, 58.0, 17.0, lit_face);
    rim(
        cv,
        hub,
        (58.0, 17.0),
        (0.0, TAU),
        2.0,
        rgb(0xf2, 0xca, 0x8e),
    );
    ellipse(cv, (x - 3.0, 221.0), 29.0, 10.5, |_, _| {
        rgb(0x2b, 0x1d, 0x12)
    });
    cv.fill(
        cv.r(x - 29.0, 210.0, x + 23.0, 221.0),
        0.0,
        rgb(0x10, 0x0d, 0x0b),
    );
    ellipse(cv, (x - 3.0, 220.0), 26.0, 9.0, |_, _| {
        rgb(0x10, 0x0d, 0x0b)
    });
    ellipse(cv, (x - 3.0, 210.0), 26.0, 9.0, |a, f| {
        mix(
            rgb(0x0b, 0x0a, 0x0a),
            rgb(0x3a, 0x34, 0x2e),
            f * (0.5 - 0.5 * a.sin()),
        )
    });
    rim(
        cv,
        (x - 3.0, 210.0),
        (26.0, 9.0),
        (0.0, TAU),
        1.4,
        rgb(0x55, 0x4a, 0x3e),
    );
    ellipse(cv, (x - 3.0, 211.0), 13.0, 4.0, |_, _| {
        rgb(0x04, 0x03, 0x03)
    });
}

/// A convex patch of one colour.
fn patch(cv: &Canvas, corners: &[(f32, f32)], color: Color32) {
    cv.g.add(Shape::convex_polygon(
        corners.iter().map(|(x, y)| cv.p(*x, *y)).collect(),
        color,
        Stroke::NONE,
    ));
}

/// The machine's case, the reels with their tape and the centre piece with its lamps.
fn machine(cv: &Canvas) {
    let case = cv.r(28.0, 170.0, 1600.0, 869.0);
    cv.fill(case, 62.0, rgb(0x0c, 0x13, 0x1d));
    cv.outline(case, 62.0, 2.0, rgb(0x34, 0x37, 0x3f));
    // The raised deck under the reels.
    let deck = cv.r(146.0, 180.0, 1482.0, 330.0);
    cv.fill(deck, 56.0, rgb(0x0a, 0x10, 0x19));
    cv.outline(deck, 56.0, 1.6, rgb(0x2a, 0x2f, 0x38));

    // The amber under the tape, then the tape itself, on both sides of the middle.
    let mirror = |x: f32| 1630.0 - x;
    for side in [false, true] {
        let at = |x: f32| if side { mirror(x) } else { x };
        for (grow, a) in [(9.0, 22u8), (4.0, 45)] {
            patch(
                cv,
                &[
                    (at(490.0), 289.0 - grow),
                    (at(624.0), 284.0 - grow),
                    (at(600.0), 303.0 + grow),
                    (at(470.0), 304.0 + grow),
                ],
                alpha(GLOW, a),
            );
        }
        patch(
            cv,
            &[
                (at(490.0), 290.0),
                (at(622.0), 285.0),
                (at(601.0), 302.0),
                (at(470.0), 303.0),
            ],
            rgb(0xd9, 0x7c, 0x33),
        );
        cv.line(
            (at(490.0), 300.0),
            (at(598.0), 298.0),
            3.0,
            rgb(0xff, 0xb9, 0x5c),
        );
        patch(
            cv,
            &[
                (at(540.0), 231.0),
                (at(660.0), 249.0),
                (at(644.0), 268.0),
                (at(540.0), 252.0),
            ],
            rgb(0x45, 0x22, 0x12),
        );
        cv.line(
            (at(560.0), 234.0),
            (at(660.0), 249.0),
            1.6,
            rgb(0x9a, 0x56, 0x2c),
        );
    }
    reel(cv, 367.0);
    reel(cv, 1262.0);
    centre_piece(cv);
}

/// The raised middle between the reels: its name and three lamps.
fn centre_piece(cv: &Canvas) {
    let curve = |a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)| {
        (0..=10).map(move |i| {
            let t = i as f32 / 10.0;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            (
                w[0] * a.0 + w[1] * b.0 + w[2] * c.0 + w[3] * d.0,
                w[0] * a.1 + w[1] * b.1 + w[2] * c.1 + w[3] * d.1,
            )
        })
    };
    let mut left: Vec<(f32, f32)> = curve(
        (580.0, 308.0),
        (603.0, 307.0),
        (609.0, 298.0),
        (619.0, 285.0),
    )
    .collect();
    left.extend(curve(
        (656.0, 240.0),
        (665.0, 229.0),
        (670.0, 227.0),
        (684.0, 227.0),
    ));
    let mut edge = left.clone();
    edge.extend(left.iter().rev().map(|(x, y)| (1630.0 - x, *y)));

    // Fill from the edge down, a strip at a time (the outline is not convex).
    let mut fill = Mesh::default();
    for (x, y) in &edge {
        let shine = ((308.0 - y) / 81.0).clamp(0.0, 1.0);
        fill.colored_vertex(
            cv.p(*x, *y),
            mix(rgb(0x14, 0x1b, 0x26), rgb(0x2a, 0x35, 0x44), shine),
        );
        fill.colored_vertex(cv.p(*x, 321.0), rgb(0x13, 0x19, 0x23));
    }
    for i in 0..edge.len() as u32 - 1 {
        let a = i * 2;
        fill.add_triangle(a, a + 1, a + 2);
        fill.add_triangle(a + 1, a + 3, a + 2);
    }
    cv.g.add(Shape::mesh(fill));
    let line: Vec<Pos2> = edge.iter().map(|(x, y)| cv.p(*x, *y)).collect();
    cv.g.add(Shape::line(
        line,
        Stroke::new(3.0 * cv.k, rgb(0x8d, 0x8c, 0x8f)),
    ));
    cv.line((684.0, 227.5), (946.0, 227.5), 3.6, rgb(0xee, 0xe7, 0xd8));
    cv.line((662.0, 280.0), (968.0, 280.0), 1.4, rgb(0x46, 0x4e, 0x5a));

    // TAPE DELAY, its letters spread out.
    let mut job = LayoutJob::default();
    job.append(
        "TAPE  DELAY",
        0.0,
        TextFormat {
            font_id: FontId::proportional(23.0 * cv.k),
            extra_letter_spacing: 5.0 * cv.k,
            color: CREAM,
            ..Default::default()
        },
    );
    let galley = cv.g.layout_job(job);
    let at = cv.p(815.0, 255.0) - galley.size() / 2.0;
    cv.g.galley(at, galley.clone(), CREAM);
    cv.g.galley(at + vec2(0.6 * cv.k, 0.0), galley, CREAM);

    for (x0, x1) in [(662.0, 701.0), (753.0, 874.0), (928.0, 967.0)] {
        for (grow, a) in [(10.0, 18u8), (5.0, 40), (2.0, 70)] {
            cv.fill(
                cv.r(x0 - grow, 298.0 - grow, x1 + grow, 305.0 + grow),
                4.0 + grow,
                alpha(GLOW, a),
            );
        }
        cv.fill(cv.r(x0, 298.0, x1, 305.0), 3.5, rgb(0xff, 0xb4, 0x46));
        cv.fill(cv.r(x0 + 8.0, 299.5, x1 - 8.0, 303.5), 2.0, HOT);
    }
}

/// A raised frame with an amber edge that is brightest along the bottom.
fn frame(cv: &Canvas, rect: egui::Rect, radius: f32, fill: Color32, edge: Color32) {
    cv.fill(rect, radius, fill);
    cv.outline(rect, radius, 2.2, edge);
}

/// The echoes: the dry sound at the left, then four repeats. Each repeat's light follows how
/// loud it is, and ping-pong lifts every second one off the line.
fn timeline(cv: &Canvas, time: f32, feedback: f32, ping: f32, level: f32) {
    let outer = cv.r(55.0, 319.0, 1573.0, 531.0);
    cv.halo(outer, 26.0, GLOW, 96);
    frame(
        cv,
        outer,
        26.0,
        rgb(0x17, 0x1c, 0x25),
        rgb(0xe6, 0xa2, 0x50),
    );
    frame(
        cv,
        cv.r(68.0, 332.0, 1560.0, 519.0),
        17.0,
        rgb(0x0f, 0x16, 0x20),
        rgb(0x2d, 0x31, 0x3a),
    );
    cv.light(
        &[[
            (90.0, 531.0),
            (450.0, 531.0),
            (1150.0, 531.0),
            (1540.0, 531.0),
        ]],
        815.0,
        360.0,
        1.0,
    );
    cv.dot((84.0, 345.0), 6.5, rgb(0x39, 0x3c, 0x42));
    cv.dot((84.0, 345.0), 3.0, rgb(0x08, 0x0a, 0x0e));

    cv.text(
        (119.0, 374.0),
        Align2::LEFT_CENTER,
        28.0,
        CREAM,
        "Dry",
        true,
    );
    cv.text(
        (1513.0, 374.0),
        Align2::RIGHT_CENTER,
        28.0,
        CREAM,
        &format!("{:.0} ms  ·  fb {:.0}%", time, feedback * 100.0),
        true,
    );

    // The line, its end marks and the small divisions.
    for x in [
        173.0, 237.0, 314.0, 378.0, 544.0, 627.0, 702.0, 869.0, 950.0, 1032.0, 1197.0, 1268.0,
        1345.0, 1418.0,
    ] {
        cv.line((x, LINE_Y - 9.0), (x, LINE_Y + 13.0), 1.6, alpha(AMBER, 80));
    }
    for x in [121.0, 1510.0] {
        cv.line((x, LINE_Y - 12.0), (x, LINE_Y + 12.0), 2.4, alpha(HOT, 150));
    }
    cv.light(
        &[[
            (121.0, LINE_Y),
            (500.0, LINE_Y),
            (1100.0, LINE_Y),
            (1510.0, LINE_Y),
        ]],
        815.0,
        620.0,
        1.25,
    );
    cv.line((121.0, LINE_Y), (1510.0, LINE_Y), 3.0, alpha(AMBER, 200));

    for (i, x) in ECHO_X.iter().enumerate() {
        let n = i as i32 + 1;
        let loud = (feedback.powi(i as i32) * (level / 0.3).min(1.0)).clamp(0.0, 1.0);
        let y = if i % 2 == 1 {
            LINE_Y - PING_RISE * ping
        } else {
            LINE_Y
        };
        if y < LINE_Y - 1.0 {
            cv.line((*x, y), (*x, LINE_Y), 2.0, alpha(AMBER, 120));
        }
        let shine = 0.45 + 0.75 * loud;
        for (r, a) in [(27.0, 16.0), (21.0, 34.0), (17.0, 70.0)] {
            cv.dot((*x, y), r, alpha(GLOW, (a * shine) as u8));
        }
        cv.dot((*x, y), 14.5, rgb(0xff, 0xf0, 0xcd));
        cv.dot(
            (*x, y),
            9.5,
            mix(rgb(0xd0, 0x7c, 0x22), AMBER, 0.6 + 0.4 * loud),
        );
        cv.text(
            (*x, 473.0),
            Align2::CENTER_CENTER,
            28.0,
            CREAM,
            &format!("{:.0}", time * n as f32),
            true,
        );
    }
}

/// The panel the knobs stand in, with the light down its sides and along the bottom.
fn knob_panel(cv: &Canvas) {
    let rect = cv.r(55.0, 544.0, 1573.0, 846.0);
    cv.halo(rect, 40.0, GLOW, 34);
    frame(cv, rect, 40.0, rgb(0x0b, 0x12, 0x1c), rgb(0x58, 0x4c, 0x40));
    // Amber climbing from the bottom edge and in from both sides, round the corners.
    let edge = [
        [(55.0, 680.0), (55.0, 720.0), (55.0, 770.0), (55.0, 806.0)],
        [(55.0, 806.0), (55.0, 828.0), (73.0, 846.0), (95.0, 846.0)],
        [
            (95.0, 846.0),
            (500.0, 846.0),
            (1130.0, 846.0),
            (1533.0, 846.0),
        ],
        [
            (1533.0, 846.0),
            (1555.0, 846.0),
            (1573.0, 828.0),
            (1573.0, 806.0),
        ],
        [
            (1573.0, 806.0),
            (1573.0, 770.0),
            (1573.0, 720.0),
            (1573.0, 680.0),
        ],
    ];
    cv.light(&edge, 815.0, 900.0, 1.1);
    for x in [28.0, 55.0, 1573.0, 1600.0] {
        for (rx, ry, a) in [(16.0, 100.0, 60.0), (7.0, 75.0, 110.0), (2.6, 55.0, 255.0)] {
            ellipse(cv, (x, 725.0), rx, ry, move |_, f| {
                alpha(HOT, (a * (1.0 - f)) as u8)
            });
        }
    }
    cv.light(
        &[[
            (120.0, 869.0),
            (500.0, 869.0),
            (1100.0, 869.0),
            (1510.0, 869.0),
        ]],
        815.0,
        420.0,
        0.55,
    );
    for x in [379.0, 670.0, 965.0, 1255.0] {
        cv.line((x, 575.0), (x, 793.0), 1.8, rgb(0x2c, 0x31, 0x3a));
    }
}

/// One knob at `x`, turned to `turn` (0 to 1): the ring is lit up to the pointer.
fn knob(cv: &Canvas, x: f32, turn: f32) {
    let c = (x, KNOB_Y);
    cv.dot((c.0, c.1 + 10.0), 62.0, Color32::from_black_alpha(150));
    cv.dot(c, 58.0, rgb(0x08, 0x0a, 0x0e));
    // The marks around the ring.
    for i in 0..=30u8 {
        let a = lit_to(f32::from(i) / 30.0);
        let long = i % 5 == 0;
        cv.line(
            (c.0 + 66.0 * a.sin(), c.1 - 66.0 * a.cos()),
            (
                c.0 + if long { 74.0 } else { 71.0 } * a.sin(),
                c.1 - if long { 74.0 } else { 71.0 } * a.cos(),
            ),
            1.8,
            rgb(0x4d, 0x4b, 0x49),
        );
    }
    let (from, to) = (lit_to(0.0), lit_to(turn));
    if to - from > 0.01 {
        for (width, color) in [
            (17.0, alpha(GLOW, 22)),
            (11.0, alpha(GLOW, 55)),
            (6.4, rgb(0xff, 0xc4, 0x4f)),
            (2.6, HOT),
        ] {
            cv.arc(c, 67.0, from, to, width, color);
        }
    }

    cv.dot(c, 52.0, rgb(0x6b, 0x55, 0x3c));
    cv.disc(c, 50.5, |a, _| {
        let lit = 0.5 + 0.5 * (a - PI).cos();
        mix(rgb(0x8d, 0x78, 0x5e), rgb(0xf0, 0xdd, 0xbe), lit * lit)
    });
    cv.disc(c, 46.0, |a, f| {
        let lit = 0.5 + 0.5 * ((a + 0.15) * 2.0).cos();
        let metal = mix(rgb(0x37, 0x34, 0x2e), rgb(0xae, 0xa4, 0x92), lit * lit);
        mix(rgb(0x74, 0x6d, 0x60), metal, f.sqrt())
    });
    for i in 1..9u8 {
        cv.circle(c, f32::from(i) * 5.0, 0.9, Color32::from_white_alpha(10));
    }

    let a = lit_to(turn);
    let at = |r: f32| (c.0 + r * a.sin(), c.1 - r * a.cos());
    cv.line(at(17.0), at(47.0), 11.0, alpha(GLOW, 34));
    cv.line(at(17.0), at(47.0), 6.6, rgb(0xff, 0xf1, 0xd4));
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
        "tape_delay_window",
        title,
        vec2(WIDTH, HEIGHT),
        |ui: &mut Ui, cv| {
            backdrop(cv);
            open = !bars(ui, cv, &mut edited, owner, &BARS);
            machine(cv);

            let value = |edited: &Insert, param| shown(edited, track, slot, param, beat);
            timeline(
                cv,
                value(&edited, 0).max(1.0),
                value(&edited, 1).clamp(0.0, 0.95),
                value(&edited, 3).clamp(0.0, 1.0),
                value(&edited, 4).clamp(0.0, 1.0),
            );

            knob_panel(cv);
            let params = edited.kind.params();
            for (param, info) in params.iter().enumerate().take(KNOB_X.len()) {
                let v = value(&edited, param);
                let x = KNOB_X[param];
                cv.text(
                    (x, 579.0),
                    Align2::CENTER_CENTER,
                    28.0,
                    CREAM,
                    info.name,
                    true,
                );
                knob(cv, x, info.to_norm(v));
                let half = FIELD_W[param] / 2.0;
                let field = cv.r(x - half, 757.0, x + half, 802.0);
                cv.fill(field, 22.5, rgb(0x12, 0x17, 0x20));
                cv.outline(field, 22.5, 2.0, rgb(0x57, 0x52, 0x4c));
                cv.text(
                    (x, 780.0),
                    Align2::CENTER_CENTER,
                    28.0,
                    CREAM,
                    &knob_text(info, v),
                    true,
                );
                if editable(track, slot, param) {
                    turn_knob(
                        ui,
                        cv.r(x - 70.0, KNOB_Y - 70.0, x + 70.0, KNOB_Y + 70.0),
                        ("delay_knob", slot, param),
                        info,
                        v,
                        &mut edits,
                    );
                }
            }

            let mut hint = LayoutJob::default();
            hint.append(
                "Drag a knob to adjust · double-click to reset",
                0.0,
                TextFormat {
                    font_id: FontId::proportional(26.0 * cv.k),
                    italics: true,
                    color: rgb(0xc2, 0xbc, 0xb2),
                    ..Default::default()
                },
            );
            let galley = cv.g.layout_job(hint);
            let at = cv.p(56.0, 915.0) - vec2(0.0, galley.size().y / 2.0);
            cv.g.galley(at, galley, CREAM);
        },
    );
    (edited, edits, open)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::Meters;
    use crate::model::{AutoMode, AutoTarget, Project};
    use crate::ui_test::Harness;
    use crate::UiState;
    use egui::{Modifiers, PointerButton, Rect};
    use prowave_engine::FxKind;

    const SCREEN: (f32, f32) = (1200.0, 800.0);

    /// Where a design place is on the test screen: the window opens in the middle of it.
    fn at(x: f32, y: f32) -> Pos2 {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(SCREEN.0, SCREEN.1));
        let k = painted_panel::scale_for(screen, vec2(WIDTH, HEIGHT));
        screen.center() + (vec2(x, y) - vec2(WIDTH, HEIGHT) / 2.0) * k
    }

    fn knob_at(param: usize) -> Pos2 {
        at(KNOB_X[param], KNOB_Y)
    }

    struct Window {
        h: Harness,
        p: Project,
        s: UiState,
    }

    impl Window {
        fn open() -> Self {
            let mut p = Project::empty();
            p.tracks[0].inserts = vec![Insert::new(FxKind::Delay)];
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

        /// Drags from `from` by `by`, in several small steps as a hand does.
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

        fn place(&self) -> Option<Rect> {
            self.h
                .ctx
                .memory(|m| m.area_rect(egui::Id::unique("tape_delay_window")))
        }
    }

    #[test]
    fn every_knob_turns_to_both_ends_and_resets_without_moving_the_window() {
        let mut w = Window::open();
        let place = w.place();
        assert!(place.is_some());
        for (param, info) in FxKind::Delay.params().iter().enumerate() {
            let start = w.param(param);
            assert_eq!(start, info.default, "{}", info.name);
            // A short drag up raises it, and only it.
            w.wait();
            w.drag(knob_at(param), vec2(0.0, -20.0));
            assert!(w.param(param) > start, "{} up", info.name);
            for (other, o) in FxKind::Delay.params().iter().enumerate() {
                if other > param {
                    assert_eq!(w.param(other), o.default, "{} left alone", o.name);
                }
            }
            w.wait();
            w.drag(knob_at(param), vec2(0.0, -300.0));
            assert!(
                (w.param(param) - info.max).abs() < info.max * 1e-4,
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
            // Double-click: the default again.
            w.wait();
            w.click(knob_at(param));
            w.click(knob_at(param));
            assert_eq!(w.param(param), info.default, "{} resets", info.name);
        }
        assert_eq!(w.place(), place, "turning a knob does not move the window");
    }

    #[test]
    fn a_single_click_leaves_a_knob_alone_and_shift_turns_it_finely() {
        let mut w = Window::open();
        w.click(knob_at(4));
        assert_eq!(w.param(4), 0.3);
        w.wait();
        w.drag(knob_at(4), vec2(0.0, -60.0));
        let coarse = w.param(4) - 0.3;
        assert!(coarse > 0.2, "{coarse}");

        let mut w = Window::open();
        w.frame(vec![egui::Event::ModifiersChanged(Modifiers::SHIFT)]);
        w.drag(knob_at(4), vec2(0.0, -60.0));
        let fine = w.param(4) - 0.3;
        assert!(fine > 0.0 && fine < coarse / 3.0, "{fine} against {coarse}");
    }

    #[test]
    fn bypass_reset_and_close_work() {
        let mut w = Window::open();
        w.drag(knob_at(0), vec2(0.0, -30.0));
        assert!(w.param(0) > 375.0);
        w.wait();
        w.click(at(1360.0, 126.0));
        assert!(w.p.tracks[0].inserts[0].bypass, "Bypass");
        w.wait();
        w.click(at(1516.0, 126.0));
        assert_eq!(w.param(0), 375.0, "Reset");
        w.wait();
        w.click(at(1584.0, 42.0));
        assert_eq!(w.s.mixer.fx_window, None, "the close button");
    }

    #[test]
    fn a_played_lane_locks_its_knob_and_a_touched_one_follows_the_hand() {
        let mut w = Window::open();
        let time = AutoTarget::Fx { slot: 0, param: 0 };
        w.p.tracks[0].auto.mode = AutoMode::Read;
        w.p.tracks[0].auto.set_point(time, 0.0, 0.5);
        w.frame(vec![]);
        w.drag(knob_at(0), vec2(0.0, -40.0));
        assert_eq!(w.param(0), 375.0, "Read: the lane has the knob");
        assert_eq!(w.p.tracks[0].auto.lane(time).len(), 1);

        // Touch: the hand takes over, and the value rises with each step of the drag.
        w.p.tracks[0].auto.mode = AutoMode::Touch;
        w.wait();
        let from = knob_at(0);
        {
            let (p, s) = (&mut w.p, &mut w.s);
            w.h.press(from, PointerButton::Primary, |ui| {
                crate::fx_ui::show(ui.ctx(), p, s, &Meters::default())
            });
        }
        let mut last = 0.0;
        for i in 1..=8 {
            w.frame(vec![egui::Event::PointerMoved(
                from - vec2(0.0, 8.0 * i as f32),
            )]);
            w.frame(vec![]);
            let now = w.param(0);
            assert!(now >= last, "step {i}: {now} after {last}");
            last = now;
        }
        assert!(last > 375.0, "{last}");
    }
}

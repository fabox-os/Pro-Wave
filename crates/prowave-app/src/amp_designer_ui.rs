//! The Amp Designer's window (Logic: Amp Designer): a dark panel with gold light, the
//! amplifier's six knobs beside its speaker, and the amplifier, cabinet and microphone below.
//! All of it is automatable, like the sliders of the other effects.
//!
//! Everything is painted here. Places are given in the design's own units (1742 x 860) and
//! scaled to the screen by [`scale_for`].

use crate::fx_ui::{knob_text, Edit};
use crate::i18n::tr;
use crate::model::{Insert, Track};
use crate::painted_panel::{
    self, alpha, bars, editable, lit_to, mix, shown, turn_knob, Bars, Canvas, WHITE,
};
use egui::epaint::Mesh;
use egui::{vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui};
use prowave_engine::{AMP_CABS, AMP_MODELS};
use std::f32::consts::{PI, TAU};

/// The design's size.
const WIDTH: f32 = 1742.0;
const HEIGHT: f32 = 860.0;

/// The knobs: parameter number and name, from left to right.
const KNOBS: [(usize, &str); 6] = [
    (1, "Gain"),
    (2, "Bass"),
    (3, "Mid"),
    (4, "Treble"),
    (5, "Presence"),
    (6, "Master"),
];
const KNOB_Y: f32 = 521.0;

const GOLD: Color32 = Color32::from_rgb(0xf2, 0xb0, 0x45);
const GOLD_TEXT: Color32 = Color32::from_rgb(0xf6, 0xcb, 0x6b);
const GREY: Color32 = Color32::from_rgb(0x9a, 0x9b, 0x9e);

fn knob_x(i: usize) -> f32 {
    182.0 + i as f32 * 173.5
}

/// The window's frame, the light along its title bar and its waveform mark.
fn backdrop(cv: &Canvas) {
    let whole = cv.r(0.0, 0.0, WIDTH, HEIGHT);
    cv.fill(whole, 30.0, Color32::from_rgb(0x0c, 0x0d, 0x10));
    cv.fill(
        cv.r(0.0, 0.0, WIDTH, 84.0),
        30.0,
        Color32::from_rgb(0x17, 0x18, 0x1c),
    );
    cv.fill(
        cv.r(0.0, 50.0, WIDTH, 84.0),
        0.0,
        Color32::from_rgb(0x17, 0x18, 0x1c),
    );

    // The light along the title bar.
    cv.light(
        &[
            [(838.0, 83.0), (940.0, 76.0), (1010.0, 10.0), (1120.0, 10.0)],
            [
                (1120.0, 10.0),
                (1200.0, 10.0),
                (1260.0, 63.0),
                (1370.0, 62.0),
            ],
            [
                (1370.0, 62.0),
                (1450.0, 61.0),
                (1520.0, 14.0),
                (1590.0, 1.0),
            ],
        ],
        1255.0,
        230.0,
        1.0,
    );
    cv.light(
        &[
            [
                (1125.0, 10.0),
                (1210.0, 12.0),
                (1260.0, 49.0),
                (1362.0, 49.0),
            ],
            [(1362.0, 49.0), (1450.0, 49.0), (1520.0, 9.0), (1610.0, 0.0)],
        ],
        1230.0,
        150.0,
        0.75,
    );
    cv.line(
        (0.0, 84.0),
        (WIDTH, 84.0),
        2.0,
        Color32::from_rgb(0x45, 0x48, 0x4f),
    );
    cv.line(
        (0.0, 182.0),
        (WIDTH, 182.0),
        2.0,
        Color32::from_rgb(0x3a, 0x3d, 0x43),
    );
    cv.outline(
        whole.shrink(cv.k),
        30.0,
        2.0,
        Color32::from_rgb(0x3c, 0x3f, 0x46),
    );

    // The waveform mark.
    let mark = [
        (74.0, 47.5),
        (82.0, 47.5),
        (87.5, 36.0),
        (94.0, 58.0),
        (107.0, 22.0),
        (116.0, 65.0),
        (125.0, 36.5),
        (131.0, 50.0),
        (135.5, 47.5),
        (141.0, 47.5),
    ];
    let mark: Vec<Pos2> = mark.iter().map(|(x, y)| cv.p(*x, *y)).collect();
    for (width, color) in [
        (13.0, alpha(GOLD, 16)),
        (8.0, alpha(GOLD, 40)),
        (4.6, Color32::from_rgb(0xff, 0xd2, 0x82)),
    ] {
        cv.g.add(Shape::line(mark.clone(), Stroke::new(width * cv.k, color)));
    }
}

/// Where the Amp Designer's bars put their words and buttons.
const BARS: Bars = Bars {
    title_x: 188.0,
    title_size: 52.0,
    close_x: 1691.0,
    family: "Drive",
    family_x: 60.0,
    family_y: 133.0,
    accent: GOLD,
    reset_right: 1697.0,
    reset_width: 155.0,
    bypass_width: 148.0,
    gap: 26.0,
    button_top: 104.0,
    button_bottom: 162.0,
    reset_fill: [
        Color32::from_rgb(0x33, 0x2a, 0x1a),
        Color32::from_rgb(0x4a, 0x3a, 0x1e),
    ],
    reset_ring: Color32::from_rgb(0xec, 0xae, 0x48),
    bypass_fill: [
        Color32::from_rgb(0x1f, 0x21, 0x26),
        Color32::from_rgb(0x2c, 0x2e, 0x34),
    ],
    bypass_ring: Color32::from_rgb(0x47, 0x4a, 0x51),
};

/// A pseudo-random share 0..1 for a place in the grille cloth.
fn grain(x: u32, y: u32) -> f32 {
    let mut n = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0xff) as f32 / 255.0
}

/// The woven grille with its screws and the speaker in it.
fn speaker(cv: &Canvas) {
    let frame = cv.r(1159.0, 261.0, 1528.0, 627.0);
    cv.fill(
        frame.expand(4.0 * cv.k),
        24.0,
        Color32::from_rgb(0x07, 0x06, 0x05),
    );
    cv.fill(frame, 20.0, Color32::from_rgb(0x1b, 0x17, 0x11));

    // The weave: small threads of uneven brightness, lit from just above the speaker.
    let mut cloth = Mesh::default();
    let (cols, rows) = (70u32, 70u32);
    for row in 0..rows {
        for col in 0..cols {
            let x = 1168.0 + col as f32 * 5.0;
            let y = 270.0 + row as f32 * 4.98;
            let near = ((x - 1335.0).powi(2) + (y - 330.0).powi(2)).sqrt();
            let light = (1.0 - near / 190.0).max(0.0);
            let base = mix(
                Color32::from_rgb(0x19, 0x14, 0x0f),
                Color32::from_rgb(0x55, 0x44, 0x2e),
                grain(col, row),
            );
            let color = mix(
                base,
                Color32::from_rgb(0xd0, 0x96, 0x46),
                light * light * 0.8,
            );
            // Threads alternate between lying across and along.
            let size = if (col + row) % 2 == 0 {
                vec2(4.2, 2.4)
            } else {
                vec2(2.4, 4.2)
            };
            let cell = Rect::from_min_size(cv.p(x, y), size * cv.k);
            cloth.add_colored_rect(cell, color);
        }
    }
    cv.g.add(Shape::mesh(cloth));
    cv.outline(frame, 20.0, 3.0, Color32::from_rgb(0x86, 0x6d, 0x45));
    cv.outline(
        frame.shrink(7.0 * cv.k),
        15.0,
        1.6,
        Color32::from_rgb(0x4d, 0x3f, 0x2a),
    );

    for (x, y) in [
        (1186.0, 287.0),
        (1500.0, 287.0),
        (1186.0, 598.0),
        (1500.0, 598.0),
    ] {
        cv.dot((x + 1.0, y + 2.0), 12.0, Color32::from_black_alpha(150));
        cv.disc((x, y), 10.5, |a, f| {
            let lit = 0.5 + 0.5 * (a + PI / 4.0).cos();
            mix(
                Color32::from_rgb(0x1c, 0x1c, 0x1d),
                Color32::from_rgb(0x8c, 0x89, 0x84),
                lit * f,
            )
        });
        let hole = [(x, y - 5.0), (x + 5.0, y), (x, y + 5.0), (x - 5.0, y)];
        cv.g.add(Shape::convex_polygon(
            hole.iter().map(|(x, y)| cv.p(*x, *y)).collect(),
            Color32::from_rgb(0x09, 0x09, 0x09),
            Stroke::NONE,
        ));
    }

    // The speaker: a gold ring, the rubber surround, the ribbed cone and its cap.
    let c = (1343.0, 445.0);
    cv.dot((c.0, c.1 + 7.0), 137.0, Color32::from_black_alpha(130));
    for i in 1..=6u8 {
        cv.circle(c, 132.0 + f32::from(i) * 2.0, 2.4, alpha(GOLD, 46 / i));
    }
    cv.disc(c, 132.0, |a, _| {
        // Lit from the top left and the bottom.
        let lit = 0.5 + 0.5 * ((a + 0.6) * 2.0).cos();
        mix(
            Color32::from_rgb(0x8a, 0x68, 0x34),
            Color32::from_rgb(0xf0, 0xd0, 0x92),
            lit,
        )
    });
    cv.dot(c, 125.0, Color32::from_rgb(0x0e, 0x0e, 0x0f));
    cv.disc(c, 117.0, |a, f| {
        let lit = (0.5 - 0.5 * a.cos()) * ((f - 0.75) * 4.0).clamp(0.0, 1.0);
        mix(
            Color32::from_rgb(0x12, 0x12, 0x13),
            Color32::from_rgb(0x33, 0x32, 0x31),
            lit,
        )
    });
    cv.circle(c, 108.0, 3.0, Color32::from_rgb(0x2c, 0x2c, 0x2d));
    cv.circle(c, 103.0, 4.0, Color32::from_rgb(0x07, 0x07, 0x08));
    cv.disc(c, 97.0, |a, f| {
        let below = 0.5 - 0.5 * a.cos();
        mix(
            Color32::from_rgb(0x0d, 0x0d, 0x0e),
            Color32::from_rgb(0x56, 0x52, 0x4d),
            below * below * (f * 1.25 - 0.15),
        )
    });
    for i in 0..11u8 {
        cv.circle(
            c,
            50.0 + f32::from(i) * 4.3,
            1.0,
            Color32::from_white_alpha(9),
        );
    }
    cv.dot((c.0, c.1 + 5.0), 47.0, Color32::from_black_alpha(160));
    cv.disc((c.0, c.1 + 2.0), 42.0, |a, f| {
        // A dome, shining towards the top left.
        let (x, y) = (f * a.sin(), -f * a.cos());
        let shine = (1.0 - ((x + 0.18).powi(2) + (y + 0.45).powi(2)).sqrt() / 0.75).max(0.0);
        mix(
            Color32::from_rgb(0x0e, 0x0e, 0x0f),
            Color32::from_rgb(0x86, 0x83, 0x7f),
            shine * shine,
        )
    });
}

/// The amplifier's panel: gold rim, light, names and the speaker.
fn panel(cv: &Canvas, model: &str, cabinet: &str) {
    let rect = cv.r(58.0, 232.0, 1551.0, 649.0);
    cv.halo(rect, 30.0, GOLD, 80);
    cv.fill(rect, 30.0, Color32::from_rgb(0x11, 0x11, 0x12));
    cv.outline(
        rect.shrink(7.0 * cv.k),
        24.0,
        1.4,
        Color32::from_rgb(0x2a, 0x24, 0x1a),
    );

    // The light across the top of the panel, with its fainter strands.
    let main = [
        [
            (522.0, 245.0),
            (640.0, 270.0),
            (704.0, 334.0),
            (832.0, 334.0),
        ],
        [
            (832.0, 334.0),
            (940.0, 334.0),
            (990.0, 268.0),
            (1112.0, 265.0),
        ],
    ];
    cv.light(&main, 850.0, 170.0, 1.0);
    for n in 1..=12u8 {
        let t = f32::from(n) / 12.0;
        cv.light(
            &[[
                (730.0 + 20.0 * t, 322.0 - 8.0 * t),
                (850.0, 332.0 - 26.0 * t),
                (920.0, 300.0 - 48.0 * t),
                (1085.0 - 60.0 * t, 268.0 - 34.0 * t),
            ]],
            930.0,
            140.0,
            0.34,
        );
    }
    cv.light(
        &[[
            (700.0, 310.0),
            (800.0, 315.0),
            (860.0, 252.0),
            (932.0, 233.0),
        ]],
        840.0,
        90.0,
        0.28,
    );
    cv.light(
        &[[
            (880.0, 347.0),
            (950.0, 332.0),
            (1000.0, 300.0),
            (1110.0, 304.0),
        ]],
        990.0,
        80.0,
        0.28,
    );

    cv.outline(rect, 30.0, 3.6, Color32::from_rgb(0xdf, 0x9d, 0x3b));
    // Brighter where the light catches the rim.
    cv.light(
        &[
            [(58.0, 262.0), (58.0, 245.0), (71.0, 232.0), (88.0, 232.0)],
            [
                (88.0, 232.0),
                (230.0, 232.0),
                (380.0, 232.0),
                (520.0, 232.0),
            ],
        ],
        90.0,
        260.0,
        0.9,
    );
    cv.light(
        &[[
            (90.0, 649.0),
            (400.0, 649.0),
            (900.0, 649.0),
            (1520.0, 649.0),
        ]],
        620.0,
        420.0,
        0.8,
    );

    cv.text(
        (120.0, 275.0),
        Align2::LEFT_CENTER,
        29.0,
        GOLD_TEXT,
        "PRO WAVE",
        true,
    );
    cv.text(
        (118.0, 330.0),
        Align2::LEFT_CENTER,
        55.0,
        WHITE,
        model,
        false,
    );
    cv.text(
        (120.0, 382.0),
        Align2::LEFT_CENTER,
        29.0,
        GREY,
        cabinet,
        false,
    );
    speaker(cv);
}

/// One knob at `place` of the row, turned to `turn` (0 to 1).
fn knob(cv: &Canvas, place: usize, turn: f32) {
    let c = (knob_x(place), KNOB_Y);
    cv.dot((c.0, c.1 + 9.0), 58.0, Color32::from_black_alpha(140));
    cv.dot(c, 56.0, Color32::from_rgb(0x0a, 0x09, 0x08));
    // The knurled ring, catching light on the upper right.
    for i in 0..96u8 {
        let a = f32::from(i) / 96.0 * TAU;
        let lit = (0.5 + 0.5 * (a - 1.1).cos()).powi(2);
        let color = mix(
            Color32::from_rgb(0x1d, 0x1a, 0x16),
            Color32::from_rgb(0x8d, 0x7c, 0x60),
            lit,
        );
        cv.line(
            (c.0 + 43.0 * a.sin(), c.1 - 43.0 * a.cos()),
            (c.0 + 53.0 * a.sin(), c.1 - 53.0 * a.cos()),
            1.5,
            color,
        );
    }
    // The gold light on the ring, from the lowest setting up to the pointer.
    let (from, to) = (lit_to(0.0), lit_to(turn));
    if to - from > 0.01 {
        for (width, color) in [
            (12.0, alpha(GOLD, 24)),
            (7.5, alpha(GOLD, 60)),
            (4.2, Color32::from_rgb(0xff, 0xcf, 0x78)),
        ] {
            cv.arc(c, 50.0, from, to, width, color);
        }
        cv.dot(
            (c.0 + 50.0 * to.sin(), c.1 - 50.0 * to.cos()),
            3.4,
            Color32::from_rgb(0xff, 0xe0, 0xa4),
        );
    }

    cv.dot(c, 42.0, Color32::from_rgb(0x8c, 0x6e, 0x46));
    cv.disc(c, 40.5, |a, _| {
        let lit = 0.5 + 0.5 * ((a - 2.6) * 2.0).cos();
        mix(
            Color32::from_rgb(0xa9, 0x9f, 0x8f),
            Color32::from_rgb(0xf4, 0xf2, 0xee),
            lit,
        )
    });
    // Brushed metal: two bright and two dark quarters.
    cv.disc(c, 36.5, |a, f| {
        let lit = 0.5 + 0.5 * ((a + 0.35) * 2.0).cos();
        let metal = mix(
            Color32::from_rgb(0x5f, 0x5f, 0x60),
            Color32::from_rgb(0xb4, 0xb3, 0xb1),
            lit,
        );
        mix(Color32::from_rgb(0x8a, 0x89, 0x88), metal, f.sqrt())
    });

    // The pointer, over three quarters of a turn.
    let a = lit_to(turn);
    let at = |r: f32| (c.0 + r * a.sin(), c.1 - r * a.cos());
    cv.line(at(6.0), at(34.0), 9.0, alpha(GOLD, 45));
    cv.line(at(6.0), at(34.0), 4.4, Color32::from_rgb(0xff, 0xe4, 0xae));

    // The two marks at the ends of the travel.
    for side in [-1.0f32, 1.0] {
        let a = side * 2.5;
        cv.line(
            (c.0 + 57.0 * a.sin(), c.1 - 57.0 * a.cos()),
            (c.0 + 67.0 * a.sin(), c.1 - 67.0 * a.cos()),
            3.0,
            Color32::from_rgb(0x75, 0x70, 0x68),
        );
    }
}

/// A drop-down of the bottom row. Returns the choice the user made.
fn choice(
    ui: &mut Ui,
    cv: &Canvas,
    id: &str,
    (x0, x1): (f32, f32),
    names: &[&'static str],
    current: usize,
    enabled: bool,
) -> Option<usize> {
    let rect = cv.r(x0, 706.0, x1, 770.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(rect, ui.scope_id().with(id), sense);
    cv.fill(
        rect.translate(vec2(0.0, 3.0 * cv.k)),
        17.0,
        Color32::from_black_alpha(120),
    );
    let fill = if resp.hovered() && enabled {
        Color32::from_rgb(0x32, 0x35, 0x3b)
    } else {
        Color32::from_rgb(0x28, 0x2a, 0x2f)
    };
    cv.fill(rect, 17.0, fill);
    cv.outline(rect, 17.0, 2.0, Color32::from_rgb(0x4c, 0x4f, 0x56));
    let ink = if enabled { WHITE } else { GREY };
    cv.text(
        (x0 + 26.0, 738.0),
        Align2::LEFT_CENTER,
        32.0,
        ink,
        names[current],
        false,
    );
    cv.line((x1 - 52.0, 733.0), (x1 - 40.0, 745.0), 4.4, ink);
    cv.line((x1 - 40.0, 745.0), (x1 - 28.0, 733.0), 4.4, ink);

    let mut picked = None;
    if enabled {
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(rect.width() - 12.0);
            for (i, name) in names.iter().enumerate() {
                if ui.selectable_label(i == current, *name).clicked() && i != current {
                    picked = Some(i);
                }
            }
        });
    }
    picked
}

/// The microphone's slider, from the edge of the cone to its centre.
fn mic_slider(ui: &mut Ui, cv: &Canvas, mic: f32, enabled: bool, edits: &mut Vec<Edit>) {
    const FROM: f32 = 1263.0;
    const TO: f32 = 1542.0;
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(
        cv.r(FROM - 10.0, 712.0, TO + 10.0, 764.0),
        ui.scope_id().with("amp_mic"),
        sense,
    );
    let mut mic = mic.clamp(0.0, 1.0);
    if enabled && (resp.dragged() || resp.clicked()) {
        if let Some(pointer) = resp.interact_pointer_pos() {
            let x = (pointer.x - cv.at.x) / cv.k;
            mic = ((x - FROM) / (TO - FROM)).clamp(0.0, 1.0);
            edits.push(Edit {
                param: 8,
                value: mic,
                ended: resp.clicked(),
            });
        }
    }
    if resp.drag_stopped() {
        edits.push(Edit {
            param: 8,
            value: mic,
            ended: true,
        });
    }
    let x = FROM + (TO - FROM) * mic;
    let track = cv.r(FROM, 730.0, TO, 747.0);
    cv.fill(track, 9.0, Color32::from_rgb(0x35, 0x37, 0x3d));
    cv.outline(track, 9.0, 2.0, Color32::from_rgb(0x55, 0x58, 0x60));
    for (width, color) in [
        (20.0, alpha(GOLD, 20)),
        (12.0, alpha(GOLD, 55)),
        (6.0, Color32::from_rgb(0xff, 0xcd, 0x70)),
    ] {
        cv.line((FROM + 7.0, 738.5), (x, 738.5), width, color);
    }
    cv.dot((x, 744.0), 25.0, Color32::from_black_alpha(150));
    cv.dot((x, 738.0), 24.0, Color32::from_rgb(0xb4, 0x8a, 0x52));
    cv.dot((x, 737.0), 23.0, Color32::from_rgb(0xe8, 0xe6, 0xe2));
    cv.disc((x, 738.0), 19.5, |a, _| {
        let lit = 0.5 + 0.5 * ((a + 0.35) * 2.0).cos();
        mix(
            Color32::from_rgb(0x63, 0x63, 0x64),
            Color32::from_rgb(0xbd, 0xbc, 0xba),
            lit,
        )
    });
    resp.on_hover_text(tr("From the edge of the cone to its centre"));

    let value = cv.r(1572.0, 710.0, 1691.0, 769.0);
    cv.fill(value, 16.0, Color32::from_rgb(0x20, 0x22, 0x27));
    cv.outline(value, 16.0, 2.0, Color32::from_rgb(0x43, 0x46, 0x4d));
    cv.g.text(
        value.center(),
        Align2::CENTER_CENTER,
        format!("{:.0} %", mic * 100.0),
        FontId::proportional(32.0 * cv.k),
        WHITE,
    );
}

/// Draws the window. Returns the insert as the user left it (Bypass, Reset), the controls
/// they moved, and whether the window stays open.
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
    painted_panel::window(ctx, "amp_window", title, vec2(WIDTH, HEIGHT), |ui, cv| {
        backdrop(cv);
        open = !bars(ui, cv, &mut edited, owner, &BARS);

        let model = shown(&edited, track, slot, 0, beat).round().clamp(0.0, 4.0) as usize;
        let cab = shown(&edited, track, slot, 7, beat).round().clamp(0.0, 3.0) as usize;
        panel(cv, AMP_MODELS[model], AMP_CABS[cab]);

        for (place, (param, label)) in KNOBS.iter().enumerate() {
            let info = &edited.kind.params()[*param];
            let v = shown(&edited, track, slot, *param, beat);
            let x = knob_x(place);
            cv.text((x, 436.0), Align2::CENTER_CENTER, 28.0, WHITE, label, false);
            knob(cv, place, info.to_norm(v));
            cv.text(
                (x, 611.0),
                Align2::CENTER_CENTER,
                28.0,
                WHITE,
                &knob_text(info, v),
                false,
            );
            if editable(track, slot, *param) {
                turn_knob(
                    ui,
                    cv.r(x - 60.0, KNOB_Y - 60.0, x + 60.0, KNOB_Y + 60.0),
                    ("amp_knob", slot, *param),
                    info,
                    v,
                    &mut edits,
                );
            }
        }

        let text =
            |x, label: &str| cv.text((x, 738.0), Align2::LEFT_CENTER, 33.0, WHITE, label, false);
        // Each control starts after its label, so that a long translation is not cut.
        let amp = (60.0 + text(60.0, tr("Amp")) + 22.0).max(150.0);
        if let Some(i) = choice(
            ui,
            cv,
            "amp_model",
            (amp, 553.0),
            &AMP_MODELS,
            model,
            editable(track, slot, 0),
        ) {
            edits.push(Edit {
                param: 0,
                value: i as f32,
                ended: true,
            });
        }
        let at = (601.0 + text(601.0, tr("Cabinet")) + 22.0).max(735.0);
        if let Some(i) = choice(
            ui,
            cv,
            "amp_cab",
            (at, 1138.0),
            &AMP_CABS,
            cab,
            editable(track, slot, 7),
        ) {
            edits.push(Edit {
                param: 7,
                value: i as f32,
                ended: true,
            });
        }
        text(1180.0, tr("Mic"));
        let mic = shown(&edited, track, slot, 8, beat);
        mic_slider(ui, cv, mic, editable(track, slot, 8), &mut edits);

        cv.text(
            (60.0, 815.0),
            Align2::LEFT_CENTER,
            27.0,
            Color32::from_rgb(0x8b, 0x8e, 0x94),
            "Drag a knob to adjust · double-click to reset",
            false,
        );
    });
    (edited, edits, open)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::Meters;
    use crate::model::Project;
    use crate::ui_test::Harness;
    use crate::UiState;
    use egui::PointerButton;
    use prowave_engine::FxKind;

    const SCREEN: (f32, f32) = (1200.0, 800.0);

    /// Where a design place is on the test screen: the window opens in the middle of it.
    fn at(x: f32, y: f32) -> Pos2 {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(SCREEN.0, SCREEN.1));
        let k = painted_panel::scale_for(screen, vec2(WIDTH, HEIGHT));
        screen.center() + (vec2(x, y) - vec2(WIDTH, HEIGHT) / 2.0) * k
    }

    struct Window {
        h: Harness,
        p: Project,
        s: UiState,
    }

    impl Window {
        fn open() -> Self {
            let mut p = Project::empty();
            p.tracks[0].inserts = vec![Insert::new(FxKind::Amp)];
            let mut s = UiState::new();
            s.mixer.fx_window = Some((0, 0));
            let mut w = Window {
                h: Harness::new(SCREEN.0, SCREEN.1),
                p,
                s,
            };
            for _ in 0..3 {
                w.frame();
            }
            w
        }

        fn frame(&mut self) {
            let (p, s) = (&mut self.p, &mut self.s);
            self.h.frame(vec![], |ui| {
                crate::fx_ui::show(ui.ctx(), p, s, &Meters::default())
            });
        }

        fn click(&mut self, pos: Pos2) {
            let (p, s) = (&mut self.p, &mut self.s);
            self.h.click(pos, |ui| {
                crate::fx_ui::show(ui.ctx(), p, s, &Meters::default())
            });
        }

        fn drag(&mut self, from: Pos2, to: Pos2) {
            let (p, s) = (&mut self.p, &mut self.s);
            let path = [from, from.lerp(to, 0.5), to];
            self.h.drag(&path, PointerButton::Primary, |ui| {
                crate::fx_ui::show(ui.ctx(), p, s, &Meters::default())
            });
        }

        fn param(&self, n: usize) -> f32 {
            self.p.tracks[0].inserts[0].params[n]
        }
    }

    #[test]
    fn a_knob_turns_when_dragged_and_resets_on_a_double_click() {
        let mut w = Window::open();
        let gain = at(knob_x(0), KNOB_Y);
        w.drag(gain, gain - vec2(0.0, 40.0));
        assert!(w.param(1) > 14.0, "{}", w.param(1));
        w.click(gain);
        w.click(gain);
        assert_eq!(w.param(1), 12.0);
    }

    #[test]
    fn the_mic_slider_bypass_reset_and_close_work() {
        let mut w = Window::open();
        w.click(at(1542.0, 738.0));
        assert!(w.param(8) > 0.95, "{}", w.param(8));
        w.click(at(1442.0, 133.0));
        assert!(w.p.tracks[0].inserts[0].bypass, "Bypass");
        w.click(at(1620.0, 133.0));
        assert_eq!(w.param(8), 0.5, "Reset");
        w.click(at(1691.0, 42.0));
        assert_eq!(w.s.mixer.fx_window, None, "the close button");
    }

    #[test]
    fn the_cabinet_is_chosen_from_its_list() {
        let mut w = Window::open();
        w.click(at(936.0, 738.0));
        w.frame();
        // The list opens under the drop-down; its second row is the next cabinet.
        let top = at(735.0, 770.0);
        for down in [30.0, 34.0, 38.0, 42.0] {
            w.click(top + vec2(40.0, down));
            if w.param(7) != 0.0 {
                break;
            }
        }
        assert_eq!(w.param(7), 1.0);
    }

    #[test]
    fn the_ring_is_lit_up_to_the_pointer() {
        // Nothing at the lowest setting, three quarters of a turn at the highest.
        assert_eq!(lit_to(0.0), -0.75 * PI);
        assert_eq!(lit_to(0.5), 0.0);
        assert_eq!(lit_to(1.0), 0.75 * PI);
        assert!(lit_to(0.3) < lit_to(0.31));
    }

    #[test]
    fn the_window_fits_a_small_screen() {
        let small = Rect::from_min_size(Pos2::ZERO, vec2(640.0, 400.0));
        let k = painted_panel::scale_for(small, vec2(WIDTH, HEIGHT));
        assert!(WIDTH * k <= 624.0 && HEIGHT * k <= 384.0, "{k}");
    }
}

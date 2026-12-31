//! The Mosaic Decimator's window (Logic: Bitcrusher): orange light on black, five knobs in one
//! glowing panel with a mosaic of pixels at each side. The light of each knob follows its
//! pointer. All knobs are automatable, like the sliders of the other effects.
//!
//! Everything is painted here. Places are given in the design's own units (2000 x 682) and
//! scaled to the screen.

use crate::fx_ui::{knob_text, Edit};
use crate::i18n::tr;
use crate::model::{AutoTarget, Insert, Track};
use crate::overdrive_ui::{bezier, glow, rounded};
use crate::painted_panel::{
    self, alpha, bars, editable, lit_to, mix, shown, turn_knob, Bars, Canvas,
};
use egui::epaint::PathStroke;
use egui::text::{LayoutJob, TextFormat};
use egui::{vec2, Align2, Color32, FontId, Pos2, Sense, Shape, Stroke, Ui};

/// The design's size.
const WIDTH: f32 = 2000.0;
const HEIGHT: f32 = 682.0;

/// The knobs' middles across and their shared height.
const KNOB_X: [f32; 5] = [321.0, 663.0, 998.0, 1336.0, 1675.0];
const KNOB_Y: f32 = 394.0;
/// The width of each value field.
const FIELD_W: [f32; 5] = [194.0, 214.0, 176.0, 190.0, 194.0];
/// Where each knob's icon stands and where its name starts.
const LABEL_X: [(f32, f32); 5] = [
    (283.0, 332.0),
    (616.0, 672.0),
    (941.0, 992.0),
    (1296.0, 1350.0),
    (1603.0, 1652.0),
];
const LABEL_Y: f32 = 272.0;

const ORANGE: Color32 = Color32::from_rgb(0xff, 0x8a, 0x1e);
const AMBER: Color32 = Color32::from_rgb(0xff, 0xb0, 0x2e);
const HOT: Color32 = Color32::from_rgb(0xff, 0xe2, 0xb0);
const CREAM: Color32 = Color32::from_rgb(0xf6, 0xf2, 0xee);

const BARS: Bars = Bars {
    title_x: 345.0,
    title_size: 52.0,
    close_x: 1955.0,
    family: "Drive",
    family_x: 70.0,
    family_y: 139.0,
    accent: ORANGE,
    reset_right: 1948.0,
    reset_width: 176.0,
    bypass_width: 170.0,
    gap: 26.0,
    button_top: 111.0,
    button_bottom: 171.0,
    reset_fill: [
        Color32::from_rgb(0x24, 0x12, 0x08),
        Color32::from_rgb(0x44, 0x20, 0x0a),
    ],
    reset_ring: Color32::from_rgb(0xff, 0xa0, 0x42),
    bypass_fill: [
        Color32::from_rgb(0x17, 0x14, 0x13),
        Color32::from_rgb(0x2a, 0x25, 0x22),
    ],
    bypass_ring: Color32::from_rgb(0x4c, 0x46, 0x42),
};

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// A filament of orange light along `points`, brightest about `peak` (a design x).
fn beam(cv: &Canvas, points: &[(f32, f32)], peak: f32, spread: f32, strength: f32) {
    let points: Vec<Pos2> = points.iter().map(|(x, y)| cv.p(*x, *y)).collect();
    let peak = cv.p(peak, 0.0).x;
    let spread = (spread * cv.k).max(1.0);
    for (width, a) in [(26.0, 8.0), (14.0, 18.0), (7.0, 52.0), (2.8, 245.0)] {
        let core = width < 3.0;
        let stroke = PathStroke::new_uv(width * cv.k, move |_, pos| {
            let d = (pos.x - peak) / spread;
            let lit = (-d * d).exp();
            let color = if core {
                mix(ORANGE, HOT, lit)
            } else {
                mix(rgb(0x9a, 0x3a, 0x06), ORANGE, lit)
            };
            alpha(color, (a * strength * (0.3 + 0.7 * lit)).min(255.0) as u8)
        });
        cv.g.add(Shape::line(points.clone(), stroke));
    }
}

/// Columns of square pixels standing on `bottom`, `heights` of them, fading upwards.
fn mosaic(cv: &Canvas, x: f32, bottom: f32, size: f32, heights: &[u8], strength: f32) {
    for (col, &h) in heights.iter().enumerate() {
        for row in 0..h {
            let px = x + col as f32 * (size + 4.0);
            let py = bottom - f32::from(row + 1) * (size + 4.0);
            // A fixed scatter of brighter and darker pixels.
            let n = (col * 7 + usize::from(row) * 13) % 5;
            let fade = 1.0 - 0.6 * f32::from(row) / f32::from(h.max(1));
            let a = (255.0 * strength * fade * (0.45 + 0.12 * n as f32)).min(255.0) as u8;
            let color = if n >= 3 { AMBER } else { ORANGE };
            cv.fill(cv.r(px, py, px + size, py + size), 2.0, alpha(color, a));
        }
    }
}

/// The background, the title bar's wave of light and pixels, and the two marks by the title.
fn backdrop(cv: &Canvas) {
    cv.fill(cv.r(0.0, 0.0, WIDTH, HEIGHT), 24.0, rgb(0x0d, 0x0b, 0x0b));
    cv.fill(cv.r(0.0, 0.0, WIDTH, 92.0), 24.0, rgb(0x12, 0x0d, 0x0b));
    cv.fill(cv.r(0.0, 46.0, WIDTH, 92.0), 0.0, rgb(0x12, 0x0d, 0x0b));

    glow(cv, (1230.0, 40.0), 300.0, 52.0, ORANGE, 46);
    let wave = bezier(&[
        [
            (930.0, 90.0),
            (1080.0, 90.0),
            (1110.0, 10.0),
            (1230.0, 10.0),
        ],
        [
            (1230.0, 10.0),
            (1340.0, 10.0),
            (1420.0, 80.0),
            (1550.0, 78.0),
        ],
        [
            (1550.0, 78.0),
            (1620.0, 76.0),
            (1650.0, 60.0),
            (1720.0, 66.0),
        ],
    ]);
    beam(cv, &wave, 1200.0, 320.0, 1.6);
    let veil = bezier(&[[
        (960.0, 90.0),
        (1140.0, 76.0),
        (1180.0, 26.0),
        (1500.0, 74.0),
    ]]);
    beam(cv, &veil, 1180.0, 160.0, 0.45);
    mosaic(
        cv,
        1432.0,
        86.0,
        15.0,
        &[3, 1, 2, 2, 4, 3, 4, 2, 3, 4, 3, 4, 2, 3],
        0.8,
    );
    mosaic(cv, 1736.0, 44.0, 15.0, &[1, 0, 0, 1], 0.45);

    cv.line((0.0, 92.0), (WIDTH, 92.0), 2.0, rgb(0x3a, 0x2a, 0x20));
    let under = bezier(&[[(600.0, 92.0), (900.0, 92.0), (1300.0, 92.0), (1600.0, 92.0)]]);
    beam(cv, &under, 1000.0, 180.0, 0.6);
    cv.line((35.0, 186.0), (1965.0, 186.0), 2.0, rgb(0x2e, 0x28, 0x26));
    cv.outline(
        cv.r(1.0, 1.0, WIDTH - 1.0, HEIGHT - 1.0),
        24.0,
        2.0,
        rgb(0x2a, 0x22, 0x20),
    );

    // A chip with a little bar graph in it.
    let chip = cv.r(122.0, 20.0, 176.0, 74.0);
    cv.halo(chip, 9.0, ORANGE, 40);
    cv.outline(chip, 9.0, 5.0, AMBER);
    for i in 0..3u8 {
        let o = 135.0 + f32::from(i) * 14.0;
        cv.line((o, 12.0), (o, 20.0), 4.0, AMBER);
        cv.line((o, 74.0), (o, 82.0), 4.0, AMBER);
        let o = o - 102.0;
        cv.line((114.0, o), (122.0, o), 4.0, AMBER);
        cv.line((176.0, o), (184.0, o), 4.0, AMBER);
    }
    mosaic(cv, 134.0, 64.0, 6.0, &[2, 3, 4], 1.0);

    // A pulse of signal.
    let pulse: Vec<Pos2> = [
        (238.0, 44.0),
        (252.0, 44.0),
        (259.0, 30.0),
        (268.0, 66.0),
        (277.0, 20.0),
        (286.0, 54.0),
        (292.0, 44.0),
        (303.0, 44.0),
    ]
    .iter()
    .map(|(x, y)| cv.p(*x, *y))
    .collect();
    for (width, color) in [
        (13.0, alpha(ORANGE, 28)),
        (8.0, alpha(ORANGE, 66)),
        (4.0, AMBER),
    ] {
        cv.g.add(Shape::line(pulse.clone(), Stroke::new(width * cv.k, color)));
    }
}

/// The panel the knobs stand in: a lit rim, pixels at both sides and thin dividers.
fn knob_panel(cv: &Canvas) {
    cv.fill(
        cv.r(24.0, 202.0, 1976.0, 586.0),
        76.0,
        rgb(0x17, 0x11, 0x0e),
    );
    cv.outline(
        cv.r(24.0, 202.0, 1976.0, 586.0),
        76.0,
        2.0,
        rgb(0x4a, 0x32, 0x22),
    );
    cv.fill(
        cv.r(38.0, 216.0, 1962.0, 573.0),
        66.0,
        rgb(0x10, 0x0d, 0x0c),
    );
    glow(cv, (1000.0, 573.0), 900.0, 56.0, ORANGE, 30);

    let left = [8, 11, 9, 7, 5, 4, 2];
    let right = [2, 4, 5, 7, 9, 11, 8];
    glow(cv, (90.0, 450.0), 110.0, 150.0, ORANGE, 46);
    glow(cv, (1910.0, 450.0), 110.0, 150.0, ORANGE, 46);
    mosaic(cv, 50.0, 542.0, 16.0, &left, 0.9);
    mosaic(cv, 1814.0, 542.0, 16.0, &right, 0.9);

    let rim: Vec<(f32, f32)> = rounded(38.0, 216.0, 1962.0, 573.0, 66.0);
    beam(cv, &rim, 700.0, 1500.0, 1.0);
    let top = bezier(&[[
        (260.0, 216.0),
        (600.0, 216.0),
        (900.0, 216.0),
        (1200.0, 216.0),
    ]]);
    beam(cv, &top, 620.0, 260.0, 0.9);
    let bottom = bezier(&[[
        (500.0, 573.0),
        (800.0, 573.0),
        (1200.0, 573.0),
        (1500.0, 573.0),
    ]]);
    beam(cv, &bottom, 1000.0, 360.0, 0.9);

    for x in [494.0, 832.0, 1168.0, 1504.0] {
        cv.line((x, 263.0), (x, 553.0), 1.8, rgb(0x34, 0x2a, 0x26));
    }
}

/// The small picture beside a knob's name, centred on `x`.
fn icon(cv: &Canvas, param: usize, x: f32) {
    let y = LABEL_Y;
    match param {
        // Bits: a stair of pixels.
        0 => {
            for (col, h) in [1u8, 2, 4, 3, 2].into_iter().enumerate() {
                for row in 0..h {
                    let px = x - 23.0 + col as f32 * 10.0;
                    let py = y + 11.0 - f32::from(row) * 10.0;
                    cv.fill(cv.r(px, py, px + 7.5, py + 7.5), 1.0, AMBER);
                }
            }
        }
        // Rate: a wave running into samples.
        1 => {
            let wave = bezier(&[
                [
                    (x - 28.0, y),
                    (x - 20.0, y - 20.0),
                    (x - 8.0, y - 20.0),
                    (x, y),
                ],
                [
                    (x, y),
                    (x + 6.0, y + 18.0),
                    (x + 16.0, y + 18.0),
                    (x + 20.0, y + 4.0),
                ],
            ]);
            let wave: Vec<Pos2> = wave.iter().map(|(x, y)| cv.p(*x, *y)).collect();
            cv.g.add(Shape::line(wave, Stroke::new(5.0 * cv.k, AMBER)));
            cv.dot((x + 28.0, y), 3.6, AMBER);
        }
        // Dither: a grid of dots.
        2 => {
            for i in 0..3u8 {
                for j in 0..3u8 {
                    let at = (
                        x + (f32::from(i) - 1.0) * 15.0,
                        y + (f32::from(j) - 1.0) * 15.0,
                    );
                    cv.dot(at, 4.0, AMBER);
                }
            }
        }
        // Mix: two rings that overlap.
        3 => {
            cv.circle((x - 10.0, y), 16.0, 4.6, AMBER);
            cv.circle((x + 10.0, y), 16.0, 4.6, AMBER);
        }
        // Output: an arrow into a tray.
        _ => {
            cv.line((x, y - 20.0), (x, y + 5.0), 4.6, AMBER);
            cv.line((x - 10.0, y - 5.0), (x, y + 5.0), 4.6, AMBER);
            cv.line((x + 10.0, y - 5.0), (x, y + 5.0), 4.6, AMBER);
            cv.line((x - 18.0, y + 6.0), (x - 18.0, y + 17.0), 4.6, AMBER);
            cv.line((x - 18.0, y + 17.0), (x + 18.0, y + 17.0), 4.6, AMBER);
            cv.line((x + 18.0, y + 17.0), (x + 18.0, y + 6.0), 4.6, AMBER);
        }
    }
}

/// One knob at `x`, turned to `turn` (0 to 1): the ring is lit from the start up to the
/// pointer and no further, and its halo grows with the turn.
fn knob(cv: &Canvas, x: f32, turn: f32) {
    let c = (x, KNOB_Y);
    let turn = turn.clamp(0.0, 1.0);
    glow(cv, c, 106.0, 106.0, ORANGE, (16.0 + 44.0 * turn) as u8);
    cv.dot((c.0, c.1 + 9.0), 68.0, Color32::from_black_alpha(170));
    let (from, to, end) = (lit_to(0.0), lit_to(turn), lit_to(1.0));
    cv.arc(c, 76.0, from, end, 6.0, rgb(0x34, 0x2a, 0x26));
    if to - from > 0.01 {
        for (width, color) in [
            (19.0, alpha(ORANGE, 26)),
            (12.0, alpha(ORANGE, 68)),
            (7.0, AMBER),
            (2.4, HOT),
        ] {
            cv.arc(c, 76.0, from, to, width, color);
        }
    }

    // The dark collar, then the brushed metal cap.
    cv.dot(c, 67.0, rgb(0x09, 0x07, 0x07));
    cv.circle(c, 64.0, 1.6, rgb(0x4a, 0x40, 0x3a));
    cv.disc(c, 59.0, |a, _| {
        let lit = 0.5 + 0.5 * (a + 0.5).cos();
        mix(rgb(0x22, 0x1e, 0x1c), rgb(0x9a, 0x92, 0x8a), lit * lit)
    });
    cv.disc(c, 54.0, |a, f| {
        let lit = 0.5 + 0.5 * ((a + 0.5) * 2.0).cos();
        let metal = mix(rgb(0x45, 0x40, 0x3c), rgb(0xb4, 0xac, 0xa4), lit * lit);
        mix(rgb(0x78, 0x72, 0x6c), metal, f.sqrt())
    });
    for i in 1..13u8 {
        let shade = if i % 2 == 0 {
            Color32::from_white_alpha(12)
        } else {
            Color32::from_black_alpha(20)
        };
        cv.circle(c, f32::from(i) * 4.1, 1.0, shade);
    }

    let a = lit_to(turn);
    let at = |r: f32| (c.0 + r * a.sin(), c.1 - r * a.cos());
    cv.line(at(20.0), at(48.0), 7.0, Color32::WHITE);
    cv.dot(at(20.0), 3.5, Color32::WHITE);
    cv.dot(at(48.0), 3.5, Color32::WHITE);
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
        "mosaic_window",
        title,
        vec2(WIDTH, HEIGHT),
        |ui: &mut Ui, cv| {
            backdrop(cv);
            open = !bars(ui, cv, &mut edited, owner, &BARS);
            knob_panel(cv);

            let params = edited.kind.params();
            for (param, info) in params.iter().enumerate().take(KNOB_X.len()) {
                let v = shown(&edited, track, slot, param, beat);
                let x = KNOB_X[param];
                let free = editable(track, slot, param);
                let target = AutoTarget::Fx {
                    slot: slot as u8,
                    param: param as u8,
                };
                let ink = if free { CREAM } else { rgb(0x7c, 0x72, 0x6c) };
                let (icon_x, name_x) = LABEL_X[param];
                icon(cv, param, icon_x);
                cv.text(
                    (name_x, LABEL_Y),
                    Align2::LEFT_CENTER,
                    31.0,
                    ink,
                    info.name,
                    false,
                );
                knob(cv, x, info.to_norm(v));
                // A dot by a knob that has a lane, as on the other effects' knobs.
                if !track.auto.lane(target).is_empty() {
                    cv.dot((x - 92.0, 320.0), 6.0, ORANGE);
                    ui.interact(
                        cv.r(x - 104.0, 308.0, x - 80.0, 332.0),
                        ui.scope_id().with(("mosaic_automated", slot, param)),
                        Sense::hover(),
                    )
                    .on_hover_text(tr("Automated"));
                }
                let half = FIELD_W[param] / 2.0;
                let field = cv.r(x - half, 480.0, x + half, 536.0);
                cv.fill(field, 28.0, rgb(0x14, 0x10, 0x0f));
                cv.outline(field, 28.0, 2.2, rgb(0x5e, 0x48, 0x3a));
                cv.text(
                    (x, 508.0),
                    Align2::CENTER_CENTER,
                    32.0,
                    ink,
                    &knob_text(info, v),
                    true,
                );
                if free {
                    turn_knob(
                        ui,
                        cv.r(x - 82.0, KNOB_Y - 82.0, x + 82.0, KNOB_Y + 82.0),
                        ("mosaic_knob", slot, param),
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
            font_id: FontId::proportional(28.0 * cv.k),
            italics: true,
            color: rgb(0xd8, 0xc2, 0xaa),
            ..Default::default()
        },
    );
    let galley = cv.g.layout_job(job);
    let at: Pos2 = cv.p(57.0, 627.0) - vec2(0.0, galley.size().y / 2.0);
    cv.g.galley(at, galley, CREAM);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::Meters;
    use crate::model::Project;
    use crate::ui_test::Harness;
    use crate::UiState;
    use egui::{PointerButton, Rect};
    use prowave_engine::FxKind;

    const SCREEN: (f32, f32) = (1200.0, 800.0);

    /// Where a design place is on the test screen: the window opens in the middle of it.
    fn on_screen(x: f32, y: f32) -> Pos2 {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(SCREEN.0, SCREEN.1));
        let k = painted_panel::scale_for(screen, vec2(WIDTH, HEIGHT));
        screen.center() + (vec2(x, y) - vec2(WIDTH, HEIGHT) / 2.0) * k
    }

    #[test]
    fn every_knob_turns_to_both_ends_and_resets_and_the_window_closes() {
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Decimator)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let mut h = Harness::new(SCREEN.0, SCREEN.1);
        macro_rules! ui {
            () => {
                |ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &Meters::default())
            };
        }
        h.settle(ui!());
        for (param, info) in FxKind::Decimator.params().iter().enumerate() {
            let knob = on_screen(KNOB_X[param], KNOB_Y);
            for (dy, end) in [(-400.0, info.max), (400.0, info.min)] {
                // A second passes, so that the press is not part of a double click.
                for _ in 0..60 {
                    h.frame(vec![], ui!());
                }
                let path: Vec<Pos2> = (0..=20)
                    .map(|i| knob + vec2(0.0, dy * i as f32 / 20.0))
                    .collect();
                h.drag(&path, PointerButton::Primary, ui!());
                let got = p.tracks[0].inserts[0].params[param];
                assert!(
                    (got - end).abs() <= end.abs().max(1.0) * 1e-3,
                    "{} reaches {end}: {got}",
                    info.name
                );
            }
            for _ in 0..60 {
                h.frame(vec![], ui!());
            }
            h.click(knob, ui!());
            h.click(knob, ui!());
            assert_eq!(p.tracks[0].inserts[0].params[param], info.default);
        }
        h.click(on_screen(1955.0, 42.0), ui!());
        assert_eq!(s.mixer.fx_window, None, "the close button");
    }
}

//! The Compressor's window, "Dynamic Compressor" (Logic: Compressor): violet light on black
//! glass, the transfer curve over a gain reduction meter, and five knobs. The light of each
//! knob follows its pointer. All knobs are automatable, like the sliders of the other effects.
//!
//! The still parts of the design (title, rims, waves, knob names and icons, hint) are one
//! picture; everything that changes is painted over it. Places are given in the design's own
//! units (1620 x 971) and scaled to the screen.

use crate::fx_ui::Edit;
use crate::i18n::{tr, trf};
use crate::model::{AutoTarget, Insert, Track};
use crate::overdrive_ui::glow;
use crate::painted_panel::{self, alpha, editable, lit_to, mix, shown, turn_knob, Canvas};
use egui::epaint::Mesh;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, TextureOptions, Ui};

/// The design's size.
const WIDTH: f32 = 1620.0;
const HEIGHT: f32 = 971.0;

const PLATE_PNG: &[u8] = include_bytes!("../assets/compressor_panel.png");

/// The knobs' middles across and their shared height.
const KNOB_X: [f32; 5] = [266.0, 542.0, 813.0, 1087.0, 1360.0];
const KNOB_Y: f32 = 739.0;

/// The graph: its left, top, right and bottom, and the decibels it spans both ways.
const PLOT: [f32; 4] = [152.0, 216.0, 1459.0, 517.0];
const SPAN: f32 = 60.0;

/// The meter's segments and the gain reduction that lights all of them.
const SEGMENTS: usize = 21;
const METER_DB: f32 = 24.0;

const VIOLET: Color32 = Color32::from_rgb(0xb0, 0x55, 0xf5);
const BRIGHT: Color32 = Color32::from_rgb(0xd9, 0x6c, 0xff);
const PALE: Color32 = Color32::from_rgb(0xf0, 0xdc, 0xff);
const INK: Color32 = Color32::from_rgb(0xf4, 0xf2, 0xf8);
const DIM: Color32 = Color32::from_rgb(0x70, 0x68, 0x80);
const AXIS: Color32 = Color32::from_rgb(0xcd, 0xc8, 0xd8);

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// The picture of the still parts, loaded once and kept.
fn backdrop(ui: &Ui, cv: &Canvas) {
    let id = egui::Id::unique("compressor_plate");
    let kept = ui.data(|d| d.get_temp::<egui::TextureHandle>(id));
    let texture = kept.or_else(|| {
        let png = eframe::icon_data::from_png_bytes(PLATE_PNG).ok()?;
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [png.width as usize, png.height as usize],
            &png.rgba,
        );
        let texture = ui.load_texture("compressor_plate", image, TextureOptions::LINEAR);
        ui.data_mut(|d| d.insert_temp(id, texture.clone()));
        Some(texture)
    });
    let all = cv.r(0.0, 0.0, WIDTH, HEIGHT);
    match texture {
        Some(t) => {
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            cv.g.image(t.id(), all, uv, Color32::WHITE);
        }
        None => cv.fill(all, 0.0, rgb(0x08, 0x05, 0x10)),
    }
}

fn label(cv: &Canvas, at: (f32, f32), align: Align2, size: f32, color: Color32, text: &str) {
    cv.text(at, align, size, color, text, false);
}

/// The close button, Bypass (lit while the effect is bypassed) and Reset. Returns whether
/// the window was closed.
fn buttons(ui: &mut Ui, cv: &Canvas, edited: &mut Insert) -> bool {
    let hit = |rect: Rect, name: &str| ui.interact(rect, ui.scope_id().with(name), Sense::click());
    let close = hit(cv.r(1550.0, 8.0, 1610.0, 66.0), "compressor_close");
    if close.hovered() {
        cv.dot((1579.5, 36.5), 25.0, alpha(VIOLET, 60));
    }

    let bypass = cv.r(1287.0, 97.0, 1433.0, 144.0);
    let resp = hit(bypass, "compressor_bypass");
    if edited.bypass {
        cv.fill(bypass, 23.0, VIOLET);
    } else if resp.hovered() {
        cv.fill(bypass, 23.0, alpha(VIOLET, 45));
    }
    let ink = if edited.bypass { Color32::BLACK } else { INK };
    label(
        cv,
        (1361.0, 121.0),
        Align2::CENTER_CENTER,
        27.0,
        ink,
        tr("Bypass"),
    );
    if resp.clicked() {
        edited.bypass = !edited.bypass;
    }

    let reset = cv.r(1454.0, 97.0, 1592.0, 144.0);
    let resp = hit(reset, "compressor_reset");
    if resp.hovered() {
        cv.fill(reset, 23.0, alpha(VIOLET, 55));
    }
    label(
        cv,
        (1523.0, 121.0),
        Align2::CENTER_CENTER,
        27.0,
        INK,
        tr("Reset"),
    );
    if resp.clicked() {
        edited.params = edited.kind.defaults();
    }
    close.clicked()
}

fn db_x(db: f32) -> f32 {
    PLOT[0] + (db.clamp(-SPAN, 0.0) + SPAN) / SPAN * (PLOT[2] - PLOT[0])
}

/// Not clamped above: the make-up gain can lift the curve out of the graph, where it is
/// clipped.
fn db_y(db: f32) -> f32 {
    PLOT[3] - (db + SPAN) / SPAN * (PLOT[3] - PLOT[1])
}

/// The static transfer curve with its threshold, and the gain reduction readout.
fn graph(cv: &Canvas, threshold: f32, ratio: f32, makeup: f32, reduction: f32) {
    let [left, top, right, bottom] = PLOT;
    let grid = rgb(0x26, 0x21, 0x36);
    for i in 0..=6 {
        let db = 0.0 - 10.0 * i as f32;
        let y = db_y(db);
        cv.line((left, y), (right, y), 1.4, grid);
        let text = format!("{db:.0} dB");
        label(cv, (134.0, y), Align2::RIGHT_CENTER, 21.0, AXIS, &text);
    }
    for i in 0..=5 {
        let db = -SPAN + 12.0 * i as f32;
        let x = db_x(db);
        cv.line((x, top), (x, bottom), 1.4, grid);
        let align = match i {
            0 => Align2::LEFT_CENTER,
            5 => Align2::RIGHT_CENTER,
            _ => Align2::CENTER_CENTER,
        };
        let text = format!("{db:.0} dB");
        label(cv, (x, 542.0), align, 21.0, AXIS, &text);
    }
    cv.outline(
        cv.r(left, top, right, bottom),
        2.0,
        1.6,
        rgb(0x3a, 0x34, 0x4c),
    );
    // What would come out untouched.
    cv.line((left, bottom), (right, top), 2.0, rgb(0x4a, 0x45, 0x5c));

    let out = |x: f32| {
        let y = if x <= threshold {
            x
        } else {
            threshold + (x - threshold) / ratio
        };
        y + makeup
    };
    // The corner of the curve is a point of its own, so that it stays sharp.
    let mut xs: Vec<f32> = (0..=120).map(|i| -SPAN + SPAN * i as f32 / 120.0).collect();
    xs.push(threshold.clamp(-SPAN, 0.0));
    xs.sort_by(f32::total_cmp);

    let mut inside = cv.clone();
    inside.g = cv.g.with_clip_rect(cv.r(left, top, right, bottom));
    let mut mesh = Mesh::default();
    for (i, x) in xs.iter().enumerate() {
        let (px, py) = (db_x(*x), db_y(out(*x)));
        mesh.colored_vertex(cv.p(px, py), alpha(VIOLET, 62));
        mesh.colored_vertex(cv.p(px, bottom), alpha(VIOLET, 10));
        if i > 0 {
            let n = 2 * i as u32;
            mesh.add_triangle(n - 2, n, n - 1);
            mesh.add_triangle(n, n + 1, n - 1);
        }
    }
    inside.g.add(Shape::mesh(mesh));
    let points: Vec<Pos2> = xs.iter().map(|x| cv.p(db_x(*x), db_y(out(*x)))).collect();
    for (width, color) in [
        (18.0, alpha(VIOLET, 22)),
        (10.0, alpha(VIOLET, 70)),
        (5.0, BRIGHT),
        (2.6, PALE),
    ] {
        let stroke = Stroke::new(width * cv.k, color);
        inside.g.add(Shape::line(points.clone(), stroke));
    }

    // The threshold: its value in a chip, a dashed line, and the corner of the curve.
    let x = db_x(threshold);
    let mut y = 246.0;
    while y < bottom {
        cv.line((x, y), (x, (y + 9.0).min(bottom)), 2.0, BRIGHT);
        y += 15.0;
    }
    let chip_x = x.clamp(left + 55.0, right - 55.0);
    let chip = cv.r(chip_x - 54.0, 209.0, chip_x + 54.0, 246.0);
    cv.fill(chip, 19.0, rgb(0x14, 0x0a, 0x24));
    cv.outline(chip, 19.0, 2.0, VIOLET);
    let text = format!("{threshold:.0} dB");
    cv.text(
        (chip_x, 228.0),
        Align2::CENTER_CENTER,
        24.0,
        BRIGHT,
        &text,
        true,
    );
    let knee = (x, db_y(out(threshold.clamp(-SPAN, 0.0))));
    if knee.1 >= top {
        glow(cv, knee, 26.0, 26.0, BRIGHT, 110);
        cv.dot(knee, 9.0, rgb(0x2a, 0x12, 0x45));
        cv.circle(knee, 9.5, 4.0, PALE);
    }

    let value = format!("{:.1}", reduction);
    let whole = trf("Gain Reduction: {} dB", &[&value]);
    let at = whole.find(&value).unwrap_or(whole.len());
    let (name, number) = whole.split_at(at);
    let w = cv.width_of(name, 23.0);
    let end = 193.0 + w + 6.0 + cv.width_of(number, 23.0);
    let readout = cv.r(172.0, 482.0, (end + 24.0).max(456.0), 521.0);
    cv.fill(readout, 20.0, alpha(rgb(0x0e, 0x08, 0x1a), 240));
    cv.outline(readout, 20.0, 2.0, rgb(0x3d, 0x2a, 0x5c));
    label(cv, (193.0, 501.0), Align2::LEFT_CENTER, 23.0, INK, name);
    cv.text(
        (193.0 + w + 6.0, 501.0),
        Align2::LEFT_CENTER,
        23.0,
        BRIGHT,
        number,
        true,
    );
}

/// The gain reduction in lit segments, from the bottom up.
fn meter(cv: &Canvas, reduction: f32) {
    let lit = (reduction / METER_DB * SEGMENTS as f32).ceil() as usize;
    for i in 0..SEGMENTS {
        let y = 496.0 - 13.2 * i as f32;
        let segment = cv.r(1511.0, y, 1551.0, y + 8.0);
        if i < lit {
            cv.halo(segment, 2.0, VIOLET, 30);
            cv.fill(segment, 2.0, BRIGHT);
        } else {
            let fade = 1.0 - i as f32 / SEGMENTS as f32;
            cv.fill(
                segment,
                2.0,
                alpha(VIOLET, (18.0 + 70.0 * fade * fade) as u8),
            );
        }
    }
}

/// One knob at `x`, turned to `turn` (0 to 1): the ring is lit from the start up to the
/// pointer and no further.
fn knob(cv: &Canvas, x: f32, turn: f32, free: bool) {
    let c = (x, KNOB_Y);
    let turn = turn.clamp(0.0, 1.0);
    let light = if free { VIOLET } else { DIM };
    let core = if free { PALE } else { AXIS };
    glow(cv, c, 100.0, 100.0, light, (10.0 + 30.0 * turn) as u8);
    cv.dot((c.0, c.1 + 7.0), 63.0, Color32::from_black_alpha(160));
    let (from, to, end) = (lit_to(0.0), lit_to(turn), lit_to(1.0));
    cv.arc(c, 71.0, from, end, 5.0, rgb(0x22, 0x1b, 0x30));
    if to - from > 0.01 {
        for (width, color) in [
            (16.0, alpha(light, 24)),
            (10.0, alpha(light, 70)),
            (6.0, light),
            (2.4, core),
        ] {
            cv.arc(c, 71.0, from, to, width, color);
        }
    }

    // The dark collar, the bevel and the brushed metal cap.
    cv.dot(c, 63.0, rgb(0x0b, 0x09, 0x10));
    cv.disc(c, 57.0, |a, _| {
        let lit = 0.5 + 0.5 * a.cos();
        mix(rgb(0x1a, 0x18, 0x1f), rgb(0x8c, 0x88, 0x96), lit * lit)
    });
    cv.disc(c, 54.0, |a, f| {
        let lit = 0.5 + 0.5 * ((a - 0.7) * 2.0).cos();
        let top = 0.5 + 0.5 * a.cos();
        let metal = mix(
            rgb(0x25, 0x23, 0x2a),
            rgb(0x6c, 0x68, 0x74),
            lit * lit * 0.65 + top * 0.35,
        );
        mix(rgb(0x3e, 0x3b, 0x45), metal, f.sqrt())
    });
    for i in 1..13u8 {
        let shade = if i % 2 == 0 {
            Color32::from_white_alpha(4)
        } else {
            Color32::from_black_alpha(10)
        };
        cv.circle(c, f32::from(i) * 4.2, 1.0, shade);
    }

    let a = lit_to(turn);
    let at = |r: f32| (c.0 + r * a.sin(), c.1 - r * a.cos());
    cv.line(at(17.0), at(49.0), 6.0, Color32::WHITE);
    cv.dot(at(17.0), 3.0, Color32::WHITE);
    cv.dot(at(49.0), 3.0, Color32::WHITE);
}

/// A knob's value, written as the design does.
fn value_text(param: usize, v: f32) -> String {
    match param {
        1 => format!("{v:.1} :1"),
        2 | 3 => format!("{v:.1} ms"),
        _ => format!("{v:+.1} dB"),
    }
}

/// The strip's name in the chip beside the title. A long name widens the chip, and one too
/// long even for that ends in an ellipsis.
fn strip_name(cv: &Canvas, owner: &str) {
    const SIZE: f32 = 25.0;
    let wanted = cv.width_of(owner, SIZE) + 40.0;
    let width = wanted.clamp(110.0, 320.0);
    if wanted > 110.0 {
        let chip = cv.r(802.0, 16.0, 802.0 + width, 61.0);
        cv.fill(chip, 22.0, rgb(0x0e, 0x08, 0x1a));
        cv.outline(chip, 22.0, 2.0, rgb(0x3d, 0x2a, 0x5c));
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        owner.to_owned(),
        FontId::proportional(SIZE * cv.k),
        INK,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((width - 32.0) * cv.k);
    let galley = cv.g.layout_job(job);
    let at = cv.p(802.0 + width / 2.0, 38.5) - galley.size() / 2.0;
    cv.g.galley(at, galley, INK);
}

/// Draws the window. Returns the insert as the user left it (Bypass, Reset), the knobs they
/// moved, and whether the window stays open. `reduction` is the live gain reduction in dB.
pub(crate) fn window(
    ctx: &egui::Context,
    insert: &Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    owner: &str,
    reduction: f32,
) -> (Insert, Vec<Edit>, bool) {
    let mut edited = *insert;
    let mut edits = Vec::new();
    let mut open = true;
    let title = format!("{owner} · {}", insert.label());
    let reduction = reduction.clamp(0.0, METER_DB);
    painted_panel::window(
        ctx,
        "compressor_window",
        title,
        egui::vec2(WIDTH, HEIGHT),
        |ui: &mut Ui, cv| {
            backdrop(ui, cv);
            open = !buttons(ui, cv, &mut edited);
            strip_name(cv, owner);

            let v: [f32; 5] = std::array::from_fn(|param| shown(&edited, track, slot, param, beat));
            graph(cv, v[0], v[1].max(1.0), v[4], reduction);
            meter(cv, reduction);

            let params = edited.kind.params();
            for (param, info) in params.iter().enumerate().take(KNOB_X.len()) {
                let x = KNOB_X[param];
                let free = editable(track, slot, param);
                knob(cv, x, info.to_norm(v[param]), free);
                // A dot by a knob that has a lane, as on the other effects' knobs.
                let target = AutoTarget::Fx {
                    slot: slot as u8,
                    param: param as u8,
                };
                if !track.auto.lane(target).is_empty() {
                    cv.dot((x - 82.0, 672.0), 6.0, BRIGHT);
                    ui.interact(
                        cv.r(x - 94.0, 660.0, x - 70.0, 684.0),
                        ui.scope_id().with(("compressor_automated", slot, param)),
                        Sense::hover(),
                    )
                    .on_hover_text(tr("Automated"));
                }
                let ink = if free { INK } else { DIM };
                let text = value_text(param, v[param]);
                label(
                    cv,
                    (x + 1.0, 838.0),
                    Align2::CENTER_CENTER,
                    28.0,
                    ink,
                    &text,
                );
                if free {
                    turn_knob(
                        ui,
                        cv.r(x - 76.0, KNOB_Y - 76.0, x + 76.0, KNOB_Y + 76.0),
                        ("compressor_knob", slot, param),
                        info,
                        v[param],
                        &mut edits,
                    );
                }
            }
        },
    );
    (edited, edits, open)
}

/// Where the middle of knob `param` is on a screen of `screen`: the window opens in the
/// middle of it.
#[cfg(test)]
pub(crate) fn knob_at(screen: Rect, param: usize) -> Pos2 {
    let design = egui::vec2(WIDTH, HEIGHT);
    let k = painted_panel::scale_for(screen, design);
    screen.center() + (egui::vec2(KNOB_X[param], KNOB_Y) - design / 2.0) * k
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

    #[test]
    fn the_picture_is_the_size_of_the_design() {
        let png = eframe::icon_data::from_png_bytes(PLATE_PNG).expect("the picture decodes");
        assert_eq!((png.width, png.height), (WIDTH as u32, HEIGHT as u32));
    }

    #[test]
    fn every_knob_turns_to_both_ends_and_resets_and_the_window_closes() {
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Compressor)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let mut h = Harness::new(1200.0, 800.0);
        let screen = Rect::from_min_size(Pos2::ZERO, h.size);
        macro_rules! ui {
            () => {
                |ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &Meters::default())
            };
        }
        h.settle(ui!());
        for (param, info) in FxKind::Compressor.params().iter().enumerate() {
            let knob = knob_at(screen, param);
            for (dy, end) in [(-400.0, info.max), (400.0, info.min)] {
                // A second passes, so that the press is not part of a double click.
                for _ in 0..60 {
                    h.frame(vec![], ui!());
                }
                let path: Vec<Pos2> = (0..=20)
                    .map(|i| knob + egui::vec2(0.0, dy * i as f32 / 20.0))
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
        let k = painted_panel::scale_for(screen, egui::vec2(WIDTH, HEIGHT));
        let close =
            screen.center() + (egui::vec2(1579.0, 36.0) - egui::vec2(WIDTH, HEIGHT) / 2.0) * k;
        h.click(close, ui!());
        assert_eq!(s.mixer.fx_window, None, "the close button");
    }
}

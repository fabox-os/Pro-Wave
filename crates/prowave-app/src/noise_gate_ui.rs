//! The Noise Gate's window, "Adaptive Noise Gate" (Logic: Noise Gate): magenta light on black
//! glass, the gate's transfer curve beside a gain reduction meter, and five knobs. The light of
//! each knob ends at its pointer, and the curve and its light follow the knobs. All knobs are
//! automatable, like the sliders of the other effects.
//!
//! The still parts of the design (title, rims, waves, knob names, icons and caps, the graph's
//! decibels, hint) are one picture; everything that changes is painted over it. Places are
//! given in the design's own units (1672 x 941) and scaled to the screen.

use crate::fx_ui::Edit;
use crate::i18n::{tr, trf};
use crate::model::{AutoTarget, Insert, Track};
use crate::multicomp_ui::picture;
use crate::overdrive_ui::glow;
use crate::painted_panel::{self, alpha, editable, mix, shown, turn_knob, Canvas};
use egui::epaint::Mesh;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui};

/// The design's size.
const WIDTH: f32 = 1672.0;
const HEIGHT: f32 = 941.0;

const PLATE_PNG: &[u8] = include_bytes!("../assets/noise_gate_panel.png");

/// The knobs' middles (their caps are in the picture), and the middles of their values.
const KNOBS: [(f32, f32); 5] = [
    (250.0, 714.0),
    (545.5, 714.0),
    (836.5, 713.5),
    (1129.5, 714.0),
    (1429.0, 713.5),
];
const VALUE_X: [f32; 5] = [251.5, 547.0, 837.5, 1130.0, 1428.5];
const VALUE_Y: f32 = 810.0;
/// The ring round a knob: its radius, and how far to each side of the top it reaches.
const RING: f32 = 64.5;
const REACH: f32 = 140.0;

/// The graph's left, top, right and bottom.
const PLOT: [f32; 4] = [182.0, 228.0, 1488.0, 517.0];
/// The decibels the graph spans from left to right.
const SPAN: f32 = 84.0;
/// Where 0 dB of output is, and the height of one decibel, as the picture's scale has them.
const ZERO_Y: f32 = 232.0;
const DB_HEIGHT: f32 = 46.0 / 12.0;
/// The quietest output the curve shows: anything below runs along this line.
const FLOOR: f32 = -66.5;
/// Where the curve starts, and how far before the threshold its step up does.
const CURVE_LEFT: f32 = 197.0;
const STEP: f32 = 15.0;

/// The top and bottom of the meter's segments, from the bottom up, and what each stands for.
const SEGMENTS: [(f32, f32); 12] = [
    (488.0, 508.0),
    (463.5, 484.0),
    (439.0, 460.0),
    (414.5, 436.0),
    (391.0, 411.0),
    (368.0, 388.0),
    (345.5, 364.0),
    (324.0, 342.0),
    (302.0, 320.0),
    (280.0, 298.0),
    (258.0, 275.0),
    (236.0, 252.5),
];
const SEGMENT_DB: f32 = 6.0;
/// The light that fades out over the segments above the reading.
const TRAIL: [Color32; 8] = [
    Color32::from_rgb(240, 69, 183),
    Color32::from_rgb(200, 42, 146),
    Color32::from_rgb(156, 31, 108),
    Color32::from_rgb(120, 25, 85),
    Color32::from_rgb(82, 18, 57),
    Color32::from_rgb(60, 13, 44),
    Color32::from_rgb(44, 12, 32),
    UNLIT,
];

const PINK: Color32 = Color32::from_rgb(253, 96, 221);
const GLOW: Color32 = Color32::from_rgb(255, 0, 146);
const EDGE: Color32 = Color32::from_rgb(255, 130, 224);
const PALE: Color32 = Color32::from_rgb(250, 198, 246);
const CURVE: Color32 = Color32::from_rgb(255, 155, 244);
const RIM: Color32 = Color32::from_rgb(231, 110, 183);
const GLASS: Color32 = Color32::from_rgb(36, 4, 24);
const TRACK: Color32 = Color32::from_rgb(62, 47, 56);
const UNLIT: Color32 = Color32::from_rgb(35, 9, 27);
const INK: Color32 = Color32::from_rgb(250, 246, 250);
const DIM: Color32 = Color32::from_rgb(128, 108, 122);

/// Words in the middle of a button or field, made smaller when a translation is too long.
fn fitted(cv: &Canvas, at: (f32, f32), room: f32, size: f32, ink: Color32, text: &str) {
    let size = size * (room / cv.width_of(text, size).max(1.0)).min(1.0);
    cv.text(at, Align2::CENTER_CENTER, size, ink, text, false);
}

fn backdrop(ui: &Ui, cv: &Canvas) {
    let all = cv.r(0.0, 0.0, WIDTH, HEIGHT);
    match picture(ui, "noise_gate_plate", PLATE_PNG) {
        Some(plate) => {
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            cv.g.image(plate.id(), all, uv, Color32::WHITE);
        }
        None => cv.fill(all, 0.0, Color32::from_rgb(13, 3, 11)),
    }
}

/// The close button, Bypass (lit while the effect is bypassed) and Reset. Returns whether
/// the window was closed.
fn buttons(ui: &mut Ui, cv: &Canvas, edited: &mut Insert) -> bool {
    let hit = |rect: Rect, name: &str| ui.interact(rect, ui.scope_id().with(name), Sense::click());
    let close = hit(cv.r(1602.0, 10.0, 1662.0, 70.0), "gate_close");
    if close.hovered() {
        cv.dot((1632.5, 40.5), 26.0, alpha(PINK, 60));
    }

    let bypass = cv.r(1309.0, 102.0, 1463.5, 150.5);
    let resp = hit(bypass, "gate_bypass");
    if edited.bypass {
        cv.halo(bypass, 24.0, GLOW, 60);
        cv.fill(bypass, 24.0, PINK);
    } else if resp.hovered() {
        cv.fill(bypass, 24.0, alpha(PINK, 45));
    }
    let ink = if edited.bypass { Color32::BLACK } else { INK };
    fitted(cv, (1386.5, 126.5), 126.0, 28.0, ink, tr("Bypass"));
    if resp.clicked() {
        edited.bypass = !edited.bypass;
    }

    let reset = cv.r(1487.0, 102.0, 1639.5, 151.5);
    let resp = hit(reset, "gate_reset");
    if resp.hovered() {
        cv.fill(reset, 24.0, alpha(PINK, 55));
    }
    fitted(cv, (1563.5, 126.5), 122.0, 28.0, INK, tr("Reset"));
    if resp.clicked() {
        edited.params = edited.kind.defaults();
    }
    close.clicked()
}

/// The strip's name in the chip beside the title. A long name widens the chip, and one too
/// long even for that ends in an ellipsis.
fn strip_name(cv: &Canvas, owner: &str) {
    const SIZE: f32 = 28.0;
    const LEFT: f32 = 843.0;
    let wanted = cv.width_of(owner, SIZE) + 38.0;
    let width = wanted.clamp(113.5, 340.0);
    if wanted > 113.5 {
        let chip = cv.r(LEFT, 16.5, LEFT + width, 64.5);
        cv.fill(chip, 23.0, Color32::from_rgb(20, 3, 14));
        cv.outline(chip, 23.0, 2.4, Color32::from_rgb(128, 66, 100));
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        owner.to_owned(),
        FontId::proportional(SIZE * cv.k),
        INK,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((width - 30.0) * cv.k);
    let galley = cv.g.layout_job(job);
    let at = cv.p(LEFT + width / 2.0, 40.5) - galley.size() / 2.0;
    cv.g.galley(at, galley, INK);
}

fn db_x(db: f32) -> f32 {
    PLOT[0] + (db.clamp(-SPAN, 0.0) + SPAN) / SPAN * (PLOT[2] - PLOT[0])
}

fn x_db(x: f32) -> f32 {
    (x - PLOT[0]) / (PLOT[2] - PLOT[0]) * SPAN - SPAN
}

/// The height of an output level; what is quieter than the graph shows lies on its floor.
fn db_y(db: f32) -> f32 {
    ZERO_Y - db.clamp(FLOOR, 0.0) * DB_HEIGHT
}

/// The gate's curve in design units, from left to right: closed, the sound is `range` quieter;
/// from the threshold up it passes unchanged.
fn curve(threshold: f32, range: f32) -> Vec<(f32, f32)> {
    let corner = db_x(threshold);
    let step = corner - STEP;
    let closed = |x: f32| (x, db_y(x_db(x) + range));
    let mut points = vec![closed(CURVE_LEFT)];
    // Where the closed gate's sound rises above the floor.
    let rise = db_x(FLOOR - range);
    if rise > CURVE_LEFT && rise < step {
        points.push((rise, db_y(FLOOR)));
    }
    points.push(closed(step));
    points.push((corner, db_y(threshold)));
    let level = db_x(FLOOR);
    if level > corner {
        points.push((level, db_y(FLOOR)));
    }
    points.push((PLOT[2], db_y(0.0)));
    points
}

/// The light under the open part of the curve, fading out towards the bottom.
fn light_under(cv: &Canvas, from: f32) {
    const COLUMNS: u32 = 32;
    const ROWS: u32 = 10;
    let bottom = PLOT[3];
    let mut mesh = Mesh::default();
    for i in 0..=COLUMNS {
        let x = from + (PLOT[2] - from) * i as f32 / COLUMNS as f32;
        let top = db_y(x_db(x));
        for j in 0..=ROWS {
            let f = j as f32 / ROWS as f32;
            let a = 108.0 * (1.0 - f) * (1.0 - f);
            mesh.colored_vertex(
                cv.p(x, top + (bottom - top) * f),
                alpha(Color32::from_rgb(255, 30, 165), a as u8),
            );
            if i > 0 && j > 0 {
                let n = i * (ROWS + 1) + j;
                let left = n - ROWS - 1;
                mesh.add_triangle(left - 1, n - 1, left);
                mesh.add_triangle(n - 1, n, left);
            }
        }
    }
    cv.g.add(Shape::mesh(mesh));
}

/// The transfer curve with its threshold, and the gain reduction readout.
fn graph(cv: &Canvas, threshold: f32, range: f32, reduction: f32) {
    let [left, top, right, bottom] = PLOT;
    let corner = db_x(threshold);
    let knee = (corner, db_y(threshold));

    light_under(cv, corner);
    let grid = Color32::from_rgba_unmultiplied(118, 100, 116, 72);
    for i in 1..=5 {
        let y = ZERO_Y + 12.0 * i as f32 * DB_HEIGHT;
        cv.line((left, y), (right, y), 1.8, grid);
    }
    for x in [441.0, 706.0, 954.0, 1213.0, 1458.0] {
        cv.line((x, top), (x, bottom), 1.8, grid);
    }
    let frame = Color32::from_rgb(70, 58, 68);
    cv.outline(cv.r(left, top, right, bottom), 6.0, 2.0, frame);

    // What would come out untouched, up to the threshold.
    let level = db_x(FLOOR);
    if level < corner {
        let gray = Color32::from_rgb(90, 80, 88);
        cv.line((level, db_y(FLOOR)), knee, 4.0, gray);
    }

    let mut inside = cv.clone();
    inside.g =
        cv.g.with_clip_rect(cv.r(left, top - 20.0, right, bottom + 20.0));
    let points: Vec<Pos2> = curve(threshold, range)
        .iter()
        .map(|(x, y)| cv.p(*x, *y))
        .collect();
    for (width, color) in [
        (25.0, alpha(GLOW, 8)),
        (19.0, alpha(GLOW, 11)),
        (14.5, alpha(GLOW, 20)),
        (10.5, alpha(GLOW, 48)),
        (6.4, CURVE),
    ] {
        let stroke = Stroke::new(width * cv.k, color);
        inside.g.add(Shape::line(points.clone(), stroke));
    }

    // The threshold: a dashed line, the corner of the curve, and its value in a chip.
    let mut y = 240.0;
    while y < bottom {
        let end = (y + 14.0).min(bottom);
        cv.line(
            (corner, y),
            (corner, end),
            2.6,
            Color32::from_rgb(236, 92, 206),
        );
        y += 21.0;
    }
    glow(cv, knee, 26.0, 26.0, GLOW, 90);
    cv.dot(knee, 9.4, Color32::from_rgb(165, 24, 109));
    cv.circle(knee, 9.4, 4.0, Color32::from_rgb(255, 240, 254));

    let chip_x = corner.clamp(left + 55.0, right - 55.0);
    let chip = cv.r(chip_x - 54.5, 203.0, chip_x + 54.5, 243.5);
    cv.fill(chip, 20.0, GLASS);
    cv.outline(chip, 20.0, 2.6, RIM);
    // The design has the short minus here.
    let text = format!("{} dB", figure(threshold, 0)).replace('\u{2212}', "-");
    let ink = Color32::from_rgb(255, 170, 243);
    cv.text(
        (chip_x, 223.5),
        Align2::CENTER_CENTER,
        25.0,
        ink,
        &text,
        true,
    );

    // The number and its unit are lit, wherever the translation has them.
    let value = format!("{reduction:.1} dB");
    let whole = trf("Gain Reduction: {} dB", &[&format!("{reduction:.1}")]);
    let at = whole.find(&value).unwrap_or(whole.len());
    let (name, number) = whole.split_at(at);
    let start = 211.0;
    let next = start + cv.width_of(name.trim_end(), 23.0) + 15.0;
    let end = next + cv.width_of(number, 24.0) + 18.0;
    let readout = cv.r(192.5, 497.0, end.max(482.5), 538.5);
    cv.fill(readout, 20.0, Color32::from_rgb(26, 3, 18));
    cv.outline(readout, 20.0, 2.4, Color32::from_rgb(142, 58, 108));
    let middle = Align2::LEFT_CENTER;
    cv.text((start, 518.0), middle, 23.0, INK, name.trim_end(), false);
    cv.text((next, 518.0), middle, 24.0, PINK, number, true);
}

/// The colour of the meter's segment `i` (0 at the bottom) at a gain reduction of `reduction`
/// dB: lit up to the reading, and fading out above it.
fn segment_color(i: usize, reduction: f32) -> Color32 {
    let above = i as f32 - reduction / SEGMENT_DB;
    if above <= -1.0 {
        return PINK;
    }
    let step = above.max(0.0);
    let n = (step as usize).min(TRAIL.len() - 1);
    let next = TRAIL[(n + 1).min(TRAIL.len() - 1)];
    let strength = (reduction / (4.0 * SEGMENT_DB)).clamp(0.0, 1.0);
    let trail = mix(UNLIT, mix(TRAIL[n], next, step.fract()), strength);
    // The segment the reading ends in is lit in part.
    mix(trail, PINK, (-above).max(0.0))
}

fn meter(cv: &Canvas, reduction: f32) {
    for (i, (top, bottom)) in SEGMENTS.into_iter().enumerate() {
        let segment = cv.r(1537.0, top, 1584.5, bottom);
        cv.fill(segment, 3.0, segment_color(i, reduction));
    }
}

/// The angle of a knob turned to `turn` (0 to 1), clockwise from the top. The pointer stands
/// there and the ring is lit up to it.
fn angle(turn: f32) -> f32 {
    ((turn.clamp(0.0, 1.0) * 2.0 - 1.0) * REACH).to_radians()
}

/// The light a ring lit from `from` to `to` throws outwards, and inwards to the knob's cap.
fn ring_light(cv: &Canvas, c: (f32, f32), from: f32, to: f32, light: Color32) {
    const SLICES: u32 = 48;
    /// Radius, and how strong the light is there.
    const RINGS: [(f32, f32); 11] = [
        (53.5, 0.0),
        (57.0, 0.33),
        (60.5, 0.62),
        (64.5, 0.62),
        (68.5, 0.55),
        (71.0, 0.36),
        (74.0, 0.22),
        (78.0, 0.12),
        (83.0, 0.055),
        (89.0, 0.02),
        (97.0, 0.0),
    ];
    const FADE: f32 = 0.14;
    let n = RINGS.len() as u32;
    let mut mesh = Mesh::default();
    for i in 0..=SLICES {
        // The first and last slices fade the light out past the ends of the ring.
        let (a, lit) = match i {
            0 => (from - FADE, 0.0),
            SLICES => (to + FADE, 0.0),
            _ => {
                let t = (i - 1) as f32 / (SLICES - 2) as f32;
                (from + (to - from) * t, 1.0)
            }
        };
        for (j, (r, strength)) in RINGS.into_iter().enumerate() {
            mesh.colored_vertex(
                cv.p(c.0 + r * a.sin(), c.1 - r * a.cos()),
                alpha(light, (255.0 * strength * lit) as u8),
            );
            if i > 0 && j > 0 {
                let k = i * n + j as u32;
                mesh.add_triangle(k - n - 1, k - 1, k - n);
                mesh.add_triangle(k - 1, k, k - n);
            }
        }
    }
    cv.g.add(Shape::mesh(mesh));
}

/// The ring and pointer of the knob at `c`, turned to `turn` (0 to 1): the ring is lit from the
/// start up to the pointer and no further. A knob its lane moves (`free` is false) is grey.
fn knob(cv: &Canvas, c: (f32, f32), turn: f32, free: bool) {
    let (from, to, end) = (angle(0.0), angle(turn), angle(1.0));
    cv.arc(c, RING, from, end, 6.4, TRACK);
    if to - from > 0.01 {
        let (light, edge, core) = if free {
            (GLOW, EDGE, PALE)
        } else {
            (Color32::from_rgb(92, 70, 86), DIM, DIM)
        };
        ring_light(cv, c, from, to, light);
        cv.arc(c, RING, from, to, 8.0, edge);
        cv.arc(c, RING, from, to, 6.0, core);
    }
    let at = |r: f32| (c.0 + r * to.sin(), c.1 - r * to.cos());
    cv.line(at(19.0), at(50.0), 5.0, Color32::WHITE);
}

/// A number with the design's long minus, and never "minus nothing".
fn figure(v: f32, decimals: usize) -> String {
    let text = format!("{v:.decimals$}");
    match text.strip_prefix('-') {
        Some(size) if size.chars().all(|c| matches!(c, '0' | '.')) => size.to_owned(),
        Some(size) => format!("\u{2212}{size}"),
        None => text,
    }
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
    let reduction = reduction.max(0.0);
    painted_panel::window(
        ctx,
        "noise_gate_window",
        title,
        egui::vec2(WIDTH, HEIGHT),
        |ui: &mut Ui, cv| {
            backdrop(ui, cv);
            open = !buttons(ui, cv, &mut edited);
            strip_name(cv, owner);

            let v: [f32; 5] = std::array::from_fn(|param| shown(&edited, track, slot, param, beat));
            graph(cv, v[0], v[1], reduction);
            meter(cv, reduction);

            for (param, info) in edited.kind.params().iter().enumerate().take(KNOBS.len()) {
                let (x, y) = KNOBS[param];
                let free = editable(track, slot, param);
                knob(cv, (x, y), info.to_norm(v[param]), free);
                // A dot by a knob that has a lane, as on the other effects' knobs.
                let target = AutoTarget::Fx {
                    slot: slot as u8,
                    param: param as u8,
                };
                if !track.auto.lane(target).is_empty() {
                    cv.dot((x - 80.0, 660.0), 6.0, PINK);
                    ui.interact(
                        cv.r(x - 92.0, 648.0, x - 68.0, 672.0),
                        ui.scope_id().with(("gate_automated", slot, param)),
                        Sense::hover(),
                    )
                    .on_hover_text(tr("Automated"));
                }
                let ink = if free { INK } else { DIM };
                let text = format!("{} {}", figure(v[param], 1), info.unit);
                fitted(cv, (VALUE_X[param], VALUE_Y), 136.0, 28.0, ink, &text);
                if free {
                    turn_knob(
                        ui,
                        cv.r(x - 72.0, y - 72.0, x + 72.0, y + 72.0),
                        ("gate_knob", slot, param),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::Meters;
    use crate::model::Project;
    use crate::ui_test::Harness;
    use crate::UiState;
    use egui::{vec2, PointerButton};
    use prowave_engine::FxKind;

    #[test]
    fn the_picture_is_the_size_of_the_design() {
        let png = eframe::icon_data::from_png_bytes(PLATE_PNG).expect("the picture decodes");
        assert_eq!((png.width, png.height), (WIDTH as u32, HEIGHT as u32));
    }

    #[test]
    fn every_control_works_with_the_mouse() {
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Gate)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let mut h = Harness::new(1200.0, 800.0);
        let design = vec2(WIDTH, HEIGHT);
        let screen = Rect::from_min_size(Pos2::ZERO, h.size);
        let k = painted_panel::scale_for(screen, design);
        let at = |(x, y): (f32, f32)| screen.center() + (vec2(x, y) - design / 2.0) * k;
        macro_rules! ui {
            () => {
                |ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &Meters::default())
            };
        }
        h.settle(ui!());
        for (param, info) in FxKind::Gate.params().iter().enumerate() {
            let knob = at(KNOBS[param]);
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
        h.click(at((1386.0, 126.0)), ui!());
        assert!(p.tracks[0].inserts[0].bypass, "Bypass");
        h.click(at((1386.0, 126.0)), ui!());
        assert!(!p.tracks[0].inserts[0].bypass, "Bypass again");
        p.tracks[0].inserts[0].params[0] = -20.0;
        h.click(at((1563.0, 126.0)), ui!());
        assert_eq!(p.tracks[0].inserts[0], Insert::new(FxKind::Gate), "Reset");
        h.click(at((1632.0, 40.0)), ui!());
        assert_eq!(s.mixer.fx_window, None, "the close button");
    }

    #[test]
    fn the_curve_stays_in_the_graph_and_runs_to_the_right_at_every_setting() {
        for t in 0..=80 {
            for r in 0..=80 {
                let points = curve(-(t as f32), -(r as f32));
                for (x, y) in &points {
                    assert!((PLOT[0]..=PLOT[2]).contains(x), "-{t} -{r}: x {x}");
                    assert!((PLOT[1]..=PLOT[3]).contains(y), "-{t} -{r}: y {y}");
                }
                assert!(points.windows(2).all(|w| w[0].0 <= w[1].0), "-{t} -{r}");
            }
        }
        // With no range the gate changes nothing: its curve is the untouched sound's.
        for (x, y) in curve(-30.0, 0.0) {
            assert!((y - db_y(x_db(x))).abs() < 0.01, "{x} {y}");
        }
    }

    #[test]
    fn the_meter_is_dark_at_rest_and_lit_up_to_the_reading() {
        assert!((0..12).all(|i| segment_color(i, 0.0) == UNLIT));
        let lit = |db: f32| (0..12).filter(|i| segment_color(*i, db) == PINK).count();
        assert_eq!([lit(6.0), lit(24.0), lit(60.0), lit(80.0)], [1, 4, 10, 12]);
    }

    #[test]
    fn numbers_have_a_long_minus_and_no_minus_nothing() {
        assert_eq!(figure(-50.0, 1), "\u{2212}50.0");
        assert_eq!(figure(-0.04, 1), "0.0");
        assert_eq!(figure(-0.4, 0), "0");
        assert_eq!(figure(150.0, 1), "150.0");
    }
}

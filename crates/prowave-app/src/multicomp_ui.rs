//! The Multi-Band Compressor's window (Logic: Multipressor): ice-blue light on navy glass,
//! the three bands split at their crossovers over thirteen knobs. The light of each knob
//! follows its pointer, and the band cards and crossover lines follow the knobs. All knobs are
//! automatable, like the sliders of the other effects.
//!
//! The still parts of the design (title, rims, waves, knob names and icons, hint) are one
//! picture, and the band cards, their names and the knob cap are pictures of their own;
//! everything that changes is painted over them. Places are given in the design's own units
//! (1418 x 1109) and scaled to the screen.

use crate::fx_ui::Edit;
use crate::i18n::{tr, trf};
use crate::model::{AutoTarget, Insert, Track};
use crate::overdrive_ui::glow;
use crate::painted_panel::{self, alpha, editable, lit_to, shown, turn_knob, Canvas};
use egui::epaint::Mesh;
use egui::{
    Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui,
};

/// The design's size.
const WIDTH: f32 = 1418.0;
const HEIGHT: f32 = 1109.0;

const PANEL_PNG: &[u8] = include_bytes!("../assets/multicomp_panel.png");
const CAP_PNG: &[u8] = include_bytes!("../assets/multicomp_cap.png");

/// A band's card picture and its name, the name's place and size in the design, and the
/// parameters of its threshold and ratio.
struct Band {
    id: &'static str,
    card: &'static [u8],
    name: &'static [u8],
    /// The name's offset from the middle of the card, its top, and its size.
    name_at: (f32, f32, f32, f32),
    threshold: usize,
    ratio: usize,
}

const BANDS: [Band; 3] = [
    Band {
        id: "low",
        card: include_bytes!("../assets/multicomp_low.png"),
        name: include_bytes!("../assets/multicomp_low_name.png"),
        name_at: (-81.0, 222.0, 153.0, 40.0),
        threshold: 0,
        ratio: 1,
    },
    Band {
        id: "mid",
        card: include_bytes!("../assets/multicomp_mid.png"),
        name: include_bytes!("../assets/multicomp_mid_name.png"),
        name_at: (-71.5, 222.0, 134.0, 42.0),
        threshold: 4,
        ratio: 5,
    },
    Band {
        id: "high",
        card: include_bytes!("../assets/multicomp_high.png"),
        name: include_bytes!("../assets/multicomp_high_name.png"),
        name_at: (-71.5, 222.0, 149.0, 40.0),
        threshold: 8,
        ratio: 9,
    },
];

/// The knobs' middles, in the order of the parameters, and the middles of their values.
const KNOBS: [(f32, f32); 13] = [
    (168.0, 527.0),
    (388.0, 527.0),
    (606.0, 527.0),
    (822.0, 527.0),
    (1042.0, 527.0),
    (1262.0, 527.0),
    (170.0, 712.0),
    (389.0, 712.0),
    (605.0, 712.0),
    (824.0, 712.0),
    (1044.0, 712.0),
    (1267.0, 712.0),
    (168.0, 901.0),
];
const VALUES: [(f32, f32); 13] = [
    (169.0, 590.0),
    (389.5, 590.0),
    (607.5, 590.0),
    (825.5, 590.0),
    (1045.5, 590.0),
    (1264.5, 590.0),
    (170.5, 775.0),
    (390.0, 775.0),
    (608.0, 775.0),
    (826.0, 775.0),
    (1045.5, 775.0),
    (1267.5, 775.0),
    (168.5, 972.0),
];

/// The parameters of the two crossovers.
const LOW_MID: usize = 3;
const MID_HIGH: usize = 7;

/// The light of the design: its ice-blue body and the deeper blue it throws around it.
const ICE: Color32 = Color32::from_rgb(0xa6, 0xdc, 0xff);
const BLUE: Color32 = Color32::from_rgb(0x3d, 0x8e, 0xff);
const PALE: Color32 = Color32::from_rgb(0xf0, 0xfc, 0xff);
const INK: Color32 = Color32::from_rgb(0xf4, 0xf8, 0xfa);
const DIM: Color32 = Color32::from_rgb(0x66, 0x7a, 0x86);

/// A picture, loaded once and kept.
pub(crate) fn picture(ui: &Ui, name: &str, png: &[u8]) -> Option<TextureHandle> {
    let id = egui::Id::unique(("multicomp_picture", name));
    let kept = ui.data(|d| d.get_temp::<TextureHandle>(id));
    kept.or_else(|| {
        let png = eframe::icon_data::from_png_bytes(png).ok()?;
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [png.width as usize, png.height as usize],
            &png.rgba,
        );
        let texture = ui.load_texture(name, image, TextureOptions::LINEAR);
        ui.data_mut(|d| d.insert_temp(id, texture.clone()));
        Some(texture)
    })
}

fn image(cv: &Canvas, texture: &TextureHandle, area: Rect, tint: Color32) {
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    cv.g.image(texture.id(), area, uv, tint);
}

/// A card from `left` to `right`: its corners keep their shape and its middle stretches.
fn card(cv: &Canvas, texture: &TextureHandle, left: f32, right: f32) {
    const CORNER: f32 = 30.0;
    let [w, h] = texture.size().map(|n| n as f32);
    let columns = [
        (left, 0.0),
        (left + CORNER, CORNER / w),
        (right - CORNER, 1.0 - CORNER / w),
        (right, 1.0),
    ];
    let mut mesh = Mesh::with_texture(texture.id());
    for (i, (x, u)) in columns.into_iter().enumerate() {
        for (y, v) in [(198.0, 0.0), (198.0 + h, 1.0)] {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: cv.p(x, y),
                uv: Pos2::new(u, v),
                color: Color32::WHITE,
            });
        }
        if i > 0 {
            let n = 2 * i as u32;
            mesh.add_triangle(n - 2, n, n - 1);
            mesh.add_triangle(n, n + 1, n - 1);
        }
    }
    cv.g.add(Shape::mesh(mesh));
}

/// Writes in the design's fixed-width figures.
fn figures(cv: &Canvas, at: (f32, f32), size: f32, color: Color32, text: &str) {
    cv.g.text(
        cv.p(at.0, at.1),
        Align2::CENTER_CENTER,
        text,
        FontId::monospace(size * cv.k),
        color,
    );
}

/// Where the two crossover lines stand. The starting values stand where the design has them,
/// each side of them runs by octaves, and the middle card is never squeezed shut.
fn crossovers(low_mid: f32, mid_high: f32) -> (f32, f32) {
    let span = |hz: f32, from: f32, to: f32, x0: f32, x1: f32| {
        x0 + ((hz / from).ln() / (to / from).ln()).clamp(0.0, 1.0) * (x1 - x0)
    };
    let low = if low_mid <= 250.0 {
        span(low_mid, 50.0, 250.0, 300.0, 526.0)
    } else {
        span(low_mid, 250.0, 2000.0, 526.0, 800.0)
    };
    let high = if mid_high <= 3000.0 {
        span(mid_high, 1000.0, 3000.0, 750.0, 966.0)
    } else {
        span(mid_high, 3000.0, 12000.0, 966.0, 1130.0)
    };
    (low, high.max(low + 190.0))
}

/// A crossover: its frequency over a lit line with a point at each end.
fn marker(cv: &Canvas, x: f32, hz: f32) {
    glow(cv, (x, 289.0), 14.0, 110.0, BLUE, 60);
    for (width, color) in [
        (11.0, alpha(BLUE, 40)),
        (6.0, alpha(BLUE, 120)),
        (3.0, PALE),
    ] {
        cv.line((x, 200.0), (x, 380.0), width, color);
    }
    for points in [
        [(x - 9.5, 188.0), (x + 9.5, 188.0), (x, 204.0)],
        [(x, 375.0), (x + 9.0, 390.0), (x - 9.0, 390.0)],
    ] {
        glow(
            cv,
            (x, f32::min(points[1].1, points[2].1)),
            18.0,
            18.0,
            BLUE,
            120,
        );
        cv.g.add(Shape::convex_polygon(
            points.map(|(x, y)| cv.p(x, y)).to_vec(),
            PALE,
            Stroke::new(cv.k, ICE),
        ));
    }
    figures(cv, (x + 1.0, 170.0), 19.0, INK, &format!("{hz:.0} Hz"));
}

/// The three band cards with their thresholds and ratios, and the crossovers between them.
fn bands(ui: &Ui, cv: &Canvas, v: &[f32; 13]) {
    let (low, high) = crossovers(v[LOW_MID], v[MID_HIGH]);
    let edges = [
        (108.0, low - 8.0),
        (low + 7.0, high - 8.0),
        (high + 8.0, 1321.0),
    ];
    for (band, (left, right)) in BANDS.iter().zip(edges) {
        if let Some(t) = picture(ui, band.id, band.card) {
            card(cv, &t, left, right);
        }
        let middle = (left + right) / 2.0;
        let (dx, y, w, h) = band.name_at;
        if let Some(t) = picture(ui, &format!("{}_name", band.id), band.name) {
            image(
                cv,
                &t,
                cv.r(middle + dx, y, middle + dx + w, y + h),
                Color32::WHITE,
            );
        }
        let threshold = format!("{:.0} dB", v[band.threshold]);
        figures(cv, (middle - 51.0, 296.0), 19.0, INK, &threshold);
        let ratio = format!("{:.1} : 1", v[band.ratio]);
        figures(cv, (middle + 50.0, 296.0), 19.0, INK, &ratio);
    }
    marker(cv, low, v[LOW_MID]);
    marker(cv, high, v[MID_HIGH]);
}

/// One knob turned to `turn` (0 to 1): the ring is lit from the start up to the pointer and no
/// further, and its light grows with it.
fn knob(cv: &Canvas, c: (f32, f32), turn: f32, free: bool, cap: Option<&TextureHandle>) {
    let turn = turn.clamp(0.0, 1.0);
    let light = if free { ICE } else { DIM };
    let bloom = if free { BLUE } else { DIM };
    let (from, to, end) = (lit_to(0.0), lit_to(turn), lit_to(1.0));
    cv.dot((c.0, c.1 + 6.0), 39.0, Color32::from_black_alpha(150));
    cv.arc(c, 41.5, from, end, 5.0, Color32::from_rgb(0x12, 0x24, 0x3c));
    cv.line((c.0, c.1 - 45.0), (c.0, c.1 - 38.0), 2.0, alpha(light, 140));
    if to - from > 0.01 {
        for (width, color) in [
            (14.0, alpha(bloom, 38)),
            (9.0, alpha(bloom, 100)),
            (5.5, light),
            (2.0, if free { PALE } else { DIM }),
        ] {
            cv.arc(c, 41.5, from, to, width, color);
        }
    }
    cv.dot(c, 37.0, Color32::from_rgb(0x07, 0x0f, 0x1d));
    if let Some(t) = cap {
        let area = cv.r(c.0 - 38.5, c.1 - 38.5, c.0 + 38.5, c.1 + 38.5);
        image(cv, t, area, Color32::WHITE);
    }
    let a = lit_to(turn);
    let at = |r: f32| (c.0 + r * a.sin(), c.1 - r * a.cos());
    let ink = if free { Color32::WHITE } else { DIM };
    cv.line(at(6.0), at(28.0), 3.6, ink);
    cv.dot(at(6.0), 1.8, ink);
    cv.dot(at(28.0), 1.8, ink);
}

/// A knob's value, written as the design does.
fn value_text(param: usize, v: f32) -> String {
    match param {
        1 | 5 | 9 => format!("{v:.1} : 1"),
        LOW_MID | MID_HIGH => format!("{v:.1} Hz"),
        11 | 12 => format!("{v:.1} ms"),
        _ => format!("{v:+.1} dB"),
    }
}

/// The strip's name in the chip beside the title. A long name widens the chip, and one too
/// long even for that ends in an ellipsis.
fn strip_name(cv: &Canvas, owner: &str) {
    const SIZE: f32 = 23.0;
    let width = (cv.width_of(owner, SIZE) + 40.0).clamp(97.0, 300.0);
    let chip = cv.r(788.0, 19.0, 788.0 + width, 55.0);
    cv.fill(chip, 18.0, Color32::from_rgb(0x0a, 0x18, 0x2e));
    cv.outline(chip, 18.0, 1.6, Color32::from_rgb(0x4a, 0x66, 0x8c));
    let mut job = egui::text::LayoutJob::simple_singleline(
        owner.to_owned(),
        FontId::proportional(SIZE * cv.k),
        INK,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((width - 28.0) * cv.k);
    let galley = cv.g.layout_job(job);
    let at = cv.p(788.0 + width / 2.0, 37.0) - galley.size() / 2.0;
    cv.g.galley(at, galley, INK);
}

/// The close button, Bypass (lit while the effect is bypassed) and Reset. Returns whether
/// the window was closed.
fn buttons(ui: &mut Ui, cv: &Canvas, edited: &mut Insert) -> bool {
    let hit = |rect: Rect, name: &str| ui.interact(rect, ui.scope_id().with(name), Sense::click());
    let close = hit(cv.r(1358.0, 10.0, 1416.0, 68.0), "multicomp_close");
    if close.hovered() {
        cv.dot((1387.0, 39.0), 25.0, alpha(ICE, 55));
    }

    let bypass = cv.r(1107.0, 91.0, 1235.0, 130.0);
    let resp = hit(bypass, "multicomp_bypass");
    if edited.bypass {
        cv.fill(bypass, 20.0, ICE);
    } else if resp.hovered() {
        cv.fill(bypass, 20.0, alpha(ICE, 45));
    }
    let ink = if edited.bypass { Color32::BLACK } else { INK };
    let at = (1171.0, 110.0);
    cv.text(at, Align2::CENTER_CENTER, 23.0, ink, tr("Bypass"), false);
    if resp.clicked() {
        edited.bypass = !edited.bypass;
    }

    let reset = cv.r(1263.0, 91.0, 1385.0, 130.0);
    let resp = hit(reset, "multicomp_reset");
    if resp.hovered() {
        cv.fill(reset, 20.0, alpha(ICE, 55));
    }
    let at = (1324.0, 110.0);
    cv.text(at, Align2::CENTER_CENTER, 23.0, INK, tr("Reset"), true);
    if resp.clicked() {
        edited.params = edited.kind.defaults();
    }
    close.clicked()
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
    painted_panel::window(
        ctx,
        "multicomp_window",
        title,
        egui::vec2(WIDTH, HEIGHT),
        |ui: &mut Ui, cv| {
            let all = cv.r(0.0, 0.0, WIDTH, HEIGHT);
            match picture(ui, "panel", PANEL_PNG) {
                Some(t) => image(cv, &t, all, Color32::WHITE),
                None => cv.fill(all, 0.0, Color32::from_rgb(0x05, 0x0f, 0x20)),
            }
            open = !buttons(ui, cv, &mut edited);
            strip_name(cv, owner);
            // The design has no meter: the live gain reduction shows only while there is some.
            if reduction > 0.05 {
                let value = format!("{:.1}", reduction.min(24.0));
                cv.text(
                    (1085.0, 110.0),
                    Align2::RIGHT_CENTER,
                    21.0,
                    ICE,
                    &trf("Gain Reduction: {} dB", &[&value]),
                    false,
                );
            }

            let v: [f32; 13] =
                std::array::from_fn(|param| shown(&edited, track, slot, param, beat));
            bands(ui, cv, &v);

            let cap = picture(ui, "cap", CAP_PNG);
            let params = edited.kind.params();
            for (param, info) in params.iter().enumerate().take(KNOBS.len()) {
                let (x, y) = KNOBS[param];
                let free = editable(track, slot, param);
                knob(cv, (x, y), info.to_norm(v[param]), free, cap.as_ref());
                // A dot by a knob that has a lane, as on the other effects' knobs.
                let target = AutoTarget::Fx {
                    slot: slot as u8,
                    param: param as u8,
                };
                if !track.auto.lane(target).is_empty() {
                    cv.dot((x - 56.0, y - 38.0), 5.0, ICE);
                    ui.interact(
                        cv.r(x - 66.0, y - 48.0, x - 46.0, y - 28.0),
                        ui.scope_id().with(("multicomp_automated", slot, param)),
                        Sense::hover(),
                    )
                    .on_hover_text(tr("Automated"));
                }
                let ink = if free { INK } else { DIM };
                let size = if param == 12 { 22.0 } else { 20.0 };
                figures(cv, VALUES[param], size, ink, &value_text(param, v[param]));
                if free {
                    turn_knob(
                        ui,
                        cv.r(x - 48.0, y - 48.0, x + 48.0, y + 48.0),
                        ("multicomp_knob", slot, param),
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
    use egui::PointerButton;
    use prowave_engine::FxKind;

    #[test]
    fn the_pictures_decode_at_the_size_of_the_design() {
        let png = eframe::icon_data::from_png_bytes(PANEL_PNG).expect("the picture decodes");
        assert_eq!((png.width, png.height), (WIDTH as u32, HEIGHT as u32));
        for band in &BANDS {
            assert!(eframe::icon_data::from_png_bytes(band.card).is_ok());
            let name = eframe::icon_data::from_png_bytes(band.name).expect("the name decodes");
            assert_eq!(
                (name.width as f32, name.height as f32),
                (band.name_at.2, band.name_at.3)
            );
        }
        assert!(eframe::icon_data::from_png_bytes(CAP_PNG).is_ok());
    }

    #[test]
    fn the_crossover_lines_start_where_the_design_has_them_and_never_meet() {
        assert_eq!(crossovers(250.0, 3000.0), (526.0, 966.0));
        for low_mid in [50.0, 250.0, 2000.0] {
            for mid_high in [1000.0, 3000.0, 12000.0] {
                let (low, high) = crossovers(low_mid, mid_high);
                assert!(low >= 300.0 && high - low >= 190.0 && high <= 1130.0);
            }
        }
    }

    #[test]
    fn every_knob_turns_to_both_ends_and_resets_and_the_window_closes() {
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::MultiComp)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let mut h = Harness::new(1200.0, 800.0);
        let screen = Rect::from_min_size(Pos2::ZERO, h.size);
        macro_rules! ui {
            () => {
                |ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &Meters::default())
            };
        }
        let design = egui::vec2(WIDTH, HEIGHT);
        let k = painted_panel::scale_for(screen, design);
        let on_screen =
            |at: (f32, f32)| screen.center() + (egui::vec2(at.0, at.1) - design / 2.0) * k;
        h.settle(ui!());
        for (param, info) in FxKind::MultiComp.params().iter().enumerate() {
            let knob = on_screen(KNOBS[param]);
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
        h.click(on_screen((1387.0, 39.0)), ui!());
        assert_eq!(s.mixer.fx_window, None, "the close button");
    }
}

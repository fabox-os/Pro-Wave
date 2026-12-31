//! Breakwater's window (Logic: Clip Distortion): cyan light and sea water on deep navy, five
//! knobs in one glowing panel. The light of each knob follows its pointer. All knobs are
//! automatable, like the sliders of the other effects.
//!
//! The still parts of the design (the water, the rims, the dividers, the marks and the icons)
//! are one picture; everything that changes is painted over it. Places are given in the
//! design's own units (2000 x 670) and scaled to the screen.

use crate::fx_ui::{knob_text, Edit};
use crate::i18n::tr;
use crate::model::{AutoTarget, Insert, Track};
use crate::overdrive_ui::glow;
use crate::painted_panel::{
    self, alpha, bars, editable, lit_to, mix, shown, turn_knob, Bars, Canvas,
};
use egui::text::{LayoutJob, TextFormat};
use egui::{vec2, Align2, Color32, FontId, Pos2, Rect, Sense, TextureHandle, TextureOptions, Ui};

/// The design's size.
const WIDTH: f32 = 2000.0;
const HEIGHT: f32 = 670.0;

const PLATE_PNG: &[u8] = include_bytes!("../assets/breakwater_panel.png");

/// The knobs' middles across and their shared height.
const KNOB_X: [f32; 5] = [350.0, 682.0, 1003.0, 1319.0, 1649.0];
const KNOB_Y: f32 = 379.0;
/// Where each knob's name starts, beside its icon in the picture.
const NAME_X: [f32; 5] = [352.0, 678.0, 1005.0, 1334.0, 1632.0];
const NAME_Y: f32 = 258.0;

const CYAN: Color32 = Color32::from_rgb(0x12, 0xe6, 0xf2);
const PALE: Color32 = Color32::from_rgb(0x8a, 0xf6, 0xff);
const INK: Color32 = Color32::from_rgb(0xf4, 0xf8, 0xfb);
/// The bars are laid out this much lower than the other windows'.
const DROP: f32 = 4.0;

const BARS: Bars = Bars {
    title_x: 335.0,
    title_size: 68.0,
    close_x: 1960.0,
    family: "Drive",
    family_x: 68.0,
    family_y: 145.0 - DROP,
    accent: CYAN,
    reset_right: 1954.0,
    reset_width: 174.0,
    bypass_width: 186.0,
    gap: 20.0,
    button_top: 117.0 - DROP,
    button_bottom: 174.0 - DROP,
    reset_fill: [
        Color32::from_rgb(0x03, 0x18, 0x22),
        Color32::from_rgb(0x07, 0x30, 0x40),
    ],
    reset_ring: Color32::from_rgb(0x3c, 0xdc, 0xf0),
    bypass_fill: [
        Color32::from_rgb(0x05, 0x12, 0x1b),
        Color32::from_rgb(0x0c, 0x22, 0x30),
    ],
    bypass_ring: Color32::from_rgb(0x34, 0x4c, 0x5c),
};

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// The picture of the still parts, loaded once and kept.
fn plate(ctx: &egui::Context) -> Option<TextureHandle> {
    let id = egui::Id::unique("breakwater_plate");
    if let Some(found) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(found);
    }
    let png = eframe::icon_data::from_png_bytes(PLATE_PNG).ok()?;
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [png.width as usize, png.height as usize],
        &png.rgba,
    );
    let texture = ctx.load_texture("breakwater_plate", image, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    Some(texture)
}

fn backdrop(ui: &Ui, cv: &Canvas) {
    let all = cv.r(0.0, 0.0, WIDTH, HEIGHT);
    match plate(ui.ctx()) {
        Some(texture) => {
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            cv.g.image(texture.id(), all, uv, Color32::WHITE);
        }
        None => cv.fill(all, 0.0, rgb(0x02, 0x0e, 0x17)),
    }
}

/// The soft light behind the title.
fn title_glow(cv: &Canvas, title: &str) {
    for (dx, dy) in [(-4.0, 0.0), (4.0, 0.0), (0.0, -4.0), (0.0, 4.0)] {
        cv.text(
            (BARS.title_x + dx, 46.0 + dy),
            Align2::LEFT_CENTER,
            BARS.title_size,
            alpha(CYAN, 26),
            title,
            true,
        );
    }
}

/// The strip's name in its navy chip, over the shared bar's grey one.
fn chip(cv: &Canvas, title: &str, owner: &str) {
    // The same places as `painted_panel::bars` gives it.
    let divider = BARS.title_x + cv.width_of(title, BARS.title_size) + 37.0;
    let width = (cv.width_of(owner, 31.0) + 44.0).clamp(111.0, 420.0);
    let pill = cv.r(
        divider + 27.0,
        20.0 + DROP,
        divider + 27.0 + width,
        66.0 + DROP,
    );
    cv.fill(pill, 23.0, rgb(0x08, 0x17, 0x22));
    cv.outline(pill, 23.0, 2.0, rgb(0x34, 0x4a, 0x5a));
    cv.g.with_clip_rect(pill).text(
        pill.center(),
        Align2::CENTER_CENTER,
        owner,
        FontId::proportional(31.0 * cv.k),
        INK,
    );
}

/// One knob at `x`, turned to `turn` (0 to 1): the ring is lit from the start up to the
/// pointer and no further, and its light grows with the turn.
fn knob(cv: &Canvas, x: f32, turn: f32) {
    let c = (x, KNOB_Y);
    let turn = turn.clamp(0.0, 1.0);
    glow(cv, c, 108.0, 108.0, CYAN, (6.0 + 26.0 * turn) as u8);
    cv.dot((c.0, c.1 + 8.0), 66.0, Color32::from_black_alpha(150));
    let (from, to, end) = (lit_to(0.0), lit_to(turn), lit_to(1.0));
    cv.arc(c, 78.0, from, end, 7.0, rgb(0x15, 0x29, 0x36));
    if to - from > 0.01 {
        for (width, color) in [
            (20.0, alpha(CYAN, 20)),
            (13.0, alpha(CYAN, 52)),
            (7.5, CYAN),
            (2.5, PALE),
        ] {
            cv.arc(c, 78.0, from, to, width, color);
        }
    }

    // The dark collar, the bevel and the brushed metal cap.
    cv.dot(c, 65.0, rgb(0x04, 0x0b, 0x11));
    cv.disc(c, 61.0, |a, _| {
        let lit = 0.5 + 0.5 * a.cos();
        mix(rgb(0x14, 0x22, 0x2c), rgb(0x9c, 0xb2, 0xc0), lit * lit)
    });
    cv.disc(c, 57.0, |a, f| {
        let lit = 0.5 + 0.5 * ((a + 0.35) * 2.0).cos();
        let top = 0.5 + 0.5 * a.cos();
        let metal = mix(
            rgb(0x15, 0x21, 0x2a),
            rgb(0x52, 0x66, 0x73),
            lit * lit * 0.6 + top * 0.4,
        );
        mix(rgb(0x28, 0x36, 0x40), metal, f.sqrt())
    });
    for i in 1..14u8 {
        let shade = if i % 2 == 0 {
            Color32::from_white_alpha(5)
        } else {
            Color32::from_black_alpha(12)
        };
        cv.circle(c, f32::from(i) * 4.0, 1.0, shade);
    }

    let a = lit_to(turn);
    let at = |r: f32| (c.0 + r * a.sin(), c.1 - r * a.cos());
    cv.line(at(27.0), at(52.0), 7.5, Color32::WHITE);
    cv.dot(at(27.0), 3.75, Color32::WHITE);
    cv.dot(at(52.0), 3.75, Color32::WHITE);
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
        "breakwater_window",
        title,
        vec2(WIDTH, HEIGHT),
        |ui: &mut Ui, cv| {
            backdrop(ui, cv);
            let name = edited.label();
            title_glow(cv, &name);
            let mut lower = cv.clone();
            lower.at = cv.p(0.0, DROP);
            open = !bars(ui, &lower, &mut edited, owner, &BARS);
            chip(cv, &name, owner);

            let params = edited.kind.params();
            for (param, info) in params.iter().enumerate().take(KNOB_X.len()) {
                let v = shown(&edited, track, slot, param, beat);
                let x = KNOB_X[param];
                let free = editable(track, slot, param);
                let target = AutoTarget::Fx {
                    slot: slot as u8,
                    param: param as u8,
                };
                let ink = if free { INK } else { rgb(0x66, 0x7a, 0x88) };
                cv.text(
                    (NAME_X[param], NAME_Y),
                    Align2::LEFT_CENTER,
                    31.0,
                    ink,
                    info.name,
                    false,
                );
                knob(cv, x, info.to_norm(v));
                // A dot by a knob that has a lane, as on the other effects' knobs.
                if !track.auto.lane(target).is_empty() {
                    cv.dot((x - 96.0, 306.0), 6.0, CYAN);
                    ui.interact(
                        cv.r(x - 108.0, 294.0, x - 84.0, 318.0),
                        ui.scope_id().with(("breakwater_automated", slot, param)),
                        Sense::hover(),
                    )
                    .on_hover_text(tr("Automated"));
                }
                let field = cv.r(x - 99.0, 467.0, x + 99.0, 522.0);
                cv.fill(field, 28.0, rgb(0x04, 0x10, 0x19));
                cv.outline(field, 28.0, 2.4, rgb(0x36, 0x52, 0x63));
                cv.text(
                    (x, 495.0),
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
                        ("breakwater_knob", slot, param),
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
        "Drag a knob to adjust  ·  double-click to reset",
        0.0,
        TextFormat {
            font_id: FontId::proportional(29.0 * cv.k),
            italics: true,
            color: rgb(0xb4, 0xd2, 0xe0),
            ..Default::default()
        },
    );
    let galley = cv.g.layout_job(job);
    let at: Pos2 = cv.p(50.0, 618.0) - vec2(0.0, galley.size().y / 2.0);
    cv.g.galley(at, galley, INK);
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
    fn on_screen(x: f32, y: f32) -> Pos2 {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(SCREEN.0, SCREEN.1));
        let k = painted_panel::scale_for(screen, vec2(WIDTH, HEIGHT));
        screen.center() + (vec2(x, y) - vec2(WIDTH, HEIGHT) / 2.0) * k
    }

    #[test]
    fn the_picture_is_the_size_of_the_design() {
        let png = eframe::icon_data::from_png_bytes(PLATE_PNG).expect("the picture decodes");
        assert_eq!((png.width, png.height), (WIDTH as u32, HEIGHT as u32));
    }

    #[test]
    fn every_knob_turns_to_both_ends_and_resets_and_the_window_closes() {
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::SoftClip)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let mut h = Harness::new(SCREEN.0, SCREEN.1);
        macro_rules! ui {
            () => {
                |ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &Meters::default())
            };
        }
        h.settle(ui!());
        for (param, info) in FxKind::SoftClip.params().iter().enumerate() {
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
        h.click(on_screen(1960.0, 46.0), ui!());
        assert_eq!(s.mixer.fx_window, None, "the close button");
    }
}

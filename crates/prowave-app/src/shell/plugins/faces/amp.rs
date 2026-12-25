//! Amp Designer: the faceplate with its six knobs, then the amplifier, the cabinet and where
//! the microphone stands.

use gpui::{div, AnyElement, IntoElement, ParentElement, Styled};
use prowave_document::i18n::tr;
use prowave_document::model::Insert;
use prowave_engine::{AMP_CABS, AMP_MODELS};
use prowave_fx::amp::idx;
use prowave_studio::fx_ui::knob_text;
use prowave_ui_kit::{dp, hex, Knob, Slider, Taper};

use super::super::face::Face;
use super::super::graph;
use crate::shell::canvas::{Area, Canvas};

const PLATE_W: f32 = 470.0;
const PLATE_H: f32 = 146.0;
const PAD: f32 = 14.0;
const AMP: usize = 0;
const CABINET: usize = 7;
const MIC: usize = 8;
/// Gain, Bass, Mid, Treble, Presence and Master.
const KNOBS: [(usize, &str); 6] = [
    (1, "Gain"),
    (2, "Bass"),
    (3, "Mid"),
    (4, "Treble"),
    (5, "Presence"),
    (6, "Master"),
];
/// Where the knobs stand on the faceplate.
const KNOB_Y: f32 = 104.0;
const KNOB_SIZE: f32 = 32.0;

fn knob_x(i: usize) -> f32 {
    42.0 + i as f32 * 54.0
}

pub(crate) fn size(_: &Insert) -> (f32, f32) {
    (PLATE_W + 2.0 * PAD, PLATE_H + 2.0 * PAD + 84.0)
}

pub(crate) fn draw(face: &Face) -> AnyElement {
    let row = || div().flex().items_center().gap(dp(8.0));
    let mic = Slider::new(
        face.id("mic"),
        face.values.value(MIC),
        Taper::linear(0.0, 1.0),
    )
    .width(120.0)
    .default_value(face.info(MIC).default)
    .disabled(!face.values.free(MIC))
    .label(tr("Mic"))
    .tooltip(tr("From the edge of the cone to its centre"))
    .on_edit(face.edit(MIC));
    let amount = format!("{:.0} %", face.values.value(MIC) * 100.0);
    let distance = face.info(idx::MIC_DISTANCE);
    let span = Taper::linear(distance.min, distance.max);
    let distance_slider = Slider::new(
        face.id("distance"),
        face.values.value(idx::MIC_DISTANCE),
        span,
    )
    .width(120.0)
    .default_value(distance.default)
    .disabled(!face.values.free(idx::MIC_DISTANCE))
    .label(tr("Distance"))
    .on_edit(face.edit(idx::MIC_DISTANCE));
    let far = face.text(idx::MIC_DISTANCE, face.values.value(idx::MIC_DISTANCE));
    div()
        .flex()
        .flex_col()
        .gap(dp(6.0))
        .p(dp(PAD))
        .child(faceplate(face))
        .child(
            row()
                .child(tr("Amp"))
                .child(face.choice(AMP, 150.0))
                .child(tr("Cabinet"))
                .child(face.choice(CABINET, 150.0)),
        )
        .child(row().child(tr("Mic")).child(mic).child(amount))
        .child(
            row()
                .child(tr("Mic Type"))
                .child(face.choice(idx::MIC_TYPE, 120.0))
                .child(tr("Distance"))
                .child(distance_slider)
                .child(far),
        )
        .into_any_element()
}

/// The amplifier itself: dark tolex, a cream piping, the names and a speaker grille.
fn faceplate(face: &Face) -> gpui::Stateful<gpui::Div> {
    let at = |param: usize, names: usize| {
        (face.values.value(param).round().max(0.0) as usize).min(names - 1)
    };
    let model = AMP_MODELS[at(AMP, AMP_MODELS.len())];
    let cabinet = AMP_CABS[at(CABINET, AMP_CABS.len())];
    let values: Vec<String> = KNOBS
        .iter()
        .map(|&(p, _)| knob_text(face.info(p), face.values.value(p)))
        .collect();
    let paint = move |c: &mut Canvas, a: Area, _: prowave_ui_kit::Theme| {
        c.framed(a, 7.0, hex(0x23211e), hex(0x0c0c0c));
        c.outline(a.shrunk(4.0, 4.0), 5.0, 1.0, hex(0x6d5f43));
        let (cream, dim) = (hex(0xf1e7cd), hex(0x9c8f74));
        c.text(a.x + 18.0, a.y + 17.0, 10.0, hex(0xc8b68c), "PRO WAVE");
        c.text(a.x + 18.0, a.y + 39.0, 19.0, cream, model);
        c.text(a.x + 18.0, a.y + 57.0, 10.5, dim, cabinet);
        let grille = Area::new(a.right() - 130.0, a.y + 12.0, 118.0, a.h - 24.0);
        c.round(grille, 4.0, hex(0x3a3225));
        c.clip(grille, |c| {
            let mut x = grille.x - grille.h;
            while x < grille.right() {
                c.line(
                    &[(x, grille.bottom()), (x + grille.h, grille.y)],
                    1.0,
                    hex(0x473d2d),
                );
                x += 5.0;
            }
            let (cx, cy) = (grille.x + grille.w / 2.0, grille.y + grille.h / 2.0);
            let disc = |r: f32| Area::new(cx - r, cy - r, 2.0 * r, 2.0 * r);
            c.round(disc(40.0), 40.0, hex(0x1b1813));
            c.outline(disc(40.0), 40.0, 2.0, hex(0x5c503a));
            c.outline(disc(27.0), 27.0, 1.0, hex(0x352f24));
            c.round(disc(11.0), 11.0, hex(0x2a251d));
        });
        for (i, (_, label)) in KNOBS.iter().enumerate() {
            let x = a.x + knob_x(i);
            let width = c.width_of(label, 9.5);
            c.text(x - width / 2.0, a.y + 76.0, 9.5, dim, label);
            let width = c.width_of(&values[i], 9.5);
            c.text(x - width / 2.0, a.y + 130.0, 9.5, cream, &values[i]);
        }
    };
    let knobs = KNOBS.iter().enumerate().map(|(i, &(param, label))| {
        let knob = Knob::new(
            face.id(format!("knob{param}")),
            face.values.value(param),
            Taper::linear(face.info(param).min, face.info(param).max),
        )
        .arc(hex(0xc8b68c))
        .size(KNOB_SIZE)
        .default_value(face.info(param).default)
        .disabled(!face.values.free(param))
        .label(label)
        .on_edit(face.edit(param));
        div()
            .absolute()
            .left(dp(knob_x(i) - KNOB_SIZE / 2.0))
            .top(dp(KNOB_Y - KNOB_SIZE / 2.0))
            .child(knob)
            .into_any_element()
    });
    graph::graph(face.id("plate"), (PLATE_W, PLATE_H), paint, knobs)
}

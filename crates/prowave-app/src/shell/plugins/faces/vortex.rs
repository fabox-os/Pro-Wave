//! Vortex Pulse, as the egui app draws it: the pedal itself. Four knobs (Level, Tone, Attack,
//! Sustain) and the VCA selector on the glass panel, a lamp that shows the pedal is on and how
//! hard it compresses, and the footswitch, which bypasses it.

mod pedal;
mod selector;

use gpui::{div, AnyElement, IntoElement, ParentElement, Styled};
use prowave_document::i18n::tr;
use prowave_document::model::Insert;
use prowave_engine::vortex_pulse::{idx, VCA_NAMES};
use prowave_studio::vortex_ui::{KNOBS, KNOB_Y, SWITCH_Y};
use prowave_ui_kit::{hex, Theme};

use super::super::face::Face;
use super::super::{graph, Act};
use super::stage::{arc, dot, hit, knob_at, tint, Grid};
use crate::shell::canvas::{Area, Canvas};

const GRID: Grid = Grid {
    s: 0.625,
    from: (0.0, 0.0),
    to: (544.0, 864.0),
};
const KNOB: f32 = 70.0;
/// The radius of the ring of a knob of that size.
const RING: f32 = KNOB * 0.43;

const CYAN: u32 = 0x58d2ff;
const ICE: u32 = 0xe4f3ff;
const SOFT: u32 = 0xa9d0f0;
const FAINT: u32 = 0x6d9cc6;

pub(crate) fn size(_: &Insert) -> (f32, f32) {
    GRID.size()
}

pub(crate) fn draw(face: &Face) -> AnyElement {
    let later = face.values.value(idx::VCA) >= 0.5;
    let vca_free = face.values.free(idx::VCA);
    let on = !face.values.insert.bypass;
    let reduction = face.reduction;
    let knobs: Vec<((f32, f32), f32)> = KNOBS
        .iter()
        .map(|k| {
            let norm = face.info(k.param).to_norm(face.values.value(k.param));
            (GRID.at(k.x, KNOB_Y), norm)
        })
        .collect();
    let paint = move |c: &mut Canvas, a: Area, _: Theme| {
        pedal::body(c, a);
        pedal::footswitch(c, on);
        selector::selector(c, later, vca_free);
        selector::lamp_row(c, on, reduction);
        for &(at, norm) in &knobs {
            ring(c, at, norm);
        }
    };

    let mut over: Vec<AnyElement> = Vec::new();
    for k in &KNOBS {
        let at = GRID.at(k.x, KNOB_Y);
        let shown = face.values.value(k.param);
        let knob = face
            .knob(k.param)
            .arc(hex(CYAN))
            .cap(hex(0xd6dce4), hex(0x6a707c))
            .pointer(hex(0xeaf8ff))
            .tooltip(format!("{} {shown:.1}", k.label))
            .wheel();
        over.push(knob_at(knob, KNOB, at));
        let at = (at.0 - 27.0, at.1 - 27.0);
        over.extend(dot(face, k.param, at, hex(CYAN)));
    }
    over.extend(dot(face, idx::VCA, GRID.at(262.0, 326.0), hex(CYAN)));
    over.extend(vca_picks(face, later, vca_free));
    let foot = GRID.span(143.0, 653.0, 402.0, 832.0);
    let run = face.act(Act::Bypass);
    // Not "foot": the window's footer is called that.
    let bypass = hit(face, "footswitch", foot, tr("Bypass"), true, run);
    over.push(bypass.into_any_element());
    let pedal = graph::graph(face.id("pedal"), GRID.size(), paint, over);
    // The window is wider than the pedal.
    div()
        .flex()
        .justify_center()
        .w_full()
        .child(pedal)
        .into_any_element()
}

/// The places of the selector that pick a part: the switch flips it, each arrow and label picks
/// its own.
fn vca_picks(face: &Face, later: bool, free: bool) -> Vec<AnyElement> {
    if !free {
        return Vec::new();
    }
    let flipped = f32::from(u8::from(!later));
    [
        ("vca-switch", (236.0, 306.0), 18.0, flipped, "VCA SELECTOR"),
        ("vca-left", (126.0, 178.0), 22.0, 0.0, VCA_NAMES[0]),
        ("vca-1986", (184.0, 234.0), 16.0, 0.0, VCA_NAMES[0]),
        ("vca-later", (308.0, 364.0), 16.0, 1.0, VCA_NAMES[1]),
        ("vca-right", (366.0, 418.0), 22.0, 1.0, VCA_NAMES[1]),
    ]
    .into_iter()
    .map(|(what, (x0, x1), half, value, label)| {
        let a = GRID.span(x0, SWITCH_Y - half, x1, SWITCH_Y + half);
        let run = face.act(Act::Set(idx::VCA, value));
        hit(face, what, a, label, false, run).into_any_element()
    })
    .collect()
}

/// The shadow, the glow and the two ends of a knob's ring.
fn ring(c: &mut Canvas, (x, y): (f32, f32), norm: f32) {
    super::stage::disc(c, (x, y + 2.0), RING + 1.0, tint(0, 100));
    if norm > 0.002 {
        let to = -225.0 + 270.0 * norm;
        arc(c, (x, y), RING, (-225.0, to), 9.0, tint(CYAN, 34));
    }
    for end in [-225.0f32, 45.0] {
        let (sin, cos) = end.to_radians().sin_cos();
        let at = (x + cos * (RING + 4.0), y + sin * (RING + 4.0));
        super::stage::disc(c, at, 1.8, hex(CYAN));
    }
}

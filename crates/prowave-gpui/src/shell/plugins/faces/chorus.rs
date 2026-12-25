//! The Chorus, as the egui app draws it (Logic: Chorus): the effect's name, the two voices the
//! slow sweep pulls apart and together, and the knobs Speed, Depth and Blend. A knob's figure
//! shows when the pointer rests on it. Bypass and Reset are the window's header.

use gpui::{AnyElement, IntoElement};
use prowave_document::i18n::tr;
use prowave_document::model::Insert;
use prowave_studio::chorus_ui::{readout, voices, KNOBS, KNOB_Y, SWEEP_X0, SWEEP_X1, SWEEP_Y};
use prowave_ui_kit::{hex, Theme};

use super::super::face::Face;
use super::super::graph;
use super::stage::{arc, centred, disc, dot, knob_at, rounded, tint, Grid};
use crate::shell::canvas::{Area, Canvas};

const GRID: Grid = Grid {
    s: 0.5,
    from: (32.0, 125.0),
    to: (1985.0, 1198.0),
};
const KNOB: f32 = 60.0;
/// The radius of the glowing ring round a knob.
const RING: f32 = 36.0;

const CYAN: u32 = 0x3cd8f0;
const GOLD: u32 = 0xf0b058;
const TEXT: u32 = 0xeaeef4;
const SOFT: u32 = 0xa8b2c0;
const FAINT: u32 = 0x848e9c;

pub(crate) fn size(_: &Insert) -> (f32, f32) {
    GRID.size()
}

pub(crate) fn draw(face: &Face) -> AnyElement {
    let params = face
        .values
        .insert
        .kind
        .clamp_params(face.values.insert.params);
    let name = face.values.insert.label();
    let knobs: Vec<_> = KNOBS
        .iter()
        .map(|&(param, label, word, x, gold)| {
            let ring = if gold { GOLD } else { CYAN };
            (
                GRID.at(x, KNOB_Y),
                label,
                word,
                ring,
                face.values.free(param),
            )
        })
        .collect();
    let paint = move |c: &mut Canvas, a: Area, _: Theme| {
        body(c, a, &name);
        sweep(c, params[0], params[1]);
        for &(at, label, word, ring, free) in &knobs {
            let (x, y) = at;
            let ink = |color| hex(if free { color } else { FAINT });
            centred(c, (x, y - 50.0), 15.0, ink(SOFT), label);
            disc(c, (x, y + 3.0), RING + 4.0, tint(0, 140));
            disc(c, at, RING, hex(0x08101a));
            arc(c, at, RING - 1.0, (0.0, 360.0), 10.0, tint(ring, 24));
            arc(c, at, RING - 1.0, (0.0, 360.0), 6.0, tint(ring, 56));
            arc(c, at, RING - 1.0, (0.0, 360.0), 2.2, hex(ring));
            centred(c, (x, y + 51.0), 19.0, ink(TEXT), word);
        }
        c.text(
            GRID.x(73.0),
            GRID.y(1144.0),
            15.0,
            hex(FAINT),
            tr("Drag a knob to adjust · double-click to reset"),
        );
    };
    let mut over: Vec<AnyElement> = Vec::new();
    for &(param, _, _, x, _) in &KNOBS {
        let at = GRID.at(x, KNOB_Y);
        let knob = face
            .knob(param)
            // The ring round the knob is its light: the value does not fill one.
            .arc(tint(0, 0))
            .cap(hex(0xe4e6ea), hex(0x585c62))
            .pointer(hex(0xf6f8fc))
            .tooltip(face.text(param, face.values.value(param)))
            .wheel();
        over.push(knob_at(knob, KNOB, at));
        over.extend(dot(face, param, (at.0 - 40.0, at.1 - 34.0), hex(0xf5d05e)));
    }
    graph::graph(face.id("display"), GRID.size(), paint, over).into_any_element()
}

/// The brushed ground, the effect's name and the metal rule under it.
fn body(c: &mut Canvas, a: Area, name: &str) {
    c.framed(a, 12.0, hex(0x0b111b), hex(0x4a5464));
    let (x0, x1) = (GRID.x(40.0), GRID.x(1977.0));
    let mut y = 262.0;
    while y < 1190.0 {
        let light = if (y as i32 / 6) % 3 == 0 { 7 } else { 3 };
        c.rect(
            Area::new(x0, GRID.y(y), x1 - x0, 1.0),
            tint(0xffffff, light),
        );
        y += 6.0;
    }
    c.text(GRID.x(80.0), GRID.y(183.0), 16.0, hex(0x8484ee), "Time");
    disc(c, GRID.at(173.0, 185.0), 1.0, hex(FAINT));
    c.text(GRID.x(198.0), GRID.y(183.0), 23.0, hex(0xd8deea), name);
    let rule = GRID.span(35.0, 243.0, 1982.0, 255.0);
    c.shaded(&rounded(rule, 1.0), hex(0x848890), hex(0x30343c));
}

/// The two voices of the chorus on their lit panel.
fn sweep(c: &mut Canvas, rate: f32, depth: f32) {
    let panel = GRID.span(73.0, 306.0, 1943.0, 809.0);
    c.round(panel, 9.0, hex(0x070c16));
    // The soft light at the top middle.
    c.clip(panel, |c| {
        for k in 0..16 {
            let t = k as f32 / 15.0;
            let r = (560.0 - t * 520.0) * GRID.s;
            disc(c, GRID.at(990.0, 300.0), r, tint(0x6a84a0, 5));
        }
    });
    c.outline(panel, 9.0, 10.0, tint(CYAN, 20));
    c.outline(panel, 9.0, 6.0, tint(CYAN, 50));
    c.outline(panel, 9.0, 2.0, hex(CYAN));
    c.line(
        &[GRID.at(SWEEP_X0, SWEEP_Y), GRID.at(SWEEP_X1, SWEEP_Y)],
        1.0,
        tint(0xffffff, 40),
    );
    for voice in voices(rate, depth) {
        let points: Vec<(f32, f32)> = voice.into_iter().map(|(x, y)| GRID.at(x, y)).collect();
        c.line(&points, 7.0, tint(CYAN, 18));
        c.line(&points, 4.0, tint(CYAN, 44));
        c.line(&points, 2.4, hex(0x58e0ff));
    }
    c.text(
        GRID.x(118.0),
        GRID.y(764.0),
        14.0,
        hex(0xc4ccd8),
        &readout(rate, depth),
    );
}

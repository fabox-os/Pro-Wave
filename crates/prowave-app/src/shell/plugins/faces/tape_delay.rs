//! The Tape Delay, as the egui app draws it (Logic: Tape Delay): the effect's name, the line of
//! the dry sound with a tap for each repeat, and the knobs Time, Feedback, Tone, Ping-Pong and
//! Mix. Bypass and Reset are the window's header.

use gpui::{AnyElement, IntoElement};
use prowave_document::i18n::tr;
use prowave_document::model::Insert;
use prowave_studio::tape_delay_ui::{readout, repeats, KNOBS, KNOB_Y, LINE_X0, LINE_X1, LINE_Y};
use prowave_ui_kit::{hex, Theme};

use super::super::face::Face;
use super::super::graph;
use super::stage::{arc, centred, disc, dot, knob_at, tint, Grid};
use crate::shell::canvas::{Area, Canvas};

const GRID: Grid = Grid {
    s: 0.5,
    from: (47.0, 120.0),
    to: (1953.0, 1038.0),
};
const KNOB: f32 = 68.0;
/// The radius of the ring of a knob of that size.
const RING: f32 = KNOB * 0.43;

const BLUE: u32 = 0x3d8bff;
const TEXT: u32 = 0xe4eaf2;
const SOFT: u32 = 0xa4b0c2;
const FAINT: u32 = 0x707e92;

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
    let knobs: Vec<Shown> = KNOBS
        .iter()
        .map(|&(param, label, x)| {
            let value = face.values.value(param);
            Shown {
                at: GRID.at(x, KNOB_Y),
                label,
                value: face.text(param, value),
                norm: face.info(param).to_norm(value),
                free: face.values.free(param),
            }
        })
        .collect();
    let paint = move |c: &mut Canvas, a: Area, _: Theme| {
        body(c, a, &name);
        line(c, params[0], params[1]);
        for knob in &knobs {
            under(c, knob);
        }
        c.text(
            GRID.x(84.0),
            GRID.y(991.0),
            13.0,
            hex(FAINT),
            tr("Drag a knob to adjust · double-click to reset"),
        );
    };
    let mut over: Vec<AnyElement> = Vec::new();
    for &(param, _, x) in &KNOBS {
        let at = GRID.at(x, KNOB_Y);
        let knob = face
            .knob(param)
            .arc(hex(0x5aa4ff))
            .cap(hex(0xa8c4e4), hex(0x2a3c5c))
            .pointer(hex(0xf2f6fc))
            .wheel();
        over.push(knob_at(knob, KNOB, at));
        over.extend(dot(face, param, (at.0 - 31.0, at.1 - 28.0), hex(0xf5d05e)));
    }
    graph::graph(face.id("display"), GRID.size(), paint, over).into_any_element()
}

/// What is painted of one knob: its place, name, figure and setting.
struct Shown {
    at: (f32, f32),
    label: &'static str,
    value: String,
    norm: f32,
    free: bool,
}

/// The name of a knob, its shadow and glowing arc, and its figure.
fn under(c: &mut Canvas, knob: &Shown) {
    let (x, y) = knob.at;
    let ink = |color| hex(if knob.free { color } else { FAINT });
    centred(c, (x, y - 41.0), 15.0, ink(SOFT), knob.label);
    disc(c, (x, y + 3.0), RING + 4.0, tint(0, 140));
    if knob.norm > 0.002 {
        let to = -225.0 + 270.0 * knob.norm;
        arc(c, knob.at, RING, (-225.0, to), 11.0, tint(BLUE, 40));
    }
    centred(c, (x, y + 41.0), 15.0, ink(TEXT), &knob.value);
}

/// The ground, its edge, the effect's name and the lines under it.
fn body(c: &mut Canvas, a: Area, name: &str) {
    c.framed(a, 12.0, hex(0x09111f), hex(0x5c6e84));
    c.outline(a.shrunk(1.5, 1.5), 10.0, 1.0, hex(0x1c3c6c));
    let (x0, x1) = (GRID.x(50.0), GRID.x(1950.0));
    c.rect(Area::new(x0, GRID.y(212.0), x1 - x0, 1.2), hex(0x244070));
    c.rect(Area::new(x0, GRID.y(226.0), x1 - x0, 1.0), hex(0x162640));
    c.text(GRID.x(90.0), GRID.y(165.0), 16.0, hex(0x6aa6ff), "Time");
    disc(c, GRID.at(171.0, 168.0), 1.0, hex(FAINT));
    c.text(GRID.x(192.0), GRID.y(165.0), 19.0, hex(TEXT), name);
}

/// The dry sound on a glowing line, with a tap for each repeat: where it falls, in
/// milliseconds, and fainter the more the feedback has faded it.
fn line(c: &mut Canvas, time: f32, feedback: f32) {
    let panel = GRID.span(85.0, 272.0, 1706.0, 702.0);
    c.framed(panel, 9.0, hex(0x081120), hex(0x1c2c48));
    let top = GRID.span(100.0, 272.0, 1690.0, 272.0);
    c.rect(Area::new(top.x, top.y, top.w, 1.4), hex(0x244480));
    let ends = [GRID.at(LINE_X0, LINE_Y), GRID.at(LINE_X1, LINE_Y)];
    c.line(&ends, 14.0, tint(BLUE, 16));
    c.line(&ends, 7.0, tint(BLUE, 40));
    c.line(&ends, 2.4, hex(0x4a94ff));
    c.text(GRID.x(135.0), GRID.y(444.0), 14.0, hex(SOFT), "dry");
    c.text_right(
        GRID.x(1660.0),
        GRID.y(444.0),
        14.0,
        hex(SOFT),
        &readout(time, feedback),
    );
    for r in repeats(time, feedback) {
        let level = r.level;
        let on = GRID.at(r.x, LINE_Y);
        // A soft swell on the line where the repeat falls.
        disc(c, on, 9.0 * level, tint(BLUE, (60.0 * level) as u8));
        let tip = GRID.at(r.x, LINE_Y + 40.0 * level.max(0.8));
        c.line(
            &[on, tip],
            1.6,
            tint(0xc4daff, (115.0 + 140.0 * level) as u8),
        );
        let head = (tip.0, tip.1 - 2.0);
        disc(c, head, 6.0, tint(0x2a5cb0, (150.0 * level) as u8));
        disc(c, head, 1.6, hex(0xe0ecff));
        let ms = format!("{:.0}", r.ms);
        centred(c, GRID.at(r.x, 562.0), 14.0, hex(SOFT), &ms);
    }
}

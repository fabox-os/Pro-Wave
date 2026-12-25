//! Plumbline's face, as the egui app draws it (Logic: Pitch Correction): four groups of knobs,
//! the pitch the effect hears and the pitch it makes over the last seconds, and the twelve notes
//! of the key and scale, clicked to lock or unlock a note. The presets, Bypass and Reset are the
//! window's header.

mod graph;
mod keyboard;

use gpui::{AnyElement, IntoElement};
use prowave_document::model::Insert;
use prowave_studio::plumbline_ui::{Look, KNOBS, PANELS};
use prowave_ui_kit::{hex, Edit, Theme};

use super::super::face::Face;
use super::super::graph as canvas_graph;
use super::stage::{arc, centred, disc, dot, knob_at, tint, Grid};
use crate::shell::canvas::{Area, Canvas};

const GRID: Grid = Grid {
    s: 0.5,
    from: (16.0, 120.0),
    to: (1776.0, 990.0),
};
const KNOB: f32 = 59.0;
const RING: f32 = KNOB * 0.43;

const GOLD: u32 = 0xe9c46a;
const GOLD_DIM: u32 = 0x8c7138;
const CYAN: u32 = 0x22d3ee;
const PANEL: u32 = 0x10141c;
const WELL: u32 = 0x04060a;
const TEXT: u32 = 0xe6e9ef;
const SOFT: u32 = 0x9aa3b2;
const FAINT: u32 = 0x5c6472;
const YELLOW: u32 = 0xf5d05e;

pub(crate) fn size(_: &Insert) -> (f32, f32) {
    GRID.size()
}

/// What is painted of one knob.
struct Shown {
    at: (f32, f32),
    label: &'static str,
    value: String,
    free: bool,
}

pub(crate) fn draw(face: &Face) -> AnyElement {
    let knobs: Vec<Shown> = KNOBS
        .iter()
        .map(|k| {
            let value = face.values.value(k.param);
            Shown {
                at: GRID.at(k.x, k.y),
                label: k.label,
                value: face
                    .text(k.param, value)
                    .replace(" ms", "ms")
                    .replace(" Hz", "Hz"),
                free: face.values.free(k.param),
            }
        })
        .collect();
    let graph = graph::Picture::of(face);
    let keys = keyboard::mask(face);
    let paint = move |c: &mut Canvas, a: Area, _: Theme| {
        body(c, a);
        for (title, x0, y0, x1, y1, teal) in PANELS {
            panel(c, title, GRID.span(x0, y0, x1, y1), teal);
        }
        graph.paint(c);
        keyboard::paint(c, keys);
        for knob in &knobs {
            under(c, knob);
        }
    };
    let mut over: Vec<AnyElement> = keyboard::keys(face);
    for k in &KNOBS {
        let at = GRID.at(k.x, k.y);
        over.push(knob(face, k.param, k.look, at));
        over.extend(dot(face, k.param, (at.0 - 26.0, at.1 - 24.0), hex(YELLOW)));
    }
    canvas_graph::graph(face.id("plate"), GRID.size(), paint, over).into_any_element()
}

/// A knob: brushed gold or blue stone. Its setting is a whole number, as in the egui app.
fn knob(face: &Face, param: usize, look: Look, at: (f32, f32)) -> AnyElement {
    let info = face.info(param);
    let (cap, pointer) = match look {
        Look::Gold => ((0xf3dea6, 0x7a5a22), 0x2a1c06),
        Look::Blue => ((0x4a93f0, 0x05163a), 0xe6f6ff),
    };
    let knob = face
        .knob(param)
        .arc(hex(CYAN))
        .cap(hex(cap.0), hex(cap.1))
        .pointer(hex(pointer))
        .wheel();
    // The wheel and the arrows move a hundredth of the range: below a hundred that rounds back
    // to where it was, so those turn a whole step at a time.
    let knob = if info.max - info.min < 100.0 {
        knob.step(1.0)
    } else {
        let edit = face.edit(param);
        knob.on_edit(move |gesture, window, cx| {
            let gesture = match *gesture {
                Edit::Change(value) => Edit::Change(value.round()),
                other => other,
            };
            edit(&gesture, window, cx);
        })
    };
    knob_at(knob, KNOB, at)
}

/// A knob's label, shadow and figure.
fn under(c: &mut Canvas, knob: &Shown) {
    let (x, y) = knob.at;
    let ink = |color| hex(if knob.free { color } else { FAINT });
    centred(c, (x, y - 34.0), 8.0, ink(SOFT), knob.label);
    disc(c, (x, y + 2.0), RING + 3.0, tint(0, 130));
    arc(c, knob.at, RING, (-225.0, 45.0), 3.0, hex(0x161b24));
    centred(c, (x, y + 36.0), 10.0, ink(TEXT), &knob.value);
}

/// The dark ground, its gold edge and the glowing line along the bottom.
fn body(c: &mut Canvas, a: Area) {
    c.framed(a, 12.0, hex(0x0a0d13), hex(GOLD_DIM));
    let line = [GRID.at(22.0, 970.0), GRID.at(1754.0, 970.0)];
    c.line(&line, 7.0, tint(CYAN, 18));
    c.line(&line, 3.5, tint(CYAN, 40));
    c.line(&line, 1.4, hex(CYAN));
}

/// A group's panel: its number and title with a dot, a hairline under it.
fn panel(c: &mut Canvas, title: &str, a: Area, teal: bool) {
    c.framed(a, 8.0, hex(PANEL), hex(GOLD_DIM));
    let (accent, spot) = if teal {
        (CYAN, CYAN)
    } else {
        (0xd6ecf2, 0xf3e3b0)
    };
    let (number, name) = title.split_once("  ").unwrap_or(("", title));
    let y = a.y + 36.0 * GRID.s;
    let x = a.x + 22.0 * GRID.s;
    let width = c.text(x, y, 9.6, hex(GOLD), number);
    c.text(x + width + 10.0, y, 9.6, hex(accent), name);
    disc(c, (a.right() - 28.0 * GRID.s, y), 4.2, hex(spot));
    let line = Area::new(x, a.y + 63.0 * GRID.s, a.w - 43.0 * GRID.s, 1.0);
    c.rect(line, tint(GOLD_DIM, 180));
}

//! Plumbline's keyboard: the twelve notes of the key and scale, those allowed lit. A click
//! locks or unlocks a note, and the scale becomes Custom.

use gpui::{AnyElement, InteractiveElement, IntoElement};
use prowave_engine::plumbline::key_scale::NAMES;
use prowave_studio::plumbline_ui::{
    allowed_notes, toggled_note, BLACKS, BLACK_HALF, BLACK_TOP, KEYS, WHITES,
};
use prowave_ui_kit::hex;

use super::super::super::face::Face;
use super::super::stage::{centred, hit, tint};
use super::{CYAN, FAINT, GOLD_DIM, GRID, PANEL, SOFT, TEXT, WELL};
use crate::shell::canvas::{Area, Canvas};

/// The notes allowed now.
pub(super) fn mask(face: &Face) -> u16 {
    allowed_notes(&face.values.insert.params)
}

fn white(i: usize) -> Area {
    let (x0, x1, top, bottom) = KEYS;
    let width = (x1 - x0) / 7.0;
    GRID.span(
        x0 + width * i as f32 + 1.0,
        top,
        x0 + width * (i as f32 + 1.0) - 1.0,
        bottom,
    )
}

fn black(boundary: f32) -> Area {
    let (x0, x1, _, bottom) = KEYS;
    let x = x0 + (x1 - x0) / 7.0 * boundary;
    GRID.span(x - BLACK_HALF, BLACK_TOP, x + BLACK_HALF, bottom)
}

pub(super) fn paint(c: &mut Canvas, mask: u16) {
    let outer = GRID.span(462.0, 660.0, 1323.0, 925.0);
    c.framed(outer, 8.0, hex(PANEL), hex(GOLD_DIM));
    let title = "INTERACTIVE CHROMATIC KEYBOARD SCALE FILTER";
    c.text(GRID.x(488.0), GRID.y(689.0), 9.2, hex(TEXT), title);
    let hint = "CLICK KEYS TO LOCK / UNLOCK NOTES";
    c.text(GRID.x(488.0), GRID.y(716.0), 7.0, hex(SOFT), hint);
    let well = GRID.span(487.0, 730.0, 1299.0, 898.0);
    c.framed(well, 6.0, hex(WELL), hex(GOLD_DIM));
    let allowed = |pc: usize| mask & (1 << pc) != 0;
    for (i, &pc) in WHITES.iter().enumerate() {
        let a = white(i);
        let (top, bottom) = if allowed(pc) {
            (0xd8b872, 0xb38c3c)
        } else {
            (0x3a3e46, 0x22252b)
        };
        let key = [
            (a.x, a.y),
            (a.right(), a.y),
            (a.right(), a.bottom()),
            (a.x, a.bottom()),
        ];
        c.shaded(&key, hex(top), hex(bottom));
        let ink = if allowed(pc) { 0xffffff } else { SOFT };
        let at = (a.x + a.w / 2.0, a.bottom() - 11.0);
        centred(c, at, 9.0, hex(ink), NAMES[pc]);
    }
    for (pc, boundary) in BLACKS {
        let a = black(boundary);
        c.corners(a, [0.0, 0.0, 4.0, 4.0], hex(0x2a303a));
        c.corners(a.shrunk(1.0, 1.0), [0.0, 0.0, 3.0, 3.0], hex(0x12151b));
        if allowed(pc) {
            let y = a.bottom() - 1.5;
            let line = [(a.x + 3.0, y), (a.right() - 3.0, y)];
            c.line(&line, 3.0, tint(CYAN, 60));
            c.line(&line, 1.4, hex(CYAN));
        }
        let ink = if allowed(pc) { 0xffffff } else { FAINT };
        let at = (a.x + a.w / 2.0, a.bottom() - 11.0);
        centred(c, at, 6.4, hex(ink), NAMES[pc]);
    }
}

/// What is clicked of the keys: the white ones, then the black ones over them.
pub(super) fn keys(face: &Face) -> Vec<AnyElement> {
    let mask = mask(face);
    let key = |pc: usize, a: Area| {
        let run = face.on_shell(move |shell, key, window, cx| {
            shell.plugin_set_many(key, &toggled_note(mask, pc), window, cx);
        });
        hit(face, format!("key{pc}"), a, NAMES[pc], false, run)
    };
    let whites = WHITES
        .iter()
        .enumerate()
        .map(|(i, &pc)| key(pc, white(i)).into_any_element());
    let blacks = BLACKS.iter().map(|&(pc, boundary)| {
        // The white key under it takes no press here.
        key(pc, black(boundary)).occlude().into_any_element()
    });
    whites.chain(blacks).collect()
}

//! The pedal's painting that does not move but for the footswitch: the body, the glass panel,
//! the labels, the name and the tread plate.

use prowave_studio::vortex_ui::KNOBS;
use prowave_ui_kit::hex;

use super::super::stage::{centred, disc, rounded, tint};
use super::{CYAN, FAINT, GRID, ICE, SOFT};
use crate::shell::canvas::{Area, Canvas};

/// A rounded rectangle shaded from `top` to `bottom`, with a line of `edge` inside it.
fn slab(c: &mut Canvas, a: Area, r: f32, (top, bottom): (u32, u32), edge: gpui::Rgba) {
    c.shaded(&rounded(a, r), hex(top), hex(bottom));
    c.outline(a, r, 1.2, edge);
}

pub(super) fn body(c: &mut Canvas, a: Area) {
    slab(c, a, 18.0, (0x3472b4, 0x1e4a82), hex(0x123058));
    c.outline(a.shrunk(2.0, 2.0), 16.0, 1.0, tint(0x9cccff, 70));
    // The lower body's side rails.
    for x in [10.0, 534.0] {
        let rail = GRID.span(x, 500.0, x, 800.0);
        c.rect(Area::new(rail.x, rail.y, 1.0, rail.h), tint(0x9cccff, 50));
    }
    let glass = GRID.span(22.0, 20.0, 522.0, 418.0);
    slab(c, glass, 14.0, (0x325c90, 0x1f4270), tint(0x8fd4ff, 170));
    // A diagonal gloss across the top left of the glass.
    let gloss = [
        GRID.at(30.0, 26.0),
        GRID.at(330.0, 26.0),
        GRID.at(120.0, 240.0),
        GRID.at(30.0, 240.0),
    ];
    c.polygon(&gloss, tint(0xffffff, 12));
    for (x, y) in [(47.0, 45.0), (497.0, 45.0), (33.0, 832.0), (511.0, 832.0)] {
        screw(c, GRID.at(x, y));
    }
    centred(c, GRID.at(272.0, 40.0), 10.0, hex(ICE), "CHECK");
    for sign in [-1.0f32, 1.0] {
        let x = 272.0 + sign * 84.0;
        let bracket = [
            GRID.at(x, 72.0),
            GRID.at(x + sign * 22.0, 72.0),
            GRID.at(x + sign * 38.0, 60.0),
            GRID.at(x + sign * 62.0, 60.0),
        ];
        c.line(&bracket, 1.6, hex(CYAN));
    }
    for knob in &KNOBS {
        let at = |dx: f32, y: f32| GRID.at(knob.x + dx, y);
        centred(c, at(0.0, 140.0), 13.5, hex(ICE), knob.label);
        centred(c, at(-38.0, 285.0), 8.4, hex(SOFT), knob.ends.0);
        centred(c, at(38.0, 285.0), 8.4, hex(SOFT), knob.ends.1);
        disc(c, at(0.0, 285.0), 1.2, hex(FAINT));
    }
    name(c);
}

/// The Output and Input strip, the pedal's name and its plate.
fn name(c: &mut Canvas) {
    let strip = GRID.span(22.0, 435.0, 522.0, 475.0);
    slab(c, strip, 8.0, (0x2b558c, 0x1b3c6a), tint(0x8fd4ff, 150));
    c.text(GRID.x(75.0), GRID.y(455.0), 13.5, hex(ICE), "OUTPUT");
    c.text_right(GRID.x(470.0), GRID.y(455.0), 13.5, hex(ICE), "INPUT");
    chevrons(c, GRID.at(46.0, 455.0), -1.0);
    chevrons(c, GRID.at(498.0, 455.0), 1.0);
    let (x, y) = GRID.at(272.0, 537.0);
    let title = "VORTEX PULSE";
    for (dx, dy) in [(1.6, 0.0), (-1.6, 0.0), (0.0, 1.6), (0.0, -1.6)] {
        centred(c, (x + dx, y + dy), 30.0, tint(CYAN, 40), title);
    }
    // Passes a little to each side make the strokes heavier.
    for (dx, dy) in [(0.8, 0.0), (-0.8, 0.0), (0.0, 0.8), (0.0, 0.0)] {
        centred(c, (x + dx, y + dy), 30.0, hex(0xeaf6ff), title);
    }
    let plate = GRID.span(58.0, 585.0, 487.0, 616.0);
    c.framed(plate, 6.0, hex(0x1a3a66), tint(0x8fd4ff, 110));
    let middle = (plate.x + plate.w / 2.0, plate.y + plate.h / 2.0);
    centred(c, middle, 12.0, hex(0xd4eaff), "COMPRESSION SUSTAINER");
}

/// A screw head with its slot.
fn screw(c: &mut Canvas, (x, y): (f32, f32)) {
    disc(c, (x, y + 0.8), 6.4, tint(0, 90));
    disc(c, (x, y), 6.0, hex(0x8c98a6));
    disc(c, (x - 1.0, y - 1.2), 4.0, hex(0xb4bfcb));
    c.outline(
        Area::new(x - 6.0, y - 6.0, 12.0, 12.0),
        6.0,
        1.0,
        hex(0x4a5664),
    );
    c.line(
        &[(x - 3.4, y + 2.4), (x + 3.4, y - 2.4)],
        1.4,
        hex(0x4a5664),
    );
}

/// Two chevrons pointing the way `dir` does.
pub(super) fn chevrons(c: &mut Canvas, (x, y): (f32, f32), dir: f32) {
    for k in [-4.0f32, 3.0] {
        let x = x - k * dir;
        let points = [
            (x - 3.5 * dir, y - 6.5),
            (x + 3.5 * dir, y),
            (x - 3.5 * dir, y + 6.5),
        ];
        c.line(&points, 5.0, tint(CYAN, 34));
        c.line(&points, 2.4, hex(CYAN));
    }
}

/// The footswitch: the tread plate in a glass frame, with the brand plate. A cyan glow shows
/// the pedal is on.
pub(super) fn footswitch(c: &mut Canvas, on: bool) {
    let frame = GRID.span(143.0, 653.0, 402.0, 832.0);
    if on {
        for (grow, a) in [(8.0, 14), (5.0, 24), (2.5, 40)] {
            let glow = frame.shrunk(-grow - 2.5, -grow - 2.5);
            c.outline(glow, 24.0 + grow, 2.5, tint(CYAN, a));
        }
    }
    slab(c, frame, 20.0, (0x5686b6, 0x2a568c), tint(0xc4e6ff, 160));
    let plate = GRID.span(158.0, 668.0, 387.0, 818.0);
    c.shaded(&rounded(plate, 16.0), hex(0x4a5664), hex(0x2c3642));
    // The tread: crossed diagonal lines.
    c.clip(plate.shrunk(1.0, 1.0), |c| {
        let mut x = plate.x - plate.h;
        while x < plate.right() + plate.h {
            let up = [(x, plate.bottom()), (x + plate.h, plate.y)];
            c.line(&up, 1.0, tint(0xa8b8c8, 60));
            let down = [(x, plate.y), (x + plate.h, plate.bottom())];
            c.line(&down, 1.0, tint(0x101822, 90));
            x += 7.5;
        }
    });
    c.outline(plate, 16.0, 1.2, hex(0x1a222e));
    let brand = GRID.span(170.0, 722.0, 375.0, 768.0);
    slab(c, brand, 6.0, (0x3a6a9a, 0x244a78), tint(0xc4e6ff, 120));
    let middle = (brand.x + brand.w / 2.0, brand.y + brand.h / 2.0);
    centred(c, middle, 18.0, hex(0xe8f4ff), "PRO WAVE");
}

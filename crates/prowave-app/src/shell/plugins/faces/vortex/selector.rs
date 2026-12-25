//! The pedal's VCA selector and lamp.

use prowave_engine::vortex_pulse::VCA_NAMES;
use prowave_studio::vortex_ui::{lamp, SWITCH_Y};
use prowave_ui_kit::hex;

use super::super::stage::{centred, rounded, tint};
use super::pedal::chevrons;
use super::{CYAN, FAINT, GRID, ICE};
use crate::shell::canvas::{Area, Canvas};

/// The selector's panel, the two names, the switch, and the model year under the plate.
pub(super) fn selector(c: &mut Canvas, later: bool, free: bool) {
    let panel = GRID.span(148.0, 312.0, 395.0, 405.0);
    c.framed(panel, 14.0, tint(0x102c52, 150), tint(0x8fd4ff, 170));
    centred(c, GRID.at(272.0, 332.0), 10.4, hex(ICE), "VCA SELECTOR");
    // The lines that run out from the arrows.
    for (x0, x1) in [(86.0, 130.0), (414.0, 458.0)] {
        c.line(
            &[GRID.at(x0, SWITCH_Y), GRID.at(x1, SWITCH_Y)],
            1.0,
            tint(CYAN, 110),
        );
    }
    chevrons(c, GRID.at(152.0, SWITCH_Y), -1.0);
    chevrons(c, GRID.at(392.0, SWITCH_Y), 1.0);
    let ink = |lit: bool| hex(if lit { ICE } else { FAINT });
    centred(c, GRID.at(208.0, SWITCH_Y), 10.0, ink(!later), VCA_NAMES[0]);
    let second = VCA_NAMES[1].to_uppercase();
    centred(c, GRID.at(336.0, SWITCH_Y), 10.0, ink(later), &second);
    switch(c, later, free);
    let year = if later { "LATER" } else { "1986" };
    centred(c, GRID.at(272.0, 630.0), 9.0, hex(FAINT), year);
    for (x0, x1) in [(196.0, 244.0), (300.0, 348.0)] {
        c.line(
            &[GRID.at(x0, 630.0), GRID.at(x1, 630.0)],
            1.0,
            tint(0x8fd4ff, 80),
        );
    }
}

/// The slide switch: a track with a wave on its right half, and the handle.
fn switch(c: &mut Canvas, later: bool, free: bool) {
    let track = GRID.span(240.0, SWITCH_Y - 13.0, 302.0, SWITCH_Y + 13.0);
    let edge = hex(if free { CYAN } else { FAINT });
    c.framed(track, track.h / 2.0, hex(0x132e54), edge);
    let middle = track.y + track.h / 2.0;
    let wave: Vec<(f32, f32)> = (0..=16)
        .map(|k| {
            let t = k as f32 / 16.0;
            (
                track.x + track.w * (0.56 + 0.34 * t),
                middle - (t * std::f32::consts::TAU * 1.5).sin() * 3.4,
            )
        })
        .collect();
    c.line(&wave, 1.3, hex(CYAN));
    let x = if later {
        track.right() - track.h / 2.0 - 2.0
    } else {
        track.x + track.h / 2.0 + 2.0
    };
    let handle = Area::new(x - 7.0, middle - 7.25, 14.0, 14.5);
    c.framed(handle, 4.0, hex(0xc8d2dc), hex(0x586472));
    for dx in [-2.5, 0.0, 2.5] {
        c.rect(
            Area::new(x + dx - 0.5, handle.y + 3.5, 1.0, handle.h - 7.0),
            hex(0x707c8a),
        );
    }
}

/// The lamp under CHECK: nine segments.
pub(super) fn lamp_row(c: &mut Canvas, on: bool, reduction: f32) {
    let pill = GRID.span(190.0, 58.0, 355.0, 86.0);
    c.framed(pill, pill.h / 2.0, hex(0x122c50), tint(0x8fd4ff, 170));
    let lit = lamp(on, reduction);
    for k in 0..9usize {
        let (x, y) = GRID.at(208.0 + k as f32 * 16.8, 72.0);
        let segment = Area::new(x - 3.2, y - 3.8, 6.4, 7.6);
        if k < lit {
            c.shaded(
                &rounded(segment.shrunk(-2.0, -2.0), 3.0),
                tint(CYAN, 40),
                tint(CYAN, 40),
            );
            c.round(segment, 2.0, hex(CYAN));
        } else {
            c.round(segment, 2.0, hex(0x2c6292));
        }
    }
}

//! The flat icons: the note tile, the kinds of channel, the waveform and the Drummer.

use super::{rgb, rot, Ink, Pen};
use crate::tracks_area::mix;

/// Logic's generic software-instrument icon: a flat dark green tile (rgb 44,60,47, a little
/// wider than tall) with a flat green (rgb 102,213,109) pair of beamed eighth notes. The
/// geometry was fitted to the pixels of a Logic Pro track icon (units: tile height = 26).
pub(super) fn note_tile<I: Ink>(p: &mut Pen<I>) {
    p.tile((34.0, 26.0), 1.6, rgb(44, 60, 47));
    let ink = rgb(102, 213, 109);
    // Two identical oval heads tilted 29.1°.
    for (hx, hy) in [(-6.082f32, 8.131f32), (3.958, 5.954)] {
        let oval: Vec<(f32, f32)> = (0..48)
            .map(|i| {
                let a = i as f32 / 48.0 * std::f32::consts::TAU;
                (a.cos() * 2.938, a.sin() * 2.44)
            })
            .collect();
        let head: Vec<(f32, f32)> = rot(&oval, (0.0, 0.0), -29.1, 1.0)
            .iter()
            .map(|(x, y)| (x + hx, y + hy))
            .collect();
        p.flat(&head, ink);
    }
    // Stems on the heads' right edges, then the thick beam rising to the right.
    p.flat(
        &[
            (-4.532, -7.765),
            (-3.279, -7.765),
            (-3.279, 8.131),
            (-4.532, 8.131),
        ],
        ink,
    );
    p.flat(
        &[
            (5.508, -10.33),
            (6.761, -10.33),
            (6.761, 5.954),
            (5.508, 5.954),
        ],
        ink,
    );
    // The beam's top corners are slightly rounded, as in Logic.
    let (tl, tr) = ((-4.532f32, -8.229f32), (6.761f32, -10.795f32));
    let mut beam = Vec::new();
    for (corner, from, to) in [(tl, (-4.532, -3.256), tr), (tr, tl, (6.761, -5.56))] {
        let r = 1.0;
        let towards = |q: (f32, f32)| {
            let (dx, dy) = (q.0 - corner.0, q.1 - corner.1);
            let len = (dx * dx + dy * dy).sqrt();
            (corner.0 + dx / len * r, corner.1 + dy / len * r)
        };
        let (a, b) = (towards(from), towards(to));
        // Quadratic curve from `a` to `b` with the sharp corner as control point.
        for i in 0..=6 {
            let t = i as f32 / 6.0;
            let u = 1.0 - t;
            beam.push((
                u * u * a.0 + 2.0 * u * t * corner.0 + t * t * b.0,
                u * u * a.1 + 2.0 * u * t * corner.1 + t * t * b.1,
            ));
        }
    }
    beam.push((6.761, -5.56));
    beam.push((-4.532, -3.256));
    p.flat(&beam, ink);
}

/// Aux: a dark teal tile with three bus lines that gather into one arrow.
pub(super) fn aux<I: Ink>(p: &mut Pen<I>) {
    p.rect(
        -16.0,
        -12.0,
        16.0,
        12.0,
        rgb(0x2a, 0x55, 0x58),
        rgb(0x1a, 0x37, 0x3a),
    );
    let teal = rgb(0x4f, 0xd1, 0xd1);
    for y in [-6.0, 0.0, 6.0] {
        p.line(&[(-11.0, y), (3.0, y)], 1.6, teal);
    }
    p.line(&[(3.0, -6.0), (8.0, 0.0), (3.0, 6.0)], 1.6, teal);
    p.line(&[(8.0, 0.0), (13.0, 0.0)], 1.6, teal);
}

/// VCA: a dark purple tile with three faders at different heights.
pub(super) fn vca<I: Ink>(p: &mut Pen<I>) {
    p.rect(
        -16.0,
        -12.0,
        16.0,
        12.0,
        rgb(0x4a, 0x38, 0x66),
        rgb(0x32, 0x24, 0x48),
    );
    let ink = rgb(0xc2, 0x9a, 0xf0);
    for (x, knob) in [(-8.0, -3.0), (0.0, 4.0), (8.0, -6.0)] {
        p.line(&[(x, -9.0), (x, 9.0)], 1.2, rgb(0x7a, 0x62, 0xa0));
        p.rect(
            x - 3.5,
            knob - 2.0,
            x + 3.5,
            knob + 2.0,
            ink,
            rgb(0x9c, 0x78, 0xd0),
        );
    }
}

/// External MIDI: a dark orange tile with a five-pin DIN socket.
pub(super) fn external_midi<I: Ink>(p: &mut Pen<I>) {
    p.rect(
        -16.0,
        -12.0,
        16.0,
        12.0,
        rgb(0x66, 0x40, 0x22),
        rgb(0x48, 0x2c, 0x14),
    );
    let ink = rgb(0xf0, 0xa8, 0x5c);
    let ring: Vec<(f32, f32)> = (0..=24)
        .map(|k| {
            let a = k as f32 / 24.0 * std::f32::consts::TAU;
            (9.0 * a.cos(), 9.0 * a.sin())
        })
        .collect();
    p.line(&ring, 1.4, ink);
    // Five pins on the upper half of the socket.
    for k in 0..5 {
        let a = std::f32::consts::PI * (1.0 + k as f32 / 4.0);
        let (x, y) = (5.2 * a.cos(), 5.2 * a.sin() + 1.5);
        p.rect(x - 0.9, y - 0.9, x + 0.9, y + 0.9, ink, ink);
    }
    p.line(&[(-3.0, 7.0), (3.0, 7.0)], 1.4, ink);
}

/// Folder: a grey-blue folder with a tab.
pub(super) fn folder<I: Ink>(p: &mut Pen<I>) {
    // Purple, as the parent of a track stack is drawn in Logic.
    p.poly(
        &[
            (-15.0, -5.0),
            (-15.0, -11.0),
            (-5.0, -11.0),
            (-2.0, -7.0),
            (15.0, -7.0),
            (15.0, -5.0),
        ],
        rgb(0xb3, 0x9d, 0xdb),
        rgb(0x8f, 0x78, 0xb8),
    );
    p.rect(
        -15.0,
        -6.0,
        15.0,
        11.0,
        rgb(0xcf, 0xc0, 0xe8),
        rgb(0x7e, 0x66, 0xa6),
    );
}

pub(super) fn waveform<I: Ink>(p: &mut Pen<I>) {
    let blue = rgb(0x3a, 0x80, 0xf2);
    let heights = [
        2.0f32, 4.0, 3.0, 8.0, 5.0, 13.0, 7.0, 16.0, 10.0, 6.0, 12.0, 4.0, 9.0, 3.0, 5.0, 2.0,
    ];
    for (i, h) in heights.iter().enumerate() {
        let x = -15.0 + i as f32 * 2.0;
        p.line(
            &[(x, -h), (x, *h)],
            1.4,
            mix(blue, rgb(0x8c, 0xbc, 0xff), (1.0 - h / 16.0) * 0.6),
        );
    }
    p.line(&[(-17.0, 0.0), (17.0, 0.0)], 0.8, blue);
}

pub(super) fn drummer_tile<I: Ink>(p: &mut Pen<I>) {
    let yellow = rgb(0xec, 0xb8, 0x24);
    p.tile((28.0, 28.0), 5.0, rgb(0x2a, 0x26, 0x1c));
    p.frame((28.0, 28.0), 5.0, 2.2, yellow);
    // Drummer's beat lane: hits of different heights on a centre line.
    p.line(&[(-10.0, 0.0), (10.0, 0.0)], 1.0, yellow);
    for (x, h) in [
        (-8.0f32, 3.0f32),
        (-5.0, 6.5),
        (-2.5, 2.5),
        (0.5, 8.0),
        (3.0, 3.0),
        (5.5, 6.0),
        (8.0, 2.5),
    ] {
        p.line(&[(x, -h), (x, h)], 1.6, yellow);
    }
}

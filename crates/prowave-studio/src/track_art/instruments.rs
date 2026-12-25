//! The shaded instrument drawings.

use super::{rgb, rot, Ink, Pen, WHITE};

pub(super) fn drum_kit<I: Ink>(p: &mut Pen<I>) {
    let chrome = rgb(0x9a, 0x9a, 0x9e);
    // Cymbal stands, then cymbals (gold, seen slightly from above).
    p.line(&[(-12.0, -9.0), (-12.0, 9.0), (-15.0, 13.0)], 0.9, chrome);
    p.line(&[(12.5, -11.0), (12.5, 8.0), (15.5, 13.0)], 0.9, chrome);
    p.ellipse(
        -12.0,
        -9.5,
        7.5,
        1.9,
        rgb(0xff, 0xe2, 0x8a),
        rgb(0xb8, 0x8a, 0x26),
    );
    p.ellipse(
        12.5,
        -11.5,
        6.5,
        1.7,
        rgb(0xff, 0xe2, 0x8a),
        rgb(0xb8, 0x8a, 0x26),
    );
    // Rack toms.
    for x in [-4.5f32, 4.5] {
        p.rect_h(
            x - 4.0,
            -6.5,
            x + 4.0,
            -1.5,
            rgb(0x8a, 0x8a, 0x8e),
            rgb(0xf4, 0xf4, 0xf4),
            rgb(0x9e, 0x9e, 0xa2),
        );
        p.ellipse(x, -6.5, 4.0, 1.4, WHITE, rgb(0xcf, 0xcf, 0xd2));
        p.ellipse_stroke(x, -6.5, 4.0, 1.4, 0.6, rgb(0x55, 0x55, 0x58));
    }
    // Bass drum (front head facing us).
    p.ellipse(0.0, 5.5, 9.0, 8.5, WHITE, rgb(0xc4, 0xc4, 0xc8));
    p.ellipse_stroke(0.0, 5.5, 9.0, 8.5, 1.8, rgb(0x2c, 0x2c, 0x30));
    p.ellipse(
        0.0,
        5.5,
        3.2,
        3.0,
        rgb(0x55, 0x55, 0x5a),
        rgb(0x22, 0x22, 0x26),
    );
    // Snare (left) and floor tom (right), chrome shells.
    p.rect_h(
        -17.0,
        6.0,
        -9.5,
        10.5,
        rgb(0x7c, 0x7c, 0x80),
        rgb(0xf0, 0xf0, 0xf0),
        rgb(0x8c, 0x8c, 0x90),
    );
    p.ellipse(-13.25, 6.0, 3.75, 1.3, WHITE, rgb(0xd4, 0xd4, 0xd8));
    p.rect_h(
        9.5,
        3.5,
        17.0,
        11.5,
        rgb(0x7c, 0x7c, 0x80),
        rgb(0xf0, 0xf0, 0xf0),
        rgb(0x8c, 0x8c, 0x90),
    );
    p.ellipse(13.25, 3.5, 3.75, 1.3, WHITE, rgb(0xd4, 0xd4, 0xd8));
    p.line(&[(-15.5, 10.5), (-16.5, 14.0)], 0.9, chrome);
    p.line(&[(-11.0, 10.5), (-10.0, 14.0)], 0.9, chrome);
}

pub(super) fn piano<I: Ink>(p: &mut Pen<I>) {
    // Black digital/upright piano seen slightly from the left.
    p.rect(
        -15.0,
        -10.0,
        15.0,
        3.0,
        rgb(0x55, 0x55, 0x58),
        rgb(0x16, 0x16, 0x18),
    );
    p.rect(
        -15.0,
        -11.5,
        15.0,
        -10.0,
        rgb(0x7a, 0x7a, 0x7e),
        rgb(0x44, 0x44, 0x48),
    );
    // Keyboard.
    p.rect(-14.0, 0.0, 14.0, 4.5, WHITE, rgb(0xd8, 0xd8, 0xd8));
    for i in 0..15 {
        let x = -14.0 + i as f32 * 1.87;
        p.line(&[(x, 0.0), (x, 4.5)], 0.4, rgb(0x90, 0x90, 0x90));
    }
    for i in [1, 2, 4, 5, 6, 8, 9, 11, 12, 13] {
        let x = -14.0 + i as f32 * 1.87 - 0.55;
        p.rect(
            x,
            0.0,
            x + 1.1,
            2.7,
            rgb(0x30, 0x30, 0x30),
            rgb(0x05, 0x05, 0x05),
        );
    }
    p.rect(
        -15.0,
        4.5,
        15.0,
        6.5,
        rgb(0x2c, 0x2c, 0x2e),
        rgb(0x10, 0x10, 0x12),
    );
    // Legs and pedals.
    p.rect(
        -14.5,
        6.5,
        -12.5,
        14.0,
        rgb(0x3a, 0x3a, 0x3c),
        rgb(0x12, 0x12, 0x14),
    );
    p.rect(
        12.5,
        6.5,
        14.5,
        14.0,
        rgb(0x3a, 0x3a, 0x3c),
        rgb(0x12, 0x12, 0x14),
    );
    p.line(&[(-1.5, 13.5), (1.5, 13.5)], 1.0, rgb(0xc8, 0xa8, 0x50));
}

pub(super) fn wood_keys<I: Ink>(p: &mut Pen<I>) {
    // Vintage keys in a wooden cabinet (organ / electric piano).
    let (wood_hi, wood_lo) = (rgb(0xc4, 0x86, 0x4a), rgb(0x6a, 0x3c, 0x1c));
    p.poly(
        &[(-15.0, -9.0), (15.0, -9.0), (16.0, -6.0), (-16.0, -6.0)],
        rgb(0xd8, 0x9c, 0x5c),
        rgb(0xa4, 0x6a, 0x34),
    );
    p.rect(-16.0, -6.0, 16.0, 8.0, wood_hi, wood_lo);
    // Grain.
    for y in [-3.0f32, 4.5] {
        p.line(&[(-14.0, y), (14.0, y + 0.4)], 0.4, rgb(0x8a, 0x52, 0x26));
    }
    p.rect(-13.5, -2.0, 13.5, 2.5, WHITE, rgb(0xdc, 0xdc, 0xd8));
    for i in 0..14 {
        let x = -13.5 + i as f32 * 1.93;
        p.line(&[(x, -2.0), (x, 2.5)], 0.4, rgb(0x96, 0x96, 0x90));
    }
    for i in [1, 2, 4, 5, 6, 8, 9, 11, 12, 13] {
        let x = -13.5 + i as f32 * 1.93 - 0.55;
        p.rect(
            x,
            -2.0,
            x + 1.1,
            0.6,
            rgb(0x2a, 0x2a, 0x2a),
            rgb(0x08, 0x08, 0x08),
        );
    }
    p.rect(-14.5, 8.0, -12.0, 14.0, wood_lo, rgb(0x3e, 0x22, 0x10));
    p.rect(12.0, 8.0, 14.5, 14.0, wood_lo, rgb(0x3e, 0x22, 0x10));
}

pub(super) fn synth<I: Ink>(p: &mut Pen<I>) {
    // Chrome X stand.
    let chrome_a = rgb(0xe8, 0xe8, 0xec);
    p.line(&[(-10.0, 2.0), (10.0, 14.0)], 1.6, chrome_a);
    p.line(&[(10.0, 2.0), (-10.0, 14.0)], 1.6, rgb(0xb4, 0xb4, 0xb8));
    p.line(&[(-12.0, 14.0), (-8.0, 14.0)], 1.4, rgb(0x60, 0x60, 0x64));
    p.line(&[(8.0, 14.0), (12.0, 14.0)], 1.4, rgb(0x60, 0x60, 0x64));
    // Red body in slight perspective.
    p.poly(
        &[(-15.0, -7.0), (15.0, -7.0), (17.0, 2.5), (-17.0, 2.5)],
        rgb(0xf0, 0x55, 0x48),
        rgb(0x9a, 0x1e, 0x18),
    );
    p.rect(
        -14.0,
        -6.0,
        14.0,
        -4.2,
        rgb(0x3a, 0x12, 0x10),
        rgb(0x22, 0x0a, 0x08),
    );
    for i in 0..6 {
        p.ellipse(
            -12.0 + i as f32 * 2.2,
            -5.1,
            0.6,
            0.6,
            WHITE,
            rgb(0xb0, 0xb0, 0xb0),
        );
    }
    // Keybed.
    p.poly(
        &[(-14.5, -3.0), (14.5, -3.0), (15.6, 1.8), (-15.6, 1.8)],
        WHITE,
        rgb(0xd6, 0xd6, 0xd6),
    );
    for i in 0..16 {
        let t = i as f32 / 16.0;
        let (xt, xb) = (-14.5 + 29.0 * t, -15.6 + 31.2 * t);
        p.line(&[(xt, -3.0), (xb, 1.8)], 0.35, rgb(0x90, 0x90, 0x90));
    }
    for i in [1, 2, 4, 5, 6, 8, 9, 11, 12, 13, 15] {
        let t = i as f32 / 16.0;
        let x = -14.5 + 29.0 * t;
        p.poly(
            &[
                (x - 0.55, -3.0),
                (x + 0.55, -3.0),
                (x + 0.6, -0.4),
                (x - 0.6, -0.4),
            ],
            rgb(0x2c, 0x2c, 0x2c),
            rgb(0x06, 0x06, 0x06),
        );
    }
}

pub(super) fn guitar<I: Ink>(p: &mut Pen<I>, bass: bool) {
    let pivot = (-5.0, 7.0);
    let k = 0.82;
    let (body_hi, body_lo) = if bass {
        (rgb(0xf0, 0xa0, 0x3c), rgb(0x7a, 0x2c, 0x0c))
    } else {
        (rgb(0xff, 0xd6, 0x4a), rgb(0xd4, 0x8a, 0x18))
    };
    let neck_len = if bass { 27.0 } else { 22.0 };
    let r = |pts: &[(f32, f32)]| rot(pts, pivot, 40.0, k);
    // Neck + headstock (behind the body).
    p.poly(
        &r(&[
            (-1.4, -3.0),
            (1.4, -3.0),
            (1.3, -neck_len),
            (-1.3, -neck_len),
        ]),
        rgb(0xf0, 0xc8, 0x82),
        rgb(0xc8, 0x94, 0x50),
    );
    for i in 1..9 {
        let y = -3.0 - i as f32 * (neck_len - 3.0) / 9.0;
        p.line(&r(&[(-1.3, y), (1.3, y)]), 0.35, rgb(0x9a, 0x9a, 0x9a));
    }
    p.poly(
        &r(&[
            (-1.6, -neck_len),
            (2.6, -neck_len - 1.0),
            (2.2, -neck_len - 6.0),
            (-0.8, -neck_len - 5.0),
        ]),
        rgb(0xf0, 0xc8, 0x82),
        rgb(0xb8, 0x84, 0x44),
    );
    // Body.
    let body = [
        (-7.0, 2.0),
        (-6.5, -3.0),
        (-5.0, -6.0),
        (-3.2, -5.2),
        (-2.0, -3.0),
        (2.0, -3.0),
        (3.5, -7.5),
        (5.2, -6.2),
        (6.2, -2.0),
        (7.2, 3.0),
        (6.2, 6.5),
        (3.0, 8.5),
        (-3.0, 8.5),
        (-6.3, 6.3),
    ];
    p.poly(&r(&body), body_hi, body_lo);
    // Pickguard, pickups, bridge.
    let guard_col = if bass {
        rgb(0x20, 0x20, 0x20)
    } else {
        rgb(0xf6, 0xf2, 0xe8)
    };
    p.poly(
        &r(&[
            (-4.8, 0.5),
            (-3.0, -3.0),
            (2.4, -3.0),
            (3.5, 1.0),
            (2.4, 5.5),
            (-3.2, 6.2),
        ]),
        guard_col,
        guard_col,
    );
    let pickups: &[f32] = if bass { &[0.5, 3.5] } else { &[-1.5, 1.0, 3.5] };
    for y in pickups {
        p.poly(
            &r(&[(-1.8, *y), (1.8, *y), (1.8, y + 0.9), (-1.8, y + 0.9)]),
            rgb(0x1a, 0x1a, 0x1a),
            rgb(0x40, 0x40, 0x40),
        );
    }
    p.poly(
        &r(&[(-1.7, 5.6), (1.7, 5.6), (1.7, 6.6), (-1.7, 6.6)]),
        rgb(0xd8, 0xd8, 0xdc),
        rgb(0x8a, 0x8a, 0x8e),
    );
    // Strings.
    for x in [-0.8f32, -0.3, 0.3, 0.8] {
        p.line(&r(&[(x, 6.0), (x, -neck_len)]), 0.25, rgb(0xe8, 0xe8, 0xe8));
    }
}

pub(super) fn mic<I: Ink>(p: &mut Pen<I>) {
    // Large-diaphragm condenser on a stand.
    p.line(&[(0.0, 8.0), (0.0, 14.0)], 1.6, rgb(0x8c, 0x8c, 0x90));
    p.ellipse(
        0.0,
        15.0,
        6.0,
        1.2,
        rgb(0x9a, 0x9a, 0x9e),
        rgb(0x4a, 0x4a, 0x4e),
    );
    // Body.
    p.rect_h(
        -3.8,
        1.0,
        3.8,
        9.0,
        rgb(0x70, 0x70, 0x74),
        rgb(0xe6, 0xe6, 0xea),
        rgb(0x80, 0x80, 0x84),
    );
    // Grille capsule (rounded top).
    p.rect_h(
        -5.0,
        -10.0,
        5.0,
        1.5,
        rgb(0x8a, 0x8a, 0x8e),
        rgb(0xf6, 0xf6, 0xf8),
        rgb(0x96, 0x96, 0x9a),
    );
    p.ellipse(
        0.0,
        -10.0,
        5.0,
        4.5,
        rgb(0xff, 0xff, 0xff),
        rgb(0x9a, 0x9a, 0x9e),
    );
    for i in 0..6 {
        let y = -11.0 + i as f32 * 2.2;
        p.line(&[(-4.6, y), (4.6, y)], 0.45, rgb(0x6a, 0x6a, 0x6e));
    }
    p.rect_h(
        -5.2,
        1.0,
        5.2,
        2.6,
        rgb(0x5a, 0x5a, 0x5e),
        rgb(0xc8, 0xc8, 0xcc),
        rgb(0x60, 0x60, 0x64),
    );
}

pub(super) fn violin<I: Ink>(p: &mut Pen<I>) {
    let pivot = (-2.0, 5.0);
    let r = |pts: &[(f32, f32)]| rot(pts, pivot, 25.0, 0.85);
    let (hi, lo) = (rgb(0xd8, 0x7a, 0x2c), rgb(0x6a, 0x26, 0x08));
    p.poly(
        &r(&[(-1.0, -5.0), (1.0, -5.0), (0.9, -19.0), (-0.9, -19.0)]),
        rgb(0x2a, 0x1a, 0x10),
        rgb(0x10, 0x08, 0x04),
    );
    p.poly(
        &r(&[
            (-1.2, -19.0),
            (1.2, -19.0),
            (1.6, -22.0),
            (0.0, -23.5),
            (-1.6, -22.0),
        ]),
        hi,
        lo,
    );
    // Upper bout, waist, lower bout.
    p.poly(
        &r(&[
            (-5.0, -6.0),
            (-3.0, -8.5),
            (3.0, -8.5),
            (5.0, -6.0),
            (4.5, -2.5),
            (2.5, -0.5),
            (-2.5, -0.5),
            (-4.5, -2.5),
        ]),
        hi,
        lo,
    );
    p.poly(
        &r(&[
            (-6.5, 2.5),
            (-4.5, -0.8),
            (4.5, -0.8),
            (6.5, 2.5),
            (6.0, 7.0),
            (3.0, 9.5),
            (-3.0, 9.5),
            (-6.0, 7.0),
        ]),
        hi,
        lo,
    );
    p.line(&r(&[(-2.2, 0.5), (-2.0, 4.5)]), 0.6, rgb(0x20, 0x10, 0x08));
    p.line(&r(&[(2.2, 0.5), (2.0, 4.5)]), 0.6, rgb(0x20, 0x10, 0x08));
    p.poly(
        &r(&[(-1.6, 5.5), (1.6, 5.5), (1.6, 6.3), (-1.6, 6.3)]),
        rgb(0xe0, 0xc8, 0x90),
        rgb(0xa0, 0x80, 0x50),
    );
    for x in [-0.6f32, -0.2, 0.2, 0.6] {
        p.line(&r(&[(x, 8.0), (x, -19.0)]), 0.25, rgb(0xe0, 0xe0, 0xe0));
    }
}

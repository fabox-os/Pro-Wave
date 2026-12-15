//! Painted controls shared by the mixer and the piano roll. They only draw; the owning view
//! decides what a click or a drag does, so the same widgets serve both panels.

use gpui::{
    canvas, div, linear_color_stop, linear_gradient, point, px, quad, rgb, size, Background,
    BorderStyle, Bounds, Canvas, Div, ParentElement, PathBuilder, Pixels, Styled,
};

use crate::fader_law::{db_to_frac, meter_frac, FADER_MARKS, METER_MARKS};
use crate::theme::*;

pub const CAP_H: f32 = 24.0;

fn f(p: Pixels) -> f32 {
    f32::from(p)
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
    Bounds {
        origin: point(px(x), px(y)),
        size: size(px(w), px(h)),
    }
}

/// Small labelled toggle (M, S, R, I).
pub fn pill(label: &'static str, on: bool, on_color: u32) -> Div {
    let text = if on && on_color == SOLO_ON {
        0x000000
    } else {
        TEXT
    };
    div()
        .h(px(15.))
        .min_w(px(22.))
        .px(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .border_1()
        .border_color(rgb(0x45_4545))
        .bg(shaded(if on { on_color } else { SLOT }))
        .text_color(rgb(text))
        .text_size(px(10.5))
        .child(label)
}

/// Rotary knob: dark ring with a sweep arc, grey body, green tick. `value` 0..1, 0.5 is up.
pub fn knob(value: f32, diameter: f32, bipolar: bool, arc: u32) -> Canvas<()> {
    let v = value.clamp(0.0, 1.0);
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let r = f(b.size.width) / 2.0;
            let c = b.center();
            let at = |theta: f32, len: f32| {
                point(c.x + px(theta.sin() * len), c.y - px(theta.cos() * len))
            };
            let sweep = 135f32.to_radians();
            let theta = (v - 0.5) * 2.0 * sweep;
            let (from, to) = if bipolar {
                (0.0, theta)
            } else {
                (-sweep, theta)
            };
            let mut ring = PathBuilder::stroke(px(2.2));
            let (lo, hi) = (from.min(to), from.max(to));
            let steps = 24;
            for i in 0..=steps {
                let t = lo + (hi - lo) * i as f32 / steps as f32;
                let p = at(t, r - 1.1);
                if i == 0 {
                    ring.move_to(p)
                } else {
                    ring.line_to(p)
                }
            }
            window.paint_quad(quad(
                rect(f(b.origin.x), f(b.origin.y), 2.0 * r, 2.0 * r),
                px(r),
                rgb(0x3c_3c3c),
                px(0.),
                rgb(0x3c_3c3c),
                BorderStyle::Solid,
            ));
            if let Ok(path) = ring.build() {
                window.paint_path(path, rgb(arc));
            }
            let inner = r - 3.2;
            window.paint_quad(quad(
                rect(
                    f(c.x) - inner,
                    f(c.y) - inner + 1.6,
                    2.0 * inner,
                    2.0 * inner,
                ),
                px(inner),
                gpui::rgba(0x0000_0080),
                px(0.),
                rgb(0x000000),
                BorderStyle::Solid,
            ));
            window.paint_quad(quad(
                rect(f(c.x) - inner, f(c.y) - inner, 2.0 * inner, 2.0 * inner),
                px(inner),
                linear_gradient(
                    180.0,
                    linear_color_stop(rgb(0xa6_a6a6), 0.0),
                    linear_color_stop(rgb(0x46_4646), 1.0),
                ),
                px(1.),
                rgb(0x22_2222),
                BorderStyle::Solid,
            ));
            window.paint_quad(quad(
                rect(
                    f(c.x) - inner * 0.62,
                    f(c.y) - inner * 0.9,
                    inner * 1.24,
                    inner * 0.7,
                ),
                px(inner * 0.5),
                gpui::rgba(0xffff_ff38),
                px(0.),
                rgb(0x000000),
                BorderStyle::Solid,
            ));
            let mut tick = PathBuilder::stroke(px(1.6));
            tick.move_to(at(theta, inner * 0.35));
            tick.line_to(at(theta, inner * 0.98));
            if let Ok(path) = tick.build() {
                window.paint_path(path, rgb(READ_GREEN));
            }
        },
    )
    .size(px(diameter))
}

/// Vertical fader: groove, ticks on both sides and a glossy cap placed with the Logic law.
pub fn fader(db: f32, height: f32) -> Canvas<()> {
    let frac = db_to_frac(db);
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (x, y, w, h) = (
                f(b.origin.x),
                f(b.origin.y),
                f(b.size.width),
                f(b.size.height),
            );
            let span = h - CAP_H;
            let cx = x + w / 2.0;
            window.paint_quad(quad(
                rect(cx - 1.5, y + 2.0, 3.0, h - 4.0),
                px(1.5),
                rgb(0x30_3030),
                px(0.),
                rgb(0x30_3030),
                BorderStyle::Solid,
            ));
            let mut minor = 6.0f32;
            while minor > -60.0 {
                let ty = y + CAP_H / 2.0 + (1.0 - db_to_frac(minor)) * span;
                window.paint_quad(gpui::fill(rect(cx - 8.0, ty, 3.0, 1.0), rgb(0x3a_3a3a)));
                minor -= if minor > -10.0 { 1.0 } else { 5.0 };
            }
            for (db, top) in FADER_MARKS {
                let ty = y + CAP_H / 2.0 + top * span;
                let len = if db == 0.0 { 9.0 } else { 4.0 };
                let col = if db == 0.0 { 0xf0_f0f0 } else { 0x2e_2e2e };
                window.paint_quad(gpui::fill(rect(cx - 5.0 - len, ty, len, 1.0), rgb(col)));
                window.paint_quad(gpui::fill(rect(cx + 5.0, ty, 4.0, 1.0), rgb(0x2e_2e2e)));
            }
            let top = y + (1.0 - frac) * span;
            window.paint_quad(quad(
                rect(cx - 9.0, top + 2.5, 18.0, CAP_H),
                px(3.),
                gpui::rgba(0x0000_0099),
                px(0.),
                rgb(0x000000),
                BorderStyle::Solid,
            ));
            window.paint_quad(quad(
                rect(cx - 9.0, top, 18.0, CAP_H),
                px(2.),
                linear_gradient(
                    180.0,
                    linear_color_stop(rgb(0xf6_f6f6), 0.0),
                    linear_color_stop(rgb(0xb0_b0b0), 1.0),
                ),
                px(1.),
                rgb(0x22_2222),
                BorderStyle::Solid,
            ));
            window.paint_quad(quad(
                rect(cx - 8.0, top + CAP_H / 2.0, 16.0, CAP_H / 2.0 - 1.0),
                px(1.),
                linear_gradient(
                    180.0,
                    linear_color_stop(rgb(0x96_9696), 0.0),
                    linear_color_stop(rgb(0x58_5858), 1.0),
                ),
                px(0.),
                rgb(0x000000),
                BorderStyle::Solid,
            ));
            for k in [-9.0f32, -6.0, 6.0, 9.0] {
                window.paint_quad(gpui::fill(
                    rect(cx - 7.0, top + CAP_H / 2.0 + k, 14.0, 1.0),
                    rgb(0x7a_7a7a),
                ));
            }
            window.paint_quad(gpui::fill(
                rect(cx - 8.0, top + CAP_H / 2.0 - 0.5, 16.0, 1.0),
                rgb(0x3a_3a3a),
            ));
            window.paint_quad(gpui::fill(
                rect(cx - 8.0, top + CAP_H / 2.0 + 1.0, 16.0, 1.0),
                rgb(0xf2_f2f2),
            ));
        },
    )
    .w(px(26.))
    .h(px(height))
}

/// Meter dark-green well with lit 2 px cells, green to yellow to red.
pub fn meter(level_db: f32, peak_db: f32, height: f32) -> Canvas<()> {
    let lit = meter_frac(level_db);
    let peak = meter_frac(peak_db);
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (x, y, w, h) = (
                f(b.origin.x),
                f(b.origin.y),
                f(b.size.width),
                f(b.size.height),
            );
            window.paint_quad(gpui::fill(b, rgb(METER_BG)));
            let cells = (h / 3.0) as usize;
            for i in 0..cells {
                let frac = (i as f32 + 0.5) / cells as f32;
                if frac > lit {
                    continue;
                }
                let cy = y + h - (i as f32 + 1.0) * 3.0;
                let color = if frac > 0.97 {
                    0xe8_3a2c
                } else if frac > 0.86 {
                    0xe6_c82a
                } else {
                    0x4c_d04c
                };
                window.paint_quad(gpui::fill(rect(x + 1.0, cy, w - 2.0, 2.0), rgb(color)));
            }
            if peak > 0.02 {
                let py = y + (1.0 - peak) * (h - 2.0);
                window.paint_quad(gpui::fill(rect(x + 1.0, py, w - 2.0, 1.5), rgb(0xe6_c82a)));
            }
        },
    )
    .w(px(9.))
    .h(px(height))
}

/// The dB numbers between the fader and the meter, at the positions measured on the capture.
pub fn meter_scale(height: f32) -> Div {
    let mut col = div().relative().w(px(14.)).h(px(height));
    for (db, top) in METER_MARKS {
        col = col.child(
            div()
                .absolute()
                .right(px(1.))
                .top(px(top * (height - 8.0)))
                .text_size(px(7.))
                .text_color(rgb(0xc4_c4c4))
                .child(format!("{db}")),
        );
    }
    col
}

/// Two overlapping rings: Logic's channel-mode (stereo link) button glyph.
pub fn link_icon() -> Div {
    let ring = || {
        div()
            .size(px(9.))
            .rounded_full()
            .border_1()
            .border_color(rgb(0xd0_d0d0))
    };
    div()
        .flex()
        .items_center()
        .child(ring())
        .child(ring().ml(px(-4.)))
}

/// Track icon tile: waveform bars for audio, a keyboard for instruments.
pub fn track_icon(audio: bool, color: u32) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (x, y, w, h) = (
                f(b.origin.x),
                f(b.origin.y),
                f(b.size.width),
                f(b.size.height),
            );
            window.paint_quad(quad(
                b,
                px(4.),
                rgb(color),
                px(0.),
                rgb(color),
                BorderStyle::Solid,
            ));
            let ink = rgb(0xff_ffff);
            if audio {
                let bars = [0.3, 0.6, 0.95, 0.5, 0.85, 0.4, 0.25];
                let step = ((w - 10.0) / bars.len() as f32).min(3.4);
                let bar_w = (step * 0.42).max(1.0);
                let span = step * (bars.len() - 1) as f32 + bar_w;
                let left = x + (w - span) / 2.0;
                for (i, v) in bars.iter().enumerate() {
                    let bh = (h - 8.0) * v;
                    window.paint_quad(gpui::fill(
                        rect(left + i as f32 * step, y + (h - bh) / 2.0, bar_w, bh),
                        ink,
                    ));
                }
            } else {
                window.paint_quad(quad(
                    rect(x + 6.0, y + 6.0, w - 12.0, h - 12.0),
                    px(1.),
                    rgb(color),
                    px(1.),
                    ink,
                    BorderStyle::Solid,
                ));
                for i in 1..5 {
                    window.paint_quad(gpui::fill(
                        rect(
                            x + 6.0 + i as f32 * (w - 12.0) / 5.0,
                            y + 6.0,
                            1.0,
                            h - 12.0,
                        ),
                        ink,
                    ));
                }
            }
        },
    )
    .w(px(30.))
    .h(px(22.))
}

fn scale(color: u32, k: f32) -> u32 {
    let c = |shift: u32| ((((color >> shift) & 0xff) as f32 * k).min(255.0)) as u32;
    (c(16) << 16) | (c(8) << 8) | c(0)
}

/// Vertical gradient, lighter at the top: the "fake 3D" fill of Logic's buttons and slots.
pub fn shaded(color: u32) -> Background {
    linear_gradient(
        180.0,
        linear_color_stop(rgb(scale(color, 1.16)), 0.0),
        linear_color_stop(rgb(scale(color, 0.86)), 1.0),
    )
}

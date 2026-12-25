//! Window > Tidegauge: how loud the mix is, with its bars and goniometer.

use gpui::{canvas, div, App, Bounds, Div, ParentElement, Pixels, Rgba, Styled, Window};
use prowave_engine::tidegauge::{Reading, FLOOR};
use prowave_studio::tidegauge_ui::{
    bar_fraction, k_bands, k_fraction, k_zone, level_text, scope_point, Zone, CEILING, K_SCALES,
    TARGETS,
};
use prowave_ui_kit::{dp, hex};

use super::{button, column, line, radio, weak};
use crate::shell::canvas::{Area, Canvas, WHITE};
use crate::shell::choices::say;
use crate::shell::{Look, Shell};

const BAR_W: f32 = 416.0;
const BAR_H: f32 = 16.0;
const SCOPE: f32 = 160.0;
const K_W: f32 = 44.0;
const CORRELATION: (f32, f32) = (150.0, 12.0);

/// The window's own colours, those of the egui app.
struct Ink {
    well: Rgba,
    edge: Rgba,
    water: Rgba,
    soft: Rgba,
    amber: Rgba,
    red: Rgba,
    green: Rgba,
}

fn ink() -> Ink {
    Ink {
        well: hex(0x080b10),
        edge: hex(0x2a313d),
        water: hex(0x22d3ee),
        soft: hex(0x9aa3b2),
        amber: hex(0xf5b042),
        red: hex(0xef4b4b),
        green: hex(0x4ade80),
    }
}

impl Ink {
    fn zone(&self, zone: Zone) -> Rgba {
        match zone {
            Zone::Under => self.green,
            Zone::Over => self.amber,
            Zone::Hot => self.red,
        }
    }
}

/// A canvas `size` points big, painted by `paint`.
fn drawing((w, h): (f32, f32), paint: impl Fn(&mut Canvas) + 'static) -> impl gpui::IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
            paint(&mut Canvas::new(window, cx, bounds.origin));
        },
    )
    .w(dp(w))
    .h(dp(h))
    .flex_shrink_0()
}

/// A small caption over a big figure with its unit.
fn readout(caption: &str, value: String, unit: &'static str, colour: Rgba) -> Div {
    let soft = ink().soft;
    div()
        .flex()
        .flex_col()
        .w(dp(132.0))
        .child(
            div()
                .text_size(dp(10.5))
                .text_color(soft)
                .child(say(caption)),
        )
        .child(
            div()
                .flex()
                .items_end()
                .gap(dp(4.0))
                .child(div().text_size(dp(22.0)).text_color(colour).child(value))
                .child(div().text_size(dp(10.5)).text_color(soft).child(unit)),
        )
}

/// The momentary loudness as a bar, the short-term one as a line over it, and the targets.
fn level_bar(r: Reading) -> impl gpui::IntoElement {
    drawing((BAR_W, BAR_H), move |c| {
        let ink = ink();
        let area = Area::new(0.0, 0.0, BAR_W, BAR_H);
        c.round(area, 3.0, ink.well);
        let at = |lufs: f32| BAR_W * bar_fraction(lufs);
        let colour = if r.momentary > TARGETS[1] {
            ink.amber
        } else {
            ink.water
        };
        c.round(Area::new(0.0, 0.0, at(r.momentary), BAR_H), 3.0, colour);
        for target in TARGETS {
            c.rect(Area::new(at(target), 0.0, 1.0, BAR_H), ink.soft);
        }
        if r.short_term > FLOOR {
            c.rect(Area::new(at(r.short_term) - 1.0, 0.0, 2.0, BAR_H), WHITE);
        }
        c.outline(area, 3.0, 1.0, ink.edge);
    })
}

/// Left and right on a K-System scale: the average level as a bar, the peak as a tick.
fn k_bars(r: Reading, scale: u32) -> impl gpui::IntoElement {
    drawing((K_W, SCOPE), move |c| {
        let ink = ink();
        let area = Area::new(0.0, 0.0, K_W, SCOPE);
        c.round(area, 4.0, ink.well);
        let y_of = |level: f32| SCOPE - SCOPE * k_fraction(level, scale);
        for (i, (rms, peak)) in r.rms.iter().zip(r.peak).enumerate() {
            let x = 5.0 + i as f32 * 18.0;
            if *rms > FLOOR {
                for (from, to, zone) in k_bands(scale) {
                    let hi = rms.min(to);
                    if hi > from {
                        let bar = Area::new(x, y_of(hi), 14.0, y_of(from) - y_of(hi));
                        c.rect(bar, ink.zone(zone));
                    }
                }
            }
            if peak > FLOOR {
                let tick = Area::new(x, y_of(peak) - 1.0, 14.0, 2.0);
                c.rect(tick, ink.zone(k_zone(peak, scale)));
            }
        }
        c.rect(Area::new(2.0, y_of(-(scale as f32)), K_W - 4.0, 1.0), WHITE);
        c.text(12.0, 8.0, 9.0, ink.soft, &format!("K-{scale}"));
        c.outline(area, 4.0, 1.0, ink.edge);
    })
}

/// -1 to +1, with the middle marked.
fn correlation(value: f32) -> impl gpui::IntoElement {
    let (w, h) = CORRELATION;
    drawing(CORRELATION, move |c| {
        let ink = ink();
        let area = Area::new(0.0, 0.0, w, h);
        c.round(area, 3.0, ink.well);
        c.rect(Area::new(w / 2.0, 0.0, 1.0, h), ink.edge);
        let x = w * (value.clamp(-1.0, 1.0) + 1.0) / 2.0;
        let colour = if value < 0.0 { ink.red } else { ink.water };
        c.rect(Area::new(x - 2.0, 0.0, 4.0, h), colour);
        c.outline(area, 3.0, 1.0, ink.edge);
    })
}

/// The last moments of the mix as dots: a vertical line is mono, a ball is wide.
fn goniometer(dots: Vec<[f32; 2]>) -> impl gpui::IntoElement {
    drawing((SCOPE, SCOPE), move |c| {
        let ink = ink();
        let area = Area::new(0.0, 0.0, SCOPE, SCOPE);
        c.round(area, 4.0, ink.well);
        let (middle, half) = (SCOPE / 2.0, SCOPE / 2.0 - 6.0);
        c.rect(Area::new(middle, 2.0, 1.0, SCOPE - 4.0), ink.edge);
        c.rect(Area::new(2.0, middle, SCOPE - 4.0, 1.0), ink.edge);
        c.text(middle - 3.0, 8.0, 9.0, ink.soft, "M");
        let dot = Rgba {
            a: 90.0 / 255.0,
            ..ink.water
        };
        for &[x, y] in &dots {
            let at = (middle + x * half - 1.0, middle - y * half - 1.0);
            c.rect(Area::new(at.0, at.1, 2.0, 2.0), dot);
        }
        c.outline(area, 4.0, 1.0, ink.edge);
    })
}

fn reset(look: &Look, id: &'static str, text: &str, peaks: bool) -> prowave_ui_kit::Button {
    button(look, id, text, true, move |shell: &mut Shell| {
        if let Some(l) = shell.session.ui.tidegauge.listening.as_mut() {
            if peaks {
                l.gauge.reset_peaks();
            } else {
                l.gauge.reset();
            }
        }
    })
}

pub(super) fn content(look: &Look) -> Div {
    let state = &look.view().tidegauge;
    let Some(l) = state.listening.as_ref() else {
        return column().child(weak(look, say("Nothing yet")));
    };
    let ink = ink();
    let r = l.gauge.reading();
    let level = |v: f32| level_text(Some(v));
    let over = r.true_peak > CEILING;
    let dots = l
        .gauge
        .scope()
        .map(|[a, b]| scope_point(a.clamp(-1.0, 1.0), b.clamp(-1.0, 1.0)))
        .collect();
    let choose = |scale: Option<u32>, name: String| {
        let id = gpui::SharedString::from(format!("tidegauge-{name}"));
        radio(look, id, name, state.k_scale == scale, move |shell| {
            shell.session.ui.tidegauge.k_scale = scale;
        })
    };
    let scales = line()
        .gap(dp(2.0))
        .child(choose(None, say("Off").to_string()))
        .children(K_SCALES.map(|n| choose(Some(n), format!("K-{n}"))));
    let side = div()
        .flex()
        .flex_col()
        .gap(dp(6.0))
        .child(weak(look, say("Correlation")))
        .child(correlation(r.correlation))
        .child(weak(look, say("K-Scale")))
        .child(scales)
        .child(reset(look, "tidegauge-reset", "Reset", false))
        .child(reset(look, "tidegauge-peaks", "Reset Peaks", true));
    column()
        .child(
            line()
                .child(readout("Momentary", level(r.momentary), "LUFS", ink.water))
                .child(readout(
                    "Short-term",
                    level(r.short_term),
                    "LUFS",
                    ink.water,
                ))
                .child(readout(
                    "Integrated",
                    level_text(r.integrated),
                    "LUFS",
                    WHITE,
                )),
        )
        .child(level_bar(r))
        .child(
            line()
                .child(readout(
                    "Loudness Range",
                    level_text(r.range),
                    "LU",
                    ink.soft,
                ))
                .child(readout(
                    "True Peak",
                    level(r.true_peak),
                    "dBTP",
                    if over { ink.red } else { ink.soft },
                ))
                .child(readout(
                    "Peak",
                    level(r.peak[0].max(r.peak[1])),
                    "dBFS",
                    ink.soft,
                )),
        )
        .child(
            line()
                .items_start()
                .child(goniometer(dots))
                .children(state.k_scale.map(|scale| k_bars(r, scale)))
                .child(side),
        )
}

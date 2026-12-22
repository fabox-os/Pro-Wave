//! The display of the Channel EQ's window: the analyzer, the response over 20 Hz to 20 kHz and
//! a node for each band that is on.

use crate::channel_eq_ui::{
    at, button, gradient, span, BAND_COLOURS, CYAN, EDGE, GRID, ICE, SOFT, TEXT, WELL,
};
use crate::fx_tap::Tap;
use crate::fxp_common::Ctl;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui,
};
use prowave_fx::channel_eq::{index, BandKind, BANDS, FREQ, GAIN, KINDS, ON, Q};
use prowave_fx::dsp::Fft;

const RATE: f32 = 48_000.0;
/// The graph's frame in design units.
const GRAPH: (f32, f32, f32, f32) = (57.0, 262.0, 1943.0, 704.0);
/// The gain at the top and bottom of the graph, in dB.
const GRAPH_DB: f32 = 24.0;
/// The level at the bottom of the analyzer, in dB under full scale.
const FLOOR_DB: f32 = -90.0;

/// What the analyzer shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Analyzer {
    #[default]
    Off,
    /// The sound coming into the EQ.
    Pre,
    /// The sound leaving it.
    Post,
}

/// Analyzer Off, Pre and Post, on the name row.
pub(crate) fn analyzer_buttons(ui: &mut Ui, o: Pos2, id: egui::Id, analyzer: &mut Analyzer) {
    let choices = [
        (Analyzer::Off, crate::i18n::tr("Off")),
        (Analyzer::Pre, "Pre"),
        (Analyzer::Post, "Post"),
    ];
    ui.painter().text(
        at(o, 1140.0, 150.0),
        Align2::RIGHT_CENTER,
        crate::i18n::tr("Analyzer"),
        FontId::proportional(15.0),
        SOFT,
    );
    for (i, (choice, label)) in choices.iter().enumerate() {
        let x = 1160.0 + i as f32 * 130.0;
        let r = span(o, x, 120.0, x + 120.0, 180.0);
        let response = ui.interact(r, id.with(("analyzer", i)), Sense::click());
        let on = *analyzer == *choice;
        button(
            ui.painter(),
            r,
            if on {
                Color32::from_rgb(0x1a, 0x5a, 0x70)
            } else {
                Color32::from_rgb(0x0e, 0x1b, 0x26)
            },
            if on || response.hovered() { CYAN } else { EDGE },
        );
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(14.0),
            TEXT,
        );
        if response.clicked() {
            *analyzer = *choice;
        }
    }
}

/// The level in dB of the sound at each of `n` points from 20 Hz to 20 kHz (equal steps of
/// pitch), from the last samples.
fn spectrum(samples: &[f32], rate: f32, n: usize) -> Vec<f32> {
    const SIZE: usize = 4_096;
    if samples.len() < SIZE || rate <= 0.0 {
        return vec![FLOOR_DB; n];
    }
    let fft = Fft::new(SIZE);
    let mut re: Vec<f32> = samples[samples.len() - SIZE..]
        .iter()
        .enumerate()
        .map(|(i, x)| x * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos()))
        .collect();
    let mut im = vec![0.0; SIZE];
    fft.process(&mut re, &mut im, false);
    let bin_of = |hz: f32| (hz * SIZE as f32 / rate) as usize;
    let step = 1000f32.powf(1.0 / (n.max(2) - 1) as f32);
    (0..n)
        .map(|k| {
            let hz = 20.0 * step.powi(k as i32);
            let lo = bin_of(hz / step.sqrt()).clamp(1, SIZE / 2 - 1);
            let hi = bin_of(hz * step.sqrt()).clamp(lo, SIZE / 2 - 1);
            let peak = (lo..=hi)
                .map(|b| re[b] * re[b] + im[b] * im[b])
                .fold(0.0, f32::max);
            // A full-scale sine reads 0 dB through a Hann window.
            let amplitude = peak.sqrt() * 4.0 / SIZE as f32;
            (20.0 * amplitude.max(1e-6).log10()).max(FLOOR_DB)
        })
        .collect()
}

/// Where a band's node sits: its frequency, and its gain (the pass filters sit on the zero).
fn node_of(ctl: &Ctl, band: usize) -> (f32, f32) {
    let hz = ctl.value(index(band, FREQ));
    let db = match KINDS[band] {
        BandKind::HighPass | BandKind::LowPass => 0.0,
        _ => ctl.value(index(band, GAIN)),
    };
    (hz, db)
}

fn x_of(rect: Rect, hz: f32) -> f32 {
    rect.left() + (hz / 20.0).log10() / 3.0 * rect.width()
}

fn y_of(rect: Rect, db: f32) -> f32 {
    rect.center().y - db.clamp(-GRAPH_DB, GRAPH_DB) / GRAPH_DB * rect.height() / 2.0
}

/// The analyzer, the response and a node for each band that is on; a node drags along for its
/// frequency and up and down for its gain, and the wheel turns its Q.
pub(crate) fn graph(
    ui: &mut Ui,
    o: Pos2,
    id: egui::Id,
    ctl: &mut Ctl,
    tap: &Tap,
    analyzer: Analyzer,
) {
    let rect = span(o, GRAPH.0, GRAPH.1, GRAPH.2, GRAPH.3);
    let params = ctl.insert.kind.clamp_params(ctl.insert.params);
    let shown: Vec<f32> = (0..ctl.insert.kind.params().len())
        .map(|i| ctl.value(i))
        .collect();
    {
        let g = ui.painter();
        gradient(
            g,
            rect,
            Color32::from_rgb(0x0b, 0x1c, 0x26),
            Color32::from_rgb(0x07, 0x14, 0x1c),
        );
        let g = g.with_clip_rect(rect);
        for hz in [
            50.0, 100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0,
        ] {
            let x = x_of(rect, hz);
            g.line_segment(
                [pos2(x, rect.top()), pos2(x, rect.bottom())],
                Stroke::new(1.0, GRID),
            );
        }
        for db in [-12.0, 0.0, 12.0] {
            let y = y_of(rect, db);
            g.line_segment(
                [pos2(rect.left(), y), pos2(rect.right(), y)],
                Stroke::new(1.0, GRID),
            );
        }
        if analyzer != Analyzer::Off {
            let source = if analyzer == Analyzer::Pre {
                tap.input()
            } else {
                tap.other()
            };
            let samples: Vec<f32> = source.iter().copied().collect();
            let levels = spectrum(&samples, tap.rate(), 240);
            let points: Vec<Pos2> = levels
                .iter()
                .enumerate()
                .map(|(i, db)| {
                    let x = rect.left() + rect.width() * i as f32 / 239.0;
                    let y = rect.bottom() - (db - FLOOR_DB) / -FLOOR_DB * rect.height();
                    pos2(x, y)
                })
                .collect();
            for p in &points {
                g.line_segment(
                    [pos2(p.x, rect.bottom()), *p],
                    Stroke::new(2.5, Color32::from_rgba_unmultiplied(0x4f, 0xd0, 0xf2, 40)),
                );
            }
            g.add(Shape::line(
                points,
                Stroke::new(1.0, Color32::from_rgb(0x2a, 0x90, 0xb0)),
            ));
        }
        let freqs: Vec<f32> = (0..=200)
            .map(|i| 20.0 * 1000f32.powf(i as f32 / 200.0))
            .collect();
        let pts: Vec<Pos2> = freqs
            .iter()
            .map(|f| {
                let db = prowave_fx::channel_eq::response_db(&shown, *f, RATE);
                pos2(x_of(rect, *f), y_of(rect, db))
            })
            .collect();
        for (w, a) in [(9.0, 22), (5.0, 50)] {
            g.add(Shape::line(
                pts.clone(),
                Stroke::new(w, Color32::from_rgba_unmultiplied(0x4f, 0xd0, 0xf2, a)),
            ));
        }
        g.add(Shape::line(
            pts,
            Stroke::new(2.6, Color32::from_rgb(0x6c, 0xd8, 0xf6)),
        ));
    }
    let lit: Vec<usize> = (0..BANDS)
        .filter(|b| ctl.value(index(*b, ON)) >= 0.5)
        .collect();
    for band in lit {
        let (hz, db) = node_of(ctl, band);
        let c = pos2(x_of(rect, hz), y_of(rect, db));
        let hit = Rect::from_center_size(c, vec2(26.0, 26.0));
        let r = ui.interact(hit, id.with(("node", band)), Sense::drag());
        let has_gain = !matches!(KINDS[band], BandKind::HighPass | BandKind::LowPass);
        let (fp, gp, qp) = (index(band, FREQ), index(band, GAIN), index(band, Q));
        if ctl.free(fp) {
            if let Some(p) = r.interact_pointer_pos().filter(|_| r.dragged()) {
                let hz = 20.0 * 10f32.powf((p.x - rect.left()) / rect.width() * 3.0);
                ctl.set(fp, hz, false);
                if has_gain && ctl.free(gp) {
                    let db = (rect.center().y - p.y) / (rect.height() / 2.0) * GRAPH_DB;
                    ctl.set(gp, db, false);
                }
            }
            if r.drag_stopped() {
                ctl.set(fp, params[fp], true);
                if has_gain {
                    ctl.set(gp, params[gp], true);
                }
            }
        }
        if r.hovered() && ctl.free(qp) {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel != 0.0 {
                let info = ctl.info(qp);
                let norm = info.to_norm(ctl.value(qp)) + wheel.signum() * 0.02;
                ctl.set(qp, info.from_norm(norm), true);
            }
        }
        let lit = r.hovered() || r.dragged();
        let g = ui.painter();
        g.circle_filled(c, 9.0, Color32::from_rgb(0x07, 0x18, 0x22));
        g.circle_stroke(
            c,
            9.0,
            Stroke::new(if lit { 3.0 } else { 2.0 }, BAND_COLOURS[band]),
        );
        g.text(
            c,
            Align2::CENTER_CENTER,
            format!("{}", band + 1),
            FontId::proportional(10.0),
            ICE,
        );
    }
    let g = ui.painter();
    for (x, align, label) in [
        (78.0, Align2::LEFT_CENTER, "20 Hz"),
        (1922.0, Align2::RIGHT_CENTER, "20 kHz"),
    ] {
        g.text(at(o, x, 290.0), align, label, FontId::monospace(13.0), SOFT);
    }
    g.text(
        at(o, 1922.0, 680.0),
        Align2::RIGHT_CENTER,
        "±24 dB",
        FontId::monospace(13.0),
        SOFT,
    );
    g.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.4, Color32::from_rgb(0x2a, 0x78, 0x92)),
        StrokeKind::Inside,
    );
    g.rect_stroke(
        rect.shrink(2.0),
        CornerRadius::same(8),
        Stroke::new(1.0, WELL),
        StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_analyzer_finds_a_tone() {
        let samples: Vec<f32> = (0..8_192)
            .map(|i| (std::f32::consts::TAU * 1_000.0 * i as f32 / 48_000.0).sin())
            .collect();
        let levels = spectrum(&samples, 48_000.0, 240);
        let loudest = (0..240)
            .max_by(|a, b| levels[*a].total_cmp(&levels[*b]))
            .unwrap();
        let hz = 20.0 * 1000f32.powf(loudest as f32 / 239.0);
        assert!((hz / 1_000.0).log2().abs() < 0.15, "{hz}");
        assert!(levels[loudest].abs() < 1.5, "{}", levels[loudest]);
        assert!(spectrum(&[], 48_000.0, 10).iter().all(|v| *v == FLOOR_DB));
    }
}

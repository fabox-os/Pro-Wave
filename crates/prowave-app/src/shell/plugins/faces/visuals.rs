//! The graph over the knobs of the effects without a face of their own: the EQs' curve, the
//! dynamics' transfer, the three bands, the phaser's notches, the drive and the filter.

use gpui::{AnyElement, IntoElement};
use prowave_document::i18n::trf;
use prowave_engine::{response_db, FxKind};
use prowave_studio::fx_curves::{self, CURVE_RATE, FILTER_MODES};

use super::super::face::Face;
use super::super::graph::{self, curve, grid, well};
use crate::shell::canvas::{alpha, Area, Canvas};

pub(super) const HEIGHT: f32 = 150.0;
const SMALL: f32 = 9.0;

/// The graph of this kind, `width` points wide, if it has one.
pub(super) fn visual(face: &Face, width: f32) -> Option<AnyElement> {
    use FxKind as K;
    let kind = face.values.insert.kind;
    if !matches!(
        kind,
        K::ChannelEq
            | K::MultiEq
            | K::PultEq
            | K::KestrelEq
            | K::Compressor
            | K::Gate
            | K::Limiter
            | K::MultiComp
            | K::Phaser
            | K::Overdrive
            | K::Filter
    ) {
        return None;
    }
    let params = kind.clamp_params(face.values.insert.params);
    let (accent, reduction, beat) = (face.accent, face.reduction, face.values.beat);
    let paint = move |c: &mut Canvas, a: Area, theme: prowave_ui_kit::Theme| {
        well(c, a, theme);
        let dim = theme.text_dim;
        match kind {
            K::ChannelEq | K::MultiEq | K::PultEq | K::KestrelEq => {
                eq(c, a, theme, kind, &params, accent)
            }
            K::Compressor | K::Gate | K::Limiter => {
                transfer(c, a, theme, kind, &params, reduction, accent)
            }
            K::MultiComp => bands(c, a, theme, &params, reduction, accent),
            K::Phaser => {
                let points = curve(a.shrunk(10.0, 1.0), 160, |t| {
                    let db = fx_curves::phaser_db(&params, beat, fx_curves::hz_at(t));
                    0.5 - db / 28.0
                });
                c.line(&points, 1.8, accent);
                let rate = params[0].max(0.01);
                let text = format!("{rate:.2} Hz · feedback {:.0}%", params[2] * 100.0);
                c.text(a.x + 12.0, a.bottom() - 12.0, SMALL, dim, &text);
            }
            K::Overdrive => {
                let plot = a.shrunk(24.0, 14.0);
                quarters(c, plot, theme);
                c.line(
                    &[(plot.x, plot.bottom()), (plot.right(), plot.y)],
                    1.0,
                    theme.plugin_line,
                );
                let points = curve(plot, 140, |t| {
                    0.5 - fx_curves::drive_out(&params, t * 2.0 - 1.0) / 2.0
                });
                c.line(&points, 2.0, accent);
                let text = format!("drive {:.0} dB · tone {:.0} Hz", params[0], params[1]);
                c.text(a.x + 12.0, a.bottom() - 12.0, SMALL, dim, &text);
            }
            K::Filter => {
                let plot = a.shrunk(10.0, 12.0);
                let (cutoff, resonance, mode) = fx_curves::filter_settings(&params);
                quarters(c, plot, theme);
                let points = curve(plot, 160, |t| {
                    let db = fx_curves::filter_db(&params, fx_curves::hz_at(t));
                    0.5 - db.clamp(-36.0, 18.0) / 72.0
                });
                c.line(&points, 2.0, accent);
                let x = plot.x + plot.w * fx_curves::hz_fraction(cutoff);
                c.rect(Area::new(x, plot.y, 1.0, plot.h), alpha(accent, 0.35));
                let mode = FILTER_MODES[mode];
                let text = format!("{mode} · {cutoff:.0} Hz · Q {resonance:.1}");
                c.text(a.x + 12.0, a.bottom() - 12.0, SMALL, dim, &text);
            }
            _ => {}
        }
    };
    let name = face.id("graph");
    Some(graph::graph(name, (width, HEIGHT), paint, []).into_any_element())
}

fn quarters(c: &mut Canvas, plot: Area, theme: prowave_ui_kit::Theme) {
    let at = [0.0, 0.25, 0.5, 0.75, 1.0];
    grid(c, plot, &at, &at, theme.plugin_grid);
}

/// The EQ's gain over 20 Hz to 20 kHz, ±18 dB, with a node for each band.
fn eq(
    c: &mut Canvas,
    a: Area,
    theme: prowave_ui_kit::Theme,
    kind: FxKind,
    params: &fx_curves::Params,
    accent: gpui::Rgba,
) {
    let inner = a.shrunk(1.0, 1.0);
    let xs: Vec<f32> = [50.0, 100.0, 200.0, 500.0, 1e3, 2e3, 5e3, 1e4]
        .iter()
        .map(|&hz| fx_curves::hz_fraction(hz))
        .collect();
    let ys = [0.1667, 0.3333, 0.5, 0.6667, 0.8333];
    grid(c, inner, &xs, &ys, theme.plugin_grid);
    let level = |db: f32| inner.y + inner.h * (0.5 - db.clamp(-18.0, 18.0) / 36.0);
    c.rect(
        Area::new(inner.x, level(0.0), inner.w, 1.0),
        theme.plugin_line,
    );
    let steps = 180;
    let freqs: Vec<f32> = (0..=steps)
        .map(|i| fx_curves::hz_at(i as f32 / steps as f32))
        .collect();
    let response = response_db(kind, *params, &freqs, CURVE_RATE);
    let points: Vec<(f32, f32)> = response
        .iter()
        .enumerate()
        .map(|(i, &db)| (inner.x + inner.w * i as f32 / steps as f32, level(db)))
        .collect();
    graph::area_under(c, &points, level(0.0), graph::wash(accent));
    c.line(&points, 1.8, accent);
    for (hz, db) in fx_curves::eq_nodes(params) {
        let x = inner.x + inner.w * fx_curves::hz_fraction(hz);
        let dot = Area::new(x - 4.5, level(db) - 4.5, 9.0, 9.0);
        c.round(dot, 4.5, accent);
        c.outline(dot, 4.5, 1.2, alpha(crate::shell::canvas::BLACK, 0.7));
    }
    let dim = theme.text_dim;
    c.text(a.x + 6.0, a.y + 9.0, SMALL, dim, "20 Hz");
    c.text_right(a.right() - 6.0, a.y + 9.0, SMALL, dim, "20 kHz");
    c.text_right(a.right() - 6.0, a.bottom() - 8.0, SMALL, dim, "±18 dB");
}

/// Compressor, gate and limiter: the static transfer curve and the live gain reduction.
fn transfer(
    c: &mut Canvas,
    a: Area,
    theme: prowave_ui_kit::Theme,
    kind: FxKind,
    params: &fx_curves::Params,
    reduction: f32,
    accent: gpui::Rgba,
) {
    let plot = Area::new(a.x + 10.0, a.y + 14.0, a.w - 68.0, a.h - 30.0);
    quarters(c, plot, theme);
    c.line(
        &[(plot.x, plot.bottom()), (plot.right(), plot.y)],
        1.0,
        theme.plugin_line,
    );
    let span = fx_curves::transfer_span(kind);
    let up = |db: f32| (db.clamp(-span, 0.0) + span) / span;
    let points = curve(plot, 120, |t| {
        1.0 - up(fx_curves::transfer_out(kind, params, -span + span * t))
    });
    c.line(&points, 2.0, accent);
    let faint = alpha(accent, 0.35);
    match fx_curves::transfer_threshold(kind, params) {
        Some(threshold) => {
            let threshold = threshold.clamp(-span, 0.0);
            let x = plot.x + plot.w * up(threshold);
            c.rect(Area::new(x, plot.y, 1.0, plot.h), faint);
            let text = format!("{threshold:.0} dB");
            c.text(x + 3.0, plot.y + 7.0, SMALL, accent, &text);
        }
        None => {
            let ceiling = params[1].clamp(-span, 0.0);
            let y = plot.bottom() - plot.h * up(ceiling);
            c.rect(Area::new(plot.x, y, plot.w, 1.0), faint);
            let text = format!("{ceiling:.1} dB");
            c.text_right(plot.right() - 2.0, y - 7.0, SMALL, accent, &text);
        }
    }
    let bar = Area::new(a.right() - 34.0, plot.y, 16.0, plot.h);
    graph::reduction_bar(c, bar, reduction, 24.0, accent);
    let amount = format!("{:.1}", reduction.clamp(0.0, 24.0));
    let text = trf("Gain Reduction: {} dB", &[&amount]);
    c.text(a.x + 12.0, a.bottom() - 9.0, SMALL, accent, &text);
    let dim = theme.text_dim;
    c.text(plot.x, a.y + 8.0, SMALL, dim, "IN");
    c.text_right(plot.right(), a.y + 8.0, SMALL, dim, "OUT");
}

/// The three-band compressor: where the bands split and how each one is set.
fn bands(
    c: &mut Canvas,
    a: Area,
    theme: prowave_ui_kit::Theme,
    params: &fx_curves::Params,
    reduction: f32,
    accent: gpui::Rgba,
) {
    let plot = a.shrunk(12.0, 18.0);
    let split = fx_curves::multicomp_bands(params);
    let x = |hz: f32| plot.x + plot.w * fx_curves::hz_fraction(hz);
    let edges = [plot.x, x(split[0].to), x(split[1].to), plot.right()];
    for (i, band) in split.iter().enumerate() {
        let area = Area::new(
            edges[i] + 2.0,
            plot.y + 2.0,
            edges[i + 1] - edges[i] - 4.0,
            plot.h - 4.0,
        );
        c.round(area, 4.0, alpha(accent, 0.08));
        c.outline(area, 4.0, 1.0, alpha(accent, 0.35));
        let middle = area.x + area.w / 2.0;
        let name = c.width_of(band.name, 10.0);
        c.text(
            middle - name / 2.0,
            a.y + a.h / 2.0 - 12.0,
            10.0,
            accent,
            band.name,
        );
        let set = format!("{:.0} dB  {:.1}:1", band.threshold, band.ratio);
        let width = c.width_of(&set, SMALL);
        c.text(
            middle - width / 2.0,
            a.y + a.h / 2.0 + 6.0,
            SMALL,
            theme.text_dim,
            &set,
        );
    }
    for crossover in [split[0].to, split[1].to] {
        let at = x(crossover);
        c.rect(Area::new(at, plot.y, 1.0, plot.h), theme.plugin_line);
        let text = format!("{crossover:.0} Hz");
        let width = c.width_of(&text, SMALL);
        c.text(at - width / 2.0, plot.y - 8.0, SMALL, theme.text_dim, &text);
    }
    let bar = Area::new(a.right() - 11.0, plot.y, 8.0, plot.h);
    graph::reduction_bar(c, bar, reduction, 24.0, accent);
}

//! Window > Tidegauge: how loud the mix is (Logic: the Loudness Meter).
//!
//! The window listens to the master output through a tap in the engine and keeps the
//! measurement (`prowave_engine::tidegauge`) for as long as it is open: momentary, short-term and
//! integrated loudness in LUFS, the loudness range in LU, the peaks and true peak, the stereo
//! correlation and a goniometer. It listens only while it is open, so a closed Tidegauge costs
//! nothing. Reset starts the measurement over (do it before playing a song from its start);
//! Reset Peaks clears only the peaks. The K-Scale choice adds a pair of K-System bars (K-12, K-14
//! or K-20: the average level of each side with the scale's zero that many dB under full scale,
//! and the peak as a tick).
use crate::engine_sync::EngineSync;
use crate::i18n::tr;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui,
};
use prowave_engine::tidegauge::{Reading, Tidegauge as Gauge, FLOOR};
use prowave_engine::{CaptureSink, Command};
use rtrb::{Consumer, RingBuffer};
use std::sync::atomic::AtomicU64;
use std::sync::Arc;
use std::time::Duration;

const WELL: Color32 = Color32::from_rgb(0x08, 0x0b, 0x10);
const EDGE: Color32 = Color32::from_rgb(0x2a, 0x31, 0x3d);
const WATER: Color32 = Color32::from_rgb(0x22, 0xd3, 0xee);
const SOFT: Color32 = Color32::from_rgb(0x9a, 0xa3, 0xb2);
const AMBER: Color32 = Color32::from_rgb(0xf5, 0xb0, 0x42);
const RED: Color32 = Color32::from_rgb(0xef, 0x4b, 0x4b);
const GREEN: Color32 = Color32::from_rgb(0x4a, 0xde, 0x80);

/// The K-System scales: where the zero of the bars sits, in dB under full scale.
const K_SCALES: [u32; 3] = [12, 14, 20];
/// A K bar runs from this far under its zero to this far over it.
const K_BELOW: f32 = 40.0;
const K_ABOVE: f32 = 12.0;

/// The bar spans this many LUFS under full scale; the marks are the two usual targets.
const BAR_SPAN: f32 = 50.0;
const TARGETS: [f32; 2] = [-23.0, -14.0];
/// How long a second of audio the tap's ring can hold up.
const RING_SECONDS: u32 = 1;
/// A true peak above this is over the usual streaming ceiling.
const CEILING: f32 = -1.0;

/// What listens while the window is open.
struct Listening {
    gauge: Gauge,
    frames: Consumer<[f32; 2]>,
    rate: u32,
}

#[derive(Default)]
pub struct Tidegauge {
    pub open: bool,
    /// The K-System scale shown, if any (12, 14 or 20).
    pub k_scale: Option<u32>,
    listening: Option<Listening>,
}

/// Window > Tidegauge.
pub fn toggle(t: &mut Tidegauge) {
    t.open = !t.open;
}

/// Loudness as text: one decimal, a dash for nothing.
fn level_text(v: Option<f32>) -> String {
    match v {
        Some(v) if v > FLOOR => format!("{v:.1}"),
        _ => "–".to_string(),
    }
}

/// How far along the bar a loudness reaches, 0 to 1.
fn bar_fraction(lufs: f32) -> f32 {
    ((lufs + BAR_SPAN) / BAR_SPAN).clamp(0.0, 1.0)
}

/// Where a left/right pair lands on the goniometer, -1 to 1 each way: the sum rises, the
/// difference goes sideways, so a mono sound is a vertical line.
fn scope_point(l: f32, r: f32) -> [f32; 2] {
    let k = std::f32::consts::FRAC_1_SQRT_2;
    [(r - l) * k, (l + r) * k]
}

/// How far up a K bar a level reaches, 0 to 1: `level` is dB re full scale, `scale` the K number.
fn k_fraction(level: f32, scale: u32) -> f32 {
    ((level + scale as f32 + K_BELOW) / (K_BELOW + K_ABOVE)).clamp(0.0, 1.0)
}

/// The colour of a K bar at `level`: green up to the zero, amber to 4 dB over it, red above.
fn k_colour(level: f32, scale: u32) -> Color32 {
    let over = level + scale as f32;
    if over > 4.0 {
        RED
    } else if over > 0.0 {
        AMBER
    } else {
        GREEN
    }
}

/// Opens the engine's tap, or drops it. `true` when the engine took the command.
fn listen(sync: &mut EngineSync, on: bool) -> Option<Listening> {
    if !on {
        sync.engine.send(Command::SetTidegaugeTap(None));
        return None;
    }
    let rate = sync.engine.sample_rate();
    let (frames, received) = RingBuffer::<[f32; 2]>::new((rate * RING_SECONDS) as usize);
    let sink = CaptureSink {
        frames,
        dropped: Arc::new(AtomicU64::new(0)),
    };
    sync.engine
        .send(Command::SetTidegaugeTap(Some(sink)))
        .then(|| Listening {
            gauge: Gauge::new(rate),
            frames: received,
            rate,
        })
}

pub fn show(ctx: &egui::Context, t: &mut Tidegauge, sync: Option<&mut EngineSync>) {
    let Some(sync) = sync else {
        t.listening = None;
        if t.open {
            egui::Window::new(tr("Tidegauge"))
                .open(&mut t.open)
                .show(ctx, |ui| ui.label(RichText::new(tr("Nothing yet")).weak()));
        }
        return;
    };
    if !t.open {
        if t.listening.take().is_some() {
            listen(sync, false);
        }
        return;
    }
    // A new audio device means a new engine (and another rate): listen to that one.
    let rate = sync.engine.sample_rate();
    if t.listening.as_ref().is_some_and(|l| l.rate != rate) {
        t.listening = None;
    }
    if t.listening.is_none() {
        t.listening = listen(sync, true);
    }
    let Some(l) = t.listening.as_mut() else {
        ctx.request_repaint_after(Duration::from_millis(200));
        return;
    };
    while let Ok([left, right]) = l.frames.pop() {
        l.gauge.push(left, right);
    }
    let mut open = true;
    egui::Window::new(tr("Tidegauge"))
        .open(&mut open)
        .default_pos([440.0, 110.0])
        .default_width(380.0)
        .resizable(false)
        .show(ctx, |ui| body(ui, &mut l.gauge, &mut t.k_scale));
    t.open = open;
    ctx.request_repaint_after(Duration::from_millis(50));
}

fn body(ui: &mut Ui, gauge: &mut Gauge, k_scale: &mut Option<u32>) {
    let r = gauge.reading();
    ui.horizontal(|ui| {
        readout(
            ui,
            tr("Momentary"),
            &level_text(Some(r.momentary)),
            "LUFS",
            WATER,
        );
        readout(
            ui,
            tr("Short-term"),
            &level_text(Some(r.short_term)),
            "LUFS",
            WATER,
        );
        readout(
            ui,
            tr("Integrated"),
            &level_text(r.integrated),
            "LUFS",
            Color32::WHITE,
        );
    });
    ui.add_space(4.0);
    level_bar(ui, &r);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        readout(ui, tr("Loudness Range"), &level_text(r.range), "LU", SOFT);
        let over = r.true_peak > CEILING;
        let colour = if over { RED } else { SOFT };
        readout(
            ui,
            tr("True Peak"),
            &level_text(Some(r.true_peak)),
            "dBTP",
            colour,
        );
        let peak = r.peak[0].max(r.peak[1]);
        readout(ui, tr("Peak"), &level_text(Some(peak)), "dBFS", SOFT);
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        goniometer(ui, gauge);
        if let Some(scale) = *k_scale {
            k_bars(ui, &r, scale);
        }
        ui.vertical(|ui| {
            ui.label(RichText::new(tr("Correlation")).small().color(SOFT));
            correlation_bar(ui, r.correlation);
            ui.add_space(8.0);
            ui.label(RichText::new(tr("K-Scale")).small().color(SOFT));
            ui.horizontal(|ui| {
                ui.selectable_value(k_scale, None, tr("Off"));
                for n in K_SCALES {
                    ui.selectable_value(k_scale, Some(n), format!("K-{n}"));
                }
            });
            ui.add_space(8.0);
            if ui.button(tr("Reset")).clicked() {
                gauge.reset();
            }
            if ui.button(tr("Reset Peaks")).clicked() {
                gauge.reset_peaks();
            }
        });
    });
}

/// A small caption over a big number with its unit.
fn readout(ui: &mut Ui, caption: &str, value: &str, unit: &str, colour: Color32) {
    ui.vertical(|ui| {
        ui.set_min_width(112.0);
        ui.label(RichText::new(caption).small().color(SOFT));
        ui.horizontal(|ui| {
            ui.label(RichText::new(value).size(22.0).monospace().color(colour));
            ui.label(RichText::new(unit).small().color(SOFT));
        });
    });
}

/// The momentary loudness as a bar, the short-term one as a line over it, and the two targets.
fn level_bar(ui: &mut Ui, r: &Reading) {
    let (resp, painter) = ui.allocate_painter(vec2(ui.available_width(), 16.0), Sense::hover());
    let rect = resp.rect;
    painter.rect_filled(rect, CornerRadius::same(3), WELL);
    let at = |lufs: f32| rect.left() + rect.width() * bar_fraction(lufs);
    let fill = Rect::from_min_max(rect.min, pos2(at(r.momentary), rect.bottom()));
    let colour = if r.momentary > TARGETS[1] {
        AMBER
    } else {
        WATER
    };
    painter.rect_filled(fill, CornerRadius::same(3), colour);
    for target in TARGETS {
        let x = at(target);
        painter.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(1.0, SOFT),
        );
    }
    if r.short_term > FLOOR {
        let x = at(r.short_term);
        painter.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(2.0, Color32::WHITE),
        );
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, EDGE),
        StrokeKind::Inside,
    );
}

/// Two vertical bars, left and right, for a K-System scale: the 600 ms average level as a bar,
/// the highest sample as a tick, with the zero marked.
fn k_bars(ui: &mut Ui, r: &Reading, scale: u32) {
    let (resp, painter) = ui.allocate_painter(vec2(44.0, 160.0), Sense::hover());
    let rect = resp.rect;
    painter.rect_filled(rect, CornerRadius::same(4), WELL);
    let y_of = |level: f32| rect.bottom() - rect.height() * k_fraction(level, scale);
    for (i, (rms, peak)) in r.rms.iter().zip(r.peak).enumerate() {
        let x0 = rect.left() + 5.0 + i as f32 * 18.0;
        if *rms > FLOOR {
            // Bands of colour, so a bar through the zero shows green under amber under red.
            for (from, to, colour) in [
                (-(scale as f32) - K_BELOW, -(scale as f32), GREEN),
                (-(scale as f32), -(scale as f32) + 4.0, AMBER),
                (-(scale as f32) + 4.0, K_ABOVE - scale as f32, RED),
            ] {
                let (lo, hi) = (from.max(-(scale as f32) - K_BELOW), rms.min(to));
                if hi > lo {
                    let bar = Rect::from_min_max(pos2(x0, y_of(hi)), pos2(x0 + 14.0, y_of(lo)));
                    painter.rect_filled(bar, CornerRadius::same(1), colour);
                }
            }
        }
        if peak > FLOOR {
            let y = y_of(peak);
            painter.line_segment(
                [pos2(x0, y), pos2(x0 + 14.0, y)],
                Stroke::new(2.0, k_colour(peak, scale)),
            );
        }
    }
    let zero = y_of(-(scale as f32));
    painter.line_segment(
        [
            pos2(rect.left() + 2.0, zero),
            pos2(rect.right() - 2.0, zero),
        ],
        Stroke::new(1.0, Color32::WHITE),
    );
    painter.text(
        pos2(rect.center().x, rect.top() + 2.0),
        Align2::CENTER_TOP,
        format!("K-{scale}"),
        FontId::proportional(9.0),
        SOFT,
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, EDGE),
        StrokeKind::Inside,
    );
}

/// -1 to +1, with the middle marked.
fn correlation_bar(ui: &mut Ui, value: f32) {
    let (resp, painter) = ui.allocate_painter(vec2(150.0, 12.0), Sense::hover());
    let rect = resp.rect;
    painter.rect_filled(rect, CornerRadius::same(3), WELL);
    let x = rect.left() + rect.width() * (value.clamp(-1.0, 1.0) + 1.0) / 2.0;
    painter.line_segment(
        [
            pos2(rect.center().x, rect.top()),
            pos2(rect.center().x, rect.bottom()),
        ],
        Stroke::new(1.0, EDGE),
    );
    let colour = if value < 0.0 { RED } else { WATER };
    painter.rect_filled(
        Rect::from_x_y_ranges(x - 2.0..=x + 2.0, rect.y_range()),
        CornerRadius::same(1),
        colour,
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, EDGE),
        StrokeKind::Inside,
    );
}

/// The last moments of the mix as dots: a vertical line is mono, a ball is wide.
fn goniometer(ui: &mut Ui, gauge: &Gauge) {
    let (resp, painter) = ui.allocate_painter(vec2(160.0, 160.0), Sense::hover());
    let rect = resp.rect;
    painter.rect_filled(rect, CornerRadius::same(4), WELL);
    let (c, half) = (rect.center(), rect.width() / 2.0 - 6.0);
    let faint = Stroke::new(1.0, EDGE);
    painter.line_segment(
        [pos2(c.x, rect.top() + 2.0), pos2(c.x, rect.bottom() - 2.0)],
        faint,
    );
    painter.line_segment(
        [pos2(rect.left() + 2.0, c.y), pos2(rect.right() - 2.0, c.y)],
        faint,
    );
    painter.text(
        pos2(c.x, rect.top() + 2.0),
        Align2::CENTER_TOP,
        "M",
        FontId::proportional(9.0),
        SOFT,
    );
    let dot = Color32::from_rgba_unmultiplied(0x22, 0xd3, 0xee, 90);
    for [l, r] in gauge.scope() {
        let [x, y] = scope_point(l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0));
        painter.circle_filled(pos2(c.x + x * half, c.y - y * half), 1.0, dot);
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, EDGE),
        StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_read_as_one_decimal_or_a_dash() {
        assert_eq!(level_text(Some(-23.04)), "-23.0");
        assert_eq!(level_text(Some(FLOOR)), "–");
        assert_eq!(level_text(None), "–");
    }

    #[test]
    fn the_bar_covers_fifty_lufs_under_full_scale() {
        assert_eq!(bar_fraction(0.0), 1.0);
        assert_eq!(bar_fraction(-25.0), 0.5);
        assert_eq!(bar_fraction(-70.0), 0.0);
        assert_eq!(bar_fraction(6.0), 1.0);
    }

    #[test]
    fn the_goniometer_draws_mono_upright_and_a_side_alone_sideways() {
        let [x, y] = scope_point(0.5, 0.5);
        assert!(x.abs() < 1e-6 && y > 0.7);
        let [x, y] = scope_point(0.5, -0.5);
        assert!(y.abs() < 1e-6 && x < -0.7);
        // One side alone leans, to its own side.
        let [x, y] = scope_point(0.5, 0.0);
        assert!(x < 0.0 && y > 0.0);
    }

    #[test]
    fn a_k_bar_puts_its_zero_that_many_decibels_under_full_scale() {
        // K-20: a level of -20 dBFS sits at the zero, which is 40 of the 52 dB up the bar.
        let zero = k_fraction(-20.0, 20);
        assert!((zero - 40.0 / 52.0).abs() < 1e-6);
        assert!(k_fraction(-12.0, 12) - zero < 1e-6);
        assert_eq!(k_fraction(-200.0, 14), 0.0);
        assert_eq!(k_fraction(10.0, 14), 1.0);
        assert_eq!(k_colour(-21.0, 20), GREEN);
        assert_eq!(k_colour(-18.0, 20), AMBER);
        assert_eq!(k_colour(-10.0, 20), RED);
    }

    #[test]
    fn toggling_opens_and_closes() {
        let mut t = Tidegauge::default();
        toggle(&mut t);
        assert!(t.open);
        toggle(&mut t);
        assert!(!t.open);
    }
}

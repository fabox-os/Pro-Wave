//! The controls of the instrument windows: knobs, drawbars, two-axis pads, step cells and the
//! points of an envelope.
use egui::epaint::PathStroke;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Ui};
use prowave_instruments::{ParamKind, ParamSpec};

pub(crate) const ACCENT: Color32 = Color32::from_rgb(0x5c, 0xb8, 0xff);
const BODY: Color32 = Color32::from_rgb(0x3a, 0x3c, 0x41);
const RIM: Color32 = Color32::from_rgb(0x77, 0x7a, 0x82);
const FIELD: Color32 = Color32::from_rgb(0x1e, 0x1f, 0x22);
const TEXT: Color32 = Color32::from_rgb(0xe0, 0xe1, 0xe4);

pub(crate) const KNOB_SIZE: egui::Vec2 = vec2(74.0, 68.0);

/// Where `value` sits along the range, 0 to 1.
pub(crate) fn position(spec: &ParamSpec, value: f32) -> f32 {
    let span = spec.max - spec.min;
    let t = match spec.kind {
        ParamKind::Log(_) if spec.min > 0.0 => (value / spec.min).ln() / (spec.max / spec.min).ln(),
        _ if span > 0.0 => (value - spec.min) / span,
        _ => 0.0,
    };
    if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The value at `t` along the range.
pub(crate) fn value_at(spec: &ParamSpec, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let v = match spec.kind {
        ParamKind::Log(_) if spec.min > 0.0 => spec.min * (spec.max / spec.min).powf(t),
        _ => spec.min + (spec.max - spec.min) * t,
    };
    spec.clamp(v)
}

/// The value as the knob shows it.
pub(crate) fn text(spec: &ParamSpec, v: f32) -> String {
    let unit = match spec.kind {
        ParamKind::Knob(u) | ParamKind::Log(u) | ParamKind::Int(u) => u,
        _ => "",
    };
    match unit {
        "dB" => format!("{v:+.1} dB"),
        "Hz" if v >= 1_000.0 => format!("{:.2} kHz", v / 1_000.0),
        "Hz" => format!("{v:.2} Hz"),
        "s" if v < 1.0 => format!("{:.0} ms", v * 1_000.0),
        "s" => format!("{v:.2} s"),
        "ms" => format!("{v:.0} ms"),
        "st" => format!("{v:+.0} st"),
        "ct" => format!("{v:.0} ct"),
        _ if matches!(spec.kind, ParamKind::Int(_)) => format!("{v:.0}"),
        _ if spec.max <= 1.0 && spec.min >= -1.0 => format!("{:.0} %", v * 100.0),
        _ => format!("{v:.2}"),
    }
}

/// One line of text centred in `width`, cut short with "…" when it does not fit.
fn line(g: &Painter, at: Pos2, width: f32, s: &str, size: f32, color: Color32) {
    let mut job =
        egui::text::LayoutJob::simple_singleline(s.to_owned(), FontId::proportional(size), color);
    job.wrap = egui::text::TextWrapping {
        max_width: width,
        max_rows: 1,
        break_anywhere: true,
        ..Default::default()
    };
    let galley = g.layout_job(job);
    g.galley(at - vec2(galley.size().x / 2.0, 0.0), galley, color);
}

/// A rotary knob: drag up and down (Shift for fine steps), double-click for the start value.
/// Returns the new value when it was changed.
pub(crate) fn knob(ui: &mut Ui, label: &str, spec: &ParamSpec, value: f32) -> Option<f32> {
    knob_showing(ui, label, spec, value, None)
}

/// [`knob`] with the value written as `shown_text`.
pub(crate) fn knob_with_text(
    ui: &mut Ui,
    label: &str,
    spec: &ParamSpec,
    value: f32,
    shown_text: String,
) -> Option<f32> {
    knob_showing(ui, label, spec, value, Some(shown_text))
}

fn knob_showing(
    ui: &mut Ui,
    label: &str,
    spec: &ParamSpec,
    value: f32,
    shown_text: Option<String>,
) -> Option<f32> {
    let (rect, resp) = ui.allocate_exact_size(KNOB_SIZE, Sense::click_and_drag());
    let resp = resp.on_hover_text(label);
    let mut next = None;
    if resp.double_clicked() {
        next = Some(spec.default);
    } else if resp.dragged() {
        // Whole-number settings keep what has been dragged between their steps.
        let id = resp.id;
        let start = if resp.drag_started() {
            position(spec, value)
        } else {
            ui.data(|d| d.get_temp::<f32>(id))
                .unwrap_or_else(|| position(spec, value))
        };
        let fine = if ui.input(|i| i.modifiers.shift) {
            1_000.0
        } else {
            150.0
        };
        let delta = resp.drag_delta();
        let t = (start + (delta.x * 0.3 - delta.y) / fine).clamp(0.0, 1.0);
        ui.data_mut(|d| d.insert_temp(id, t));
        let v = value_at(spec, t);
        next = (v != value).then_some(v);
    }
    let shown = next.unwrap_or(value);
    let g = ui.painter();
    line(
        g,
        pos2(rect.center().x, rect.top()),
        rect.width(),
        label,
        10.0,
        TEXT,
    );
    let c = pos2(rect.center().x, rect.top() + 34.0);
    g.circle(c, 14.0, BODY, (1.0, RIM));
    let angle = |t: f32| (135.0 + 270.0 * t).to_radians();
    let arc = |from: f32, to: f32| -> Vec<Pos2> {
        (0..=24)
            .map(|i| {
                let a = angle(from + (to - from) * i as f32 / 24.0);
                c + vec2(a.cos(), a.sin()) * 17.0
            })
            .collect()
    };
    g.line(arc(0.0, 1.0), PathStroke::new(2.0, FIELD));
    let zero = if spec.min < 0.0 && spec.max > 0.0 {
        position(spec, 0.0)
    } else {
        0.0
    };
    let t = position(spec, shown);
    if (t - zero).abs() > 0.005 {
        g.line(arc(zero.min(t), zero.max(t)), PathStroke::new(2.0, ACCENT));
    }
    let a = angle(t);
    g.line_segment(
        [c, c + vec2(a.cos(), a.sin()) * 12.0],
        (2.0, Color32::WHITE),
    );
    line(
        g,
        pos2(rect.center().x, rect.bottom() - 13.0),
        rect.width(),
        &shown_text.unwrap_or_else(|| text(spec, shown)),
        10.0,
        TEXT,
    );
    next
}

/// An organ drawbar, 0 (pushed in) to 8 (pulled out): drag it down to pull it out.
pub(crate) fn drawbar(ui: &mut Ui, footage: &str, color: Color32, value: f32) -> Option<f32> {
    let (rect, resp) = ui.allocate_exact_size(vec2(34.0, 150.0), Sense::click_and_drag());
    let track = Rect::from_min_max(
        pos2(rect.left() + 8.0, rect.top() + 14.0),
        pos2(rect.right() - 8.0, rect.bottom() - 4.0),
    );
    let step = (track.height() - 18.0) / 8.0;
    let next = resp.interact_pointer_pos().and_then(|p| {
        let v = ((p.y - track.top() - 9.0) / step).round().clamp(0.0, 8.0);
        (v != value).then_some(v)
    });
    let shown = next.unwrap_or(value);
    let g = ui.painter();
    line(
        g,
        pos2(rect.center().x, rect.top()),
        rect.width(),
        footage,
        9.5,
        TEXT,
    );
    g.rect_filled(track, 2.0, FIELD);
    let knob_top = track.top() + shown * step;
    let stem = Rect::from_min_max(
        pos2(track.center().x - 4.0, track.top()),
        pos2(track.center().x + 4.0, knob_top),
    );
    g.rect_filled(stem, 0.0, Color32::from_gray(0x9a));
    let cap = Rect::from_min_size(
        pos2(track.left() - 3.0, knob_top),
        vec2(track.width() + 6.0, 18.0),
    );
    g.rect_filled(cap, 3.0, color);
    let ink = if color.r() > 0xa0 {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    g.text(
        cap.center(),
        Align2::CENTER_CENTER,
        format!("{shown:.0}"),
        FontId::proportional(11.0),
        ink,
    );
    next
}

/// A square two-axis pad with a name in each corner (top left, top right, bottom left, bottom
/// right). `x` and `y` run 0 to 1, `y` downwards. Returns the new place when it was dragged.
pub(crate) fn xy_pad(
    ui: &mut Ui,
    side: f32,
    corners: [&str; 4],
    (x, y): (f32, f32),
) -> (Response, Option<(f32, f32)>) {
    let (rect, resp) = ui.allocate_exact_size(vec2(side, side), Sense::click_and_drag());
    // The dot stays inside the pad, so the ends of the range are a dot's radius in.
    let area = rect.shrink(7.0);
    let next = resp.interact_pointer_pos().and_then(|p| {
        let nx = ((p.x - area.left()) / area.width()).clamp(0.0, 1.0);
        let ny = ((p.y - area.top()) / area.height()).clamp(0.0, 1.0);
        ((nx, ny) != (x, y)).then_some((nx, ny))
    });
    let (x, y) = next.unwrap_or((x, y));
    let g = ui.painter();
    g.rect_filled(rect, 4.0, FIELD);
    g.line_segment(
        [rect.center_top(), rect.center_bottom()],
        (1.0, Color32::from_gray(0x3a)),
    );
    g.line_segment(
        [rect.left_center(), rect.right_center()],
        (1.0, Color32::from_gray(0x3a)),
    );
    let inner = rect.shrink(5.0);
    for (name, (at, align)) in corners.into_iter().zip([
        (inner.left_top(), Align2::LEFT_TOP),
        (inner.right_top(), Align2::RIGHT_TOP),
        (inner.left_bottom(), Align2::LEFT_BOTTOM),
        (inner.right_bottom(), Align2::RIGHT_BOTTOM),
    ]) {
        g.text(at, align, name, FontId::proportional(10.0), TEXT);
    }
    let dot = pos2(
        area.left() + area.width() * x,
        area.top() + area.height() * y,
    );
    g.circle(dot, 6.0, ACCENT, (1.5, Color32::WHITE));
    (resp, next)
}

/// Where the points of a multi-stage envelope sit: `(time from the point before, level)` with
/// levels from `low` to `high`, drawn across `rect`.
pub(crate) fn envelope_points(
    rect: Rect,
    points: &[(f32, f32)],
    (low, high): (f32, f32),
) -> Vec<Pos2> {
    let total: f32 = points.iter().map(|p| p.0).sum::<f32>().max(1.0);
    let mut at = 0.0;
    points
        .iter()
        .map(|(time, level)| {
            at += time;
            let x = rect.left() + rect.width() * at / total;
            let y = rect.bottom() - rect.height() * ((level - low) / (high - low)).clamp(0.0, 1.0);
            pos2(x, y)
        })
        .collect()
}

/// A multi-stage envelope: drag a point sideways to change its time and up or down for its
/// level. `sustain` is the number (from 1) of the point held while the key is down. Returns the
/// moved point as `(index, time, level)`.
pub(crate) fn envelope(
    ui: &mut Ui,
    size: egui::Vec2,
    points: &[(f32, f32)],
    sustain: usize,
) -> Option<(usize, f32, f32)> {
    let (outer, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let rect = outer.shrink(7.0);
    let at = envelope_points(rect, points, (0.0, 1.0));
    let id = resp.id;
    if resp.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin());
        let nearest = origin.and_then(|p| {
            at.iter()
                .enumerate()
                .map(|(i, q)| (i, q.distance(p)))
                .filter(|(_, d)| *d < 14.0)
                // The last of the points that share a place, so it can be pulled away.
                .min_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
                .map(|(i, _)| i)
        });
        ui.data_mut(|d| d.insert_temp(id, nearest));
    }
    let held = ui
        .data(|d| d.get_temp::<Option<usize>>(id))
        .flatten()
        .filter(|_| resp.dragged());
    let total: f32 = points.iter().map(|p| p.0).sum::<f32>().max(1.0);
    let moved = held.and_then(|i| {
        let (time, level) = *points.get(i)?;
        let d = resp.drag_delta();
        let time = (time + d.x / rect.width() * total).clamp(0.0, 10.0);
        let level = (level - d.y / rect.height()).clamp(0.0, 1.0);
        (d != egui::Vec2::ZERO).then_some((i, time, level))
    });
    let g = ui.painter();
    g.rect_filled(outer, 4.0, FIELD);
    g.line(at.clone(), PathStroke::new(1.5, ACCENT));
    for (i, p) in at.iter().enumerate() {
        let color = if i + 1 == sustain {
            Color32::from_rgb(0xff, 0xb4, 0x40)
        } else {
            Color32::WHITE
        };
        g.circle_filled(*p, 4.0, color);
    }
    moved
}

/// One step of a pattern: filled by its velocity, lit while it plays.
pub(crate) fn step(
    ui: &mut Ui,
    size: egui::Vec2,
    velocity: f32,
    beat: bool,
    playing: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let back = if playing {
        Color32::from_gray(0x8a)
    } else if beat {
        Color32::from_gray(0x52)
    } else {
        Color32::from_gray(0x40)
    };
    let g = ui.painter();
    g.rect_filled(rect.shrink(0.5), 2.0, back);
    if velocity >= 1.0 {
        let strength = (velocity / 127.0).clamp(0.2, 1.0);
        g.rect_filled(rect.shrink(2.0), 1.0, ACCENT.gamma_multiply(strength));
    }
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use prowave_instruments::Kind;

    #[test]
    fn every_setting_goes_to_the_knob_and_back() {
        for kind in Kind::ALL {
            for spec in prowave_instruments::params(kind) {
                let v = value_at(spec, position(spec, spec.default));
                assert!(
                    (v - spec.default).abs() <= (spec.max - spec.min) * 1e-4,
                    "{} {}: {v} {}",
                    kind.name(),
                    spec.name,
                    spec.default
                );
                assert_eq!(value_at(spec, 0.0), spec.min);
                assert!(!text(spec, spec.default).is_empty());
            }
        }
    }
}

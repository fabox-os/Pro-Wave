//! The figures behind the instrument windows' knobs, drawbars, pads and envelope, and which
//! settings each window shows together: one source for both interfaces.
use crate::synth_use::SynthUse;
use prowave_document::rgb::Rgb;
use prowave_instruments::{organ, retro, ultrabeat, Kind, ParamKind, ParamSpec};
use std::ops::Range;

/// A knob's cell, the widest a row of sections gets and the width of a list, in points.
pub const KNOB_SIZE: (f32, f32) = (74.0, 68.0);
pub const ROW_WIDTH: f32 = 1_000.0;
pub const LIST_WIDTH: f32 = 112.0;

const BROWN: Rgb = Rgb(0x7a, 0x45, 0x2a);
const WHITE: Rgb = Rgb(0xee, 0xec, 0xe4);
const BLACK: Rgb = Rgb(0x20, 0x20, 0x22);
/// The organ's drawbars, coloured as on the console.
pub const DRAWBARS: [Rgb; organ::DRAWBARS] = [
    BROWN, BROWN, WHITE, WHITE, BLACK, WHITE, BLACK, BLACK, WHITE,
];

/// Where `value` sits along the range, 0 to 1.
pub fn position(spec: &ParamSpec, value: f32) -> f32 {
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
pub fn value_at(spec: &ParamSpec, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let v = match spec.kind {
        ParamKind::Log(_) if spec.min > 0.0 => spec.min * (spec.max / spec.min).powf(t),
        _ => spec.min + (spec.max - spec.min) * t,
    };
    spec.clamp(v)
}

/// The value as the knob shows it.
pub fn text(spec: &ParamSpec, v: f32) -> String {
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

/// The width a setting takes in its section.
pub fn width_of(spec: &ParamSpec) -> f32 {
    match spec.kind {
        ParamKind::Choice(_) => LIST_WIDTH,
        _ => KNOB_SIZE.0,
    }
}

/// Whether the window of `s` shows `spec` among its sections.
pub fn shown(s: &SynthUse, spec: &ParamSpec) -> bool {
    match s.kind {
        // The drawbars are drawn as such.
        Kind::Organ => spec.section != "Drawbars",
        // Only the engine chosen.
        Kind::RetroSynth => {
            let engine = retro::engine_section(s.get(retro::ENGINE) as usize);
            !spec.section.ends_with(" Engine") || spec.section == engine
        }
        _ => true,
    }
}

/// A section's title and its settings.
pub type Section = (&'static str, Vec<usize>);

/// The settings of `range` that `keep` lets through, by section, in rows of as many sections as
/// fit, `gap` points between two knobs.
pub fn section_rows(
    s: &SynthUse,
    range: Range<usize>,
    keep: impl Fn(&ParamSpec) -> bool,
    gap: f32,
) -> Vec<Vec<Section>> {
    let specs = prowave_instruments::params(s.kind);
    let mut groups: Vec<Section> = Vec::new();
    for i in range {
        let Some(spec) = specs.get(i) else {
            break;
        };
        if spec.kind == ParamKind::Hidden || spec.section.is_empty() || !keep(spec) {
            continue;
        }
        match groups.iter_mut().find(|g| g.0 == spec.section) {
            Some(g) => g.1.push(i),
            None => groups.push((spec.section, vec![i])),
        }
    }
    let mut rows: Vec<Vec<Section>> = Vec::new();
    let mut used = ROW_WIDTH;
    for group in groups {
        let knobs = group.1.iter().map(|&i| width_of(&specs[i]) + gap);
        let width = knobs.sum::<f32>() + 22.0;
        match rows.last_mut() {
            Some(row) if used + width <= ROW_WIDTH => {
                row.push(group);
                used += width;
            }
            _ => {
                rows.push(vec![group]);
                used = width;
            }
        }
    }
    rows
}

/// The step Ultrabeat's sequencer is on while the song plays at `beat`, of `length` steps.
pub fn playing_step(s: &SynthUse, beat: Option<f64>, length: usize) -> Option<usize> {
    beat.filter(|_| s.get(ultrabeat::SEQ_ON) >= 0.5)
        .map(|beat| {
            let rate = (s.get(ultrabeat::SEQ_RATE) as usize).min(2);
            (beat.max(0.0) / ultrabeat::RATE_BEATS[rate]) as usize % length.max(1)
        })
}

/// The steps Ultrabeat's pattern has.
pub fn pattern_length(s: &SynthUse) -> usize {
    (s.get(ultrabeat::SEQ_LENGTH) as usize).clamp(1, ultrabeat::STEPS)
}

/// Clear Pattern: every step of every voice off.
pub fn clear_pattern(s: &mut SynthUse) {
    for v in 0..ultrabeat::VOICE_COUNT {
        for step in 0..ultrabeat::STEPS {
            s.set(ultrabeat::step_param(v, step), 0.0);
        }
    }
}

/// Where the points of a multi-stage envelope sit: `(time from the point before, level)` with
/// levels from 0 to 1, across a box (left, top, width, height).
pub fn envelope_points(
    [left, top, width, height]: [f32; 4],
    points: &[(f32, f32)],
) -> Vec<(f32, f32)> {
    let total: f32 = points.iter().map(|p| p.0).sum::<f32>().max(1.0);
    let mut at = 0.0;
    points
        .iter()
        .map(|(time, level)| {
            at += time;
            let x = left + width * at / total;
            (x, top + height - height * level.clamp(0.0, 1.0))
        })
        .collect()
}

/// The point of an envelope a press at `(x, y)` takes hold of: the nearest within reach, and
/// of those that share a place the last, so that it can be pulled away.
pub fn envelope_grab(at: &[(f32, f32)], (x, y): (f32, f32)) -> Option<usize> {
    at.iter()
        .enumerate()
        .map(|(i, q)| (i, (q.0 - x).hypot(q.1 - y)))
        .filter(|(_, d)| *d < 14.0)
        .min_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
        .map(|(i, _)| i)
}

/// A point `(time, level)` of `points` moved by `(dx, dy)` points in a box `width` by `height`.
pub fn envelope_move(
    points: &[(f32, f32)],
    i: usize,
    (dx, dy): (f32, f32),
    (width, height): (f32, f32),
) -> Option<(f32, f32)> {
    let total: f32 = points.iter().map(|p| p.0).sum::<f32>().max(1.0);
    let (time, level) = *points.get(i)?;
    Some((
        (time + dx / width * total).clamp(0.0, 10.0),
        (level - dy / height).clamp(0.0, 1.0),
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

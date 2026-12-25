//! Where the picture's beats, bar numbers and tempo curve are.
use super::{CURVE_H, WAVE_H};
use crate::smart_tempo_beats::Beats;

/// The picture: `secs` seconds across `width` from `left`, the waveform from `top` and the
/// tempo curve under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub secs: f64,
}

/// A beat's line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarMark {
    pub x: f32,
    /// The bar it starts, counted from 1; `None` for another beat.
    pub bar: Option<usize>,
    /// Before the first downbeat.
    pub upbeat: bool,
}

/// The tempo curve: a flat step for each stretch between two beats.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub points: Vec<(f32, f32)>,
    /// The lowest and highest tempo, in BPM.
    pub low: f64,
    pub high: f64,
}

impl Layout {
    pub fn x(&self, secs: f64) -> f32 {
        self.left + (secs / self.secs) as f32 * self.width
    }

    pub fn secs_at(&self, x: f32) -> f64 {
        f64::from((x - self.left) / self.width) * self.secs
    }

    pub fn wave_bottom(&self) -> f32 {
        self.top + WAVE_H
    }

    pub fn bottom(&self) -> f32 {
        self.top + WAVE_H + CURVE_H
    }

    /// The lines of the beats between `from` and `to`, with `num` beats in a bar.
    pub fn marks(&self, beats: &Beats, num: usize, from: f32, to: f32) -> Vec<BarMark> {
        beats
            .scaled()
            .iter()
            .enumerate()
            .filter_map(|(k, b)| {
                let x = self.x(*b);
                let counted = k.checked_sub(beats.downbeat);
                // A little room to the left for the number of a bar just out of view.
                (x >= from - 40.0 && x <= to).then_some(BarMark {
                    x,
                    bar: counted
                        .filter(|c| c % num.max(1) == 0)
                        .map(|c| c / num.max(1) + 1),
                    upbeat: counted.is_none(),
                })
            })
            .collect()
    }

    /// The tempo curve, with the stretches between `from` and `to`.
    pub fn curve(&self, beats: &Beats, from: f32, to: f32) -> Option<Curve> {
        let curve = beats.curve();
        if curve.is_empty() {
            return None;
        }
        let low = curve.iter().map(|x| x.1).fold(f64::MAX, f64::min);
        let high = curve.iter().map(|x| x.1).fold(0.0, f64::max);
        let (floor, ceil) = (low - 5.0, high + 5.0);
        let y = |bpm: f64| {
            self.bottom() - 4.0 - ((bpm - floor) / (ceil - floor)) as f32 * (CURVE_H - 8.0)
        };
        let ends = beats.edited();
        let mut points = Vec::new();
        for (i, (at, bpm)) in curve.iter().enumerate() {
            let end = ends.get(i + 1).copied().unwrap_or(*at);
            let (a, b) = (self.x(*at), self.x(end));
            if b < from || a > to {
                continue;
            }
            points.push((a, y(*bpm)));
            points.push((b, y(*bpm)));
        }
        Some(Curve { points, low, high })
    }
}

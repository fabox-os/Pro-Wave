//! Where the waveform is on screen: its scale, the bar lines of its ruler and the loudness of
//! each column of points.
use crate::flex_edit;
pub use crate::model::Project;

/// The widest a waveform is laid out, in points: a very long file at a high zoom is not
/// wider.
const WIDEST: f32 = 200_000.0;

/// Where the waveform is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    /// Where second 0 of the file is (left of what is seen when scrolled).
    pub left: f32,
    pub top: f32,
    pub bottom: f32,
    /// The width of the whole file.
    pub width: f32,
    /// Points per second.
    pub pps: f64,
}

impl Wave {
    pub fn x(&self, secs: f64) -> f32 {
        self.left + (secs * self.pps) as f32
    }

    pub fn secs(&self, x: f32) -> f64 {
        f64::from(x - self.left) / self.pps.max(1e-9)
    }
}

/// How wide a file of `total` seconds is at `zoom` points a second (0 fits it) in a view
/// `visible` points wide, and the points a second that makes.
pub fn fit(zoom: f32, visible: f32, total: f64) -> (f32, f64) {
    let whole = f64::from(visible) / total;
    let pps = if zoom > 0.0 {
        f64::from(zoom).max(whole)
    } else {
        whole
    };
    let width = ((total * pps) as f32).min(WIDEST);
    (width, f64::from(width) / total)
}

/// A bar of the song under the file.
#[derive(Clone, Debug, PartialEq)]
pub struct BarLine {
    pub x: f32,
    /// As the ruler writes it, from 1.
    pub number: u32,
    /// The beats inside it, where there is room for them.
    pub beats: Vec<f32>,
}

/// The bars under region `(t, r)`'s file whose lines are between `from` and `to`, and the one
/// before them.
pub fn bars(p: &Project, (t, r): (usize, usize), view: &Wave, from: f32, to: f32) -> Vec<BarLine> {
    let Some(a) = flex_edit::audio_of(p, t, r) else {
        return Vec::new();
    };
    let map = p.tempo_map();
    let origin = map.seconds_at(flex_edit::file_origin(p, t, r));
    let total = a.file.duration_secs();
    let seen = view.secs(from).clamp(0.0, total);
    let first = p
        .beats_to_bar(map.beat_at(origin + seen).max(0.0))
        .floor()
        .max(0.0) as u32;
    let mut out = Vec::new();
    for bar in first..first.saturating_add(4096) {
        let beat = p.bar_to_beats(f64::from(bar));
        let secs = map.seconds_at(beat) - origin;
        let x = view.x(secs);
        if secs > total || x > to {
            break;
        }
        let beats = (1..p.bar_len(bar).ceil() as u32)
            .filter_map(|k| {
                let at = view.x(map.seconds_at(beat + f64::from(k)) - origin);
                ((at - x) / k as f32 > 12.0).then_some(at)
            })
            .collect();
        out.push(BarLine {
            x,
            number: bar + 1,
            beats,
        });
    }
    out
}

/// The loudest lows and highs of the peaks under the point starting at `x`.
pub fn column(peaks: &[(f32, f32)], view: &Wave, x: f32) -> (f32, f32) {
    let n = peaks.len();
    if n == 0 {
        return (0.0, 0.0);
    }
    let per_point = n as f32 / view.width.max(1.0);
    let lo = (((x - view.left) * per_point).max(0.0) as usize).min(n - 1);
    let hi = (((x + 1.0 - view.left) * per_point).ceil() as usize).clamp(lo + 1, n);
    peaks[lo..hi]
        .iter()
        .fold((0.0f32, 0.0f32), |(a, b), (l, h)| (a.min(*l), b.max(*h)))
}

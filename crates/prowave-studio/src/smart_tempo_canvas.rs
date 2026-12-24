//! The picture of the Smart Tempo Editor: the waveform with the beats over it, edited with the
//! pointer, and the tempo curve under it.
use crate::smart_tempo_beats::Beats;

mod layout;
pub use layout::{BarMark, Curve, Layout};

/// How near the pointer has to be to take hold of a beat, in points.
pub const GRAB: f32 = 5.0;
/// The height of the waveform.
pub const WAVE_H: f32 = 110.0;
/// The height of the tempo curve's band under it.
pub const CURVE_H: f32 = 40.0;

/// Where the picture is scrolled and what is selected in it.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct CanvasView {
    /// The time at the left edge, in seconds into the file.
    pub left: f64,
    /// How many seconds the picture showed when it was last drawn.
    pub visible: f64,
    /// The stretch the selection commands chose.
    pub selection: Option<(f64, f64)>,
    /// The beat being dragged.
    pub drag: Option<usize>,
}

impl CanvasView {
    /// How wide the picture of `secs` seconds is at `zoom` points a second (0 fits) in a view
    /// `shown` points wide; notes how much of it is in view and keeps the scroll inside it.
    /// Returns the width and how far it is scrolled, in points.
    pub fn fit(&mut self, zoom: f32, shown: f32, secs: f64) -> (f32, f32) {
        let width = if zoom > 0.0 {
            ((secs * f64::from(zoom)) as f32).clamp(shown, 100_000.0)
        } else {
            shown
        };
        self.visible = secs * f64::from((shown / width).min(1.0));
        self.left = self.left.clamp(0.0, (secs - self.visible).max(0.0));
        (width, (self.left / secs) as f32 * width)
    }

    /// The picture was scrolled to `offset` points of its `width`.
    pub fn scrolled(&mut self, offset: f32, width: f32, secs: f64) {
        self.left = f64::from(offset / width.max(1.0)) * secs;
    }
}

/// The beat whose line is within reach of the point at `x`.
pub fn hit(beats: &Beats, at: &Layout, x: f32) -> Option<usize> {
    beats
        .scaled()
        .iter()
        .enumerate()
        .map(|(i, b)| (i, (at.x(*b) - x).abs()))
        .filter(|(_, d)| *d <= GRAB)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// A drag begins where the button went down.
pub fn drag_start(beats: &Beats, view: &mut CanvasView, at: &Layout, origin_x: f32) {
    view.drag = hit(beats, at, origin_x);
}

/// The drag went on to `x`.
pub fn drag_to(beats: &mut Beats, view: &CanvasView, at: &Layout, x: f32) {
    if let Some(i) = view.drag {
        beats.move_to(i, at.secs_at(x));
    }
}

/// A click that moved nothing: with the secondary button, or the second of two.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Click {
    pub secondary: bool,
    pub double: bool,
}

/// A click at `x`: adds a beat, deletes one (right) or makes one the downbeat (double).
pub fn click(
    beats: &mut Beats,
    view: &mut CanvasView,
    at: &Layout,
    x: f32,
    click: Click,
    num: usize,
) {
    let on = hit(beats, at, x);
    if click.double {
        if let Some(i) = on {
            beats.set_downbeat(i, num);
        }
    } else if !click.secondary && on.is_none() {
        view.selection = None;
        beats.add(at.secs_at(x));
    } else if click.secondary {
        if let Some(i) = on {
            beats.remove(i);
        }
    }
}

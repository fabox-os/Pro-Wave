//! Positions along the song in the Tracks area: the Snap setting as it applies to a frame, and
//! what the drags measure with it.
use super::{snap_to, TracksView};
use crate::model::{Project, SigOwned};

/// The shortest region the Pencil draws, in bars (a 16th note of a 4/4 bar).
pub const PENCIL_MIN_BARS: f32 = 1.0 / 16.0;

/// Fade tool steps per quarter note (1/16 notes, as the Inspector's fades).
const FADE_STEPS_PER_BEAT: f64 = 4.0;

/// The Snap grid at one zoom: what every drag snaps with.
pub struct Grid {
    step: f64,
    /// Snapping to bars follows the signature, so it goes to the nearest bar line.
    bars: bool,
    sigs: SigOwned,
}

impl Grid {
    /// The grid for lanes `beat_px` points per quarter note wide whose left edge is at the beat
    /// `left`.
    pub fn new(p: &Project, v: &TracksView, beat_px: f32, left: f64) -> Self {
        let bpb = p.bar_len(0);
        let unit = p.beat_unit_at(left);
        Self {
            step: v.mooring.step(v.snap, beat_px, bpb, unit),
            bars: v.mooring.snaps_to_bars(v.snap, beat_px, unit),
            sigs: p.sigs().to_owned(),
        }
    }

    pub fn snap(&self, beat: f64) -> f64 {
        if self.bars {
            self.sigs.as_ref().nearest_bar_line(beat)
        } else {
            snap_to(beat, self.step)
        }
    }
}

/// Beat under screen x `x` while dragging the playhead (never before the start of the song).
pub fn playhead_beat(x: f32, lanes_left: f32, scroll_x: f32, beat_px: f32) -> f64 {
    ((x - lanes_left + scroll_x) / beat_px.max(1e-3)).max(0.0) as f64
}

/// The fade (in quarter notes) the Fade tool sets when dragged to `at`, for a region that
/// starts at `start` and is `len` long: from its start for a fade in, from its end for a fade
/// out; in 1/16 notes and never longer than the region.
pub fn fade_for_drag(at: f64, start: f64, len: f64, fade_in: bool) -> f32 {
    let raw = if fade_in {
        at - start
    } else {
        start + len - at
    };
    ((raw * FADE_STEPS_PER_BEAT).round().max(0.0) / FADE_STEPS_PER_BEAT).min(len) as f32
}

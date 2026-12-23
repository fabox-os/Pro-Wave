//! Where the rows of the Tracks area lie: each track's row, and in it the rows of an opened take
//! folder and of the inactive track alternatives.
use crate::model::{Project, Track};

/// Height of one take's row in an opened take folder.
pub const TAKE_ROW_H: f32 = 22.0;
/// Height of one row of an inactive track alternative.
pub const ALTERNATIVE_LANE_H: f32 = 22.0;
/// The yellow header of a take folder.
pub const FOLDER_HEAD_H: f32 = 14.0;
/// The width of the triangle that opens a take folder, at the left of its header.
pub const FOLDER_TOGGLE_W: f32 = 16.0;

/// The extra height of a track's row for its listed versions.
pub fn alternatives_height(t: &Track) -> f32 {
    if t.extra.show_alternatives {
        t.extra.alternatives.len() as f32 * ALTERNATIVE_LANE_H
    } else {
        0.0
    }
}

/// Extra height a track's row needs for its opened take folders (one row per take) and its
/// listed alternatives.
pub fn take_rows_height(t: &Track) -> f32 {
    t.regions
        .iter()
        .filter_map(|r| r.folder.as_ref())
        .filter(|f| f.open)
        .map(|f| f.takes.len() as f32 * TAKE_ROW_H)
        .fold(0.0, f32::max)
        + alternatives_height(t)
}

/// The height of track `i`'s row at the vertical zoom `row_h`: nothing when it is folded away.
pub fn row_height(p: &Project, i: usize, row_h: f32) -> f32 {
    match p.tracks.get(i) {
        Some(t) if !p.row_hidden(i) => (row_h * t.height).round().max(1.0) + take_rows_height(t),
        _ => 0.0,
    }
}

/// `(top, height)` of every track row in points, from the top of the first track (unscrolled):
/// the global track zoom `row_h` times each track's own height factor.
pub fn row_layout(p: &Project, row_h: f32) -> Vec<(f32, f32)> {
    let mut top = 0.0;
    (0..p.tracks.len())
        .map(|i| {
            // Folded and hidden tracks take no room (every loop over the rows skips them).
            let h = row_height(p, i, row_h);
            let row = (top, h);
            top += h;
            row
        })
        .collect()
}

/// Index of the track row containing `y` (same origin as [`row_layout`]).
pub fn row_at(rows: &[(f32, f32)], y: f32) -> Option<usize> {
    rows.iter().position(|&(top, h)| y >= top && y < top + h)
}

/// Where the row of take number `take` (0 = first take) of `takes` begins under a folder whose
/// own rectangle ends at `bottom`: the latest take is on top, as in Logic.
pub fn take_row_top(bottom: f32, takes: usize, take: usize) -> f32 {
    bottom + 1.0 + takes.saturating_sub(take + 1) as f32 * TAKE_ROW_H
}

/// The lane band of a track stack: the span, in quarter notes, of the regions of the tracks
/// inside it. `None` when none of them has a region.
pub fn stack_band(p: &Project, i: usize) -> Option<(f64, f64)> {
    let end = p.folder_end(i);
    let mut span: Option<(f64, f64)> = None;
    for t in &p.tracks[i + 1..end] {
        for r in &t.regions {
            let (a, b) = (p.region_start_beats(r), p.region_end_beats(r));
            span = Some(span.map_or((a, b), |(x, y)| (x.min(a), y.max(b))));
        }
    }
    span
}

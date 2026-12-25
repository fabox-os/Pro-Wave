//! What the Score Editor keeps between frames, where its staves are and the notation of each
//! lane, laid out again only when something changed.
use super::lanes::{lane_notes, Lane};
use super::layout::*;
use super::{Staff, HALF, SPACE};
pub use crate::model::Project;
use crate::score_engrave::{beat_groups, bottom_step, engrave, Engraving};
use std::sync::Arc;

/// The height of a lane (a grand staff with its room above and below) under another.
pub const LANE_H: f32 = 200.0;
/// The space above the treble staff of a lane.
pub const HEAD: f32 = 40.0;
/// The height of the ruler at the head of a page.
pub const RULER_H: f32 = 16.0;

/// Where the staves are: the y of the bottom line of each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Staves {
    pub treble_bottom: f32,
    pub bass_bottom: f32,
}

impl Staves {
    /// The staves of a lane whose top is at `top`.
    pub fn at(top: f32) -> Self {
        let treble_bottom = top + HEAD + 4.0 * SPACE;
        Self {
            treble_bottom,
            bass_bottom: treble_bottom + 70.0 + 4.0 * SPACE,
        }
    }

    pub fn y(&self, staff: Staff, step: i32) -> f32 {
        let bottom = match staff {
            Staff::Treble => self.treble_bottom,
            Staff::Bass => self.bass_bottom,
        };
        bottom - (step - bottom_step(staff)) as f32 * HALF
    }

    /// The staff and step a point is nearest to.
    pub fn step_at(&self, y: f32) -> (Staff, i32) {
        // Between the staves the lower one of the two owns the middle.
        let middle = (self.treble_bottom + self.bass_bottom - 4.0 * SPACE) / 2.0;
        let staff = if y < middle {
            Staff::Treble
        } else {
            Staff::Bass
        };
        let bottom = match staff {
            Staff::Treble => self.treble_bottom,
            Staff::Bass => self.bass_bottom,
        };
        (
            staff,
            bottom_step(staff) + ((bottom - y) / HALF).round() as i32,
        )
    }
}

/// The start of every bar of the region and, last, its end, in beats from its start.
pub fn bar_lines(p: &Project, origin: f64, len: f64) -> Vec<f32> {
    let mut v: Vec<f32> = vec![0.0];
    v.extend(
        p.bars_in(origin, origin + len)
            .into_iter()
            .map(|b| (b.start - origin) as f32)
            .filter(|s| *s > EPS && f64::from(*s) < len - 1e-6),
    );
    v.push(len as f32);
    v
}

/// The notation of a lane, laid out again only when something changed.
pub fn written(p: &Project, view: &mut ScoreView, lane: Lane, fifths: i8) -> Arc<Written> {
    let region = &p.tracks[lane.ti].regions[lane.ri];
    let origin = p.region_start_beats(region);
    let bars = bar_lines(p, origin, p.region_len_beats(region));
    let first = p.beats_to_bar(origin).floor().max(0.0) as u32;
    let groups = beat_groups(&bars, |i| p.signature_of_bar(first + i as u32));
    let (notes, index) = lane_notes(p, lane);
    let print = fingerprint(&notes, &bars, fifths) ^ groups.len() as u64 ^ index.len() as u64;
    if let Some((_, seen, written)) = view.cache.iter().find(|c| c.0 == lane) {
        if *seen == print {
            return written.clone();
        }
    }
    let mut items = layout(&notes, &bars, fifths);
    let engraving = engrave(&items, &bars, &groups);
    for item in &mut items {
        if let Item::Note(n) = item {
            n.note = index.get(n.note).copied().unwrap_or(0);
        }
    }
    let written = Arc::new(Written { items, engraving });
    view.cache.retain(|c| c.0 != lane);
    view.cache.push((lane, print, written.clone()));
    written
}

/// What the editor remembers between frames.
pub struct ScoreView {
    pub beat_px: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    /// The layout of each lane on show, and what it was made from.
    pub cache: Vec<(Lane, u64, Arc<Written>)>,
    /// The note whose length is being edited, in region `.0`.
    pub selected: Option<((usize, usize), usize)>,
    /// The pages of the last page view drawn.
    pub pages: usize,
}

/// The written notes and rests of a lane and how they are engraved. The items name the notes
/// by their index in the region.
pub struct Written {
    pub items: Vec<Item>,
    pub engraving: Engraving,
}

/// The narrowest and widest a beat can be zoomed to, in points.
pub const BEAT_PX: (f32, f32) = (20.0, 200.0);

impl Default for ScoreView {
    fn default() -> Self {
        Self {
            beat_px: 56.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            cache: Vec::new(),
            selected: None,
            pages: 1,
        }
    }
}

/// The size of a page in page view, and the gap between pages.
pub const PAGE_H: f32 = 842.0;

pub const PAGE_GAP: f32 = 24.0;

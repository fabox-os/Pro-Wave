//! The Score Editor on screen: the staves, the pages and the pointer.
use super::lanes::Lane;
use super::layout::*;
use crate::score_engrave::Engraving;
use std::sync::Arc;

/// The height of a lane (a grand staff with its room above and below) under another.
pub const LANE_H: f32 = 200.0;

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

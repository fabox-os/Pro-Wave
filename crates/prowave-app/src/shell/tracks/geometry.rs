//! Where things lie in the lanes and what is under a point of them. The coordinates are the
//! song's: points from its start and from the top of the first track, before any scrolling.

use prowave_document::model::Project;
use prowave_studio::session::Session;
use prowave_studio::tracks_area::{
    alternatives_height, row_at, row_layout, take_row_top, take_rows_height, ALTERNATIVE_LANE_H,
    FOLDER_HEAD_H, FOLDER_TOGGLE_W, TAKE_ROW_H,
};

use super::beat_width;
use crate::shell::canvas::Area;

/// How far above and below the lower edge of a track its height can be dragged.
pub(super) const EDGE_GRIP: f32 = 3.0;
/// How far from a region's left or right end that end is taken.
pub(super) const RESIZE_GRIP: f32 = 6.0;
/// Width of the loop handle at the end of a region or of its loop.
const LOOP_GRIP: f32 = 5.0;

/// The part of a region under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell) enum Part {
    Body,
    /// The upper half of the right end: dragging it loops the region.
    Loop,
    /// The left end.
    Left,
    /// The lower half of the right end.
    Right,
}

/// What is under a point of the lanes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    /// The lower edge of a track.
    Edge(usize),
    /// An inactive track alternative: track and place among them.
    Alternative(usize, usize),
    /// The triangle of a take folder.
    TakeToggle(usize, usize),
    /// A row of an opened take folder: track, region and take.
    TakeRow(usize, usize, usize),
    Region(usize, usize, Part),
    /// An empty stretch, of a track's row when there is one there.
    Lane(Option<usize>),
}

pub(super) struct Geo {
    /// Points in a quarter note.
    pub ppb: f32,
    /// Top and height of every track's row; nothing high when folded away.
    pub rows: Vec<(f32, f32)>,
}

impl Geo {
    pub fn new(session: &Session) -> Self {
        Self {
            ppb: beat_width(session),
            rows: row_layout(&session.project, session.ui.tracks.row_h),
        }
    }

    pub fn x_of(&self, beat: f64) -> f32 {
        beat as f32 * self.ppb
    }

    pub fn beat_of(&self, x: f32) -> f64 {
        f64::from(x / self.ppb).max(0.0)
    }

    pub fn row_at(&self, y: f32) -> Option<usize> {
        row_at(&self.rows, y)
    }

    /// The height of all the rows.
    pub fn height(&self) -> f32 {
        self.rows.last().map_or(0.0, |&(top, h)| top + h)
    }

    /// The part of track `t`'s row its regions lie in.
    pub fn base_height(&self, p: &Project, t: usize) -> f32 {
        self.rows[t].1 - take_rows_height(&p.tracks[t])
    }

    /// The whole rectangle of region `r` of track `t`.
    pub fn region(&self, p: &Project, t: usize, r: usize) -> Area {
        let region = &p.tracks[t].regions[r];
        let start = p.region_start_beats(region);
        let (top, _) = self.rows[t];
        let x = self.x_of(start);
        Area::new(
            x,
            top + 1.0,
            self.x_of(start + p.region_len_beats(region)) - x,
            self.base_height(p, t) - 2.0,
        )
    }

    /// The row of take `take` of the opened folder at region `full`.
    pub fn take_row(full: Area, takes: usize, take: usize) -> Area {
        Area::new(
            full.x,
            take_row_top(full.bottom(), takes, take),
            full.w,
            TAKE_ROW_H - 2.0,
        )
    }

    /// Lane `k` of the track alternatives listed at the bottom of track `t`'s row.
    pub fn alternative(&self, p: &Project, t: usize, k: usize, width: f32) -> Area {
        let (top, height) = self.rows[t];
        let first = top + height - alternatives_height(&p.tracks[t]);
        Area::new(
            0.0,
            first + k as f32 * ALTERNATIVE_LANE_H,
            width,
            ALTERNATIVE_LANE_H - 1.0,
        )
    }

    /// What is at (`x`, `y`). The last drawn wins, so the regions are asked last first.
    pub fn hit(&self, p: &Project, x: f32, y: f32) -> Hit {
        for (t, &(top, h)) in self.rows.iter().enumerate() {
            if h > 0.0 && (y - (top + h)).abs() <= EDGE_GRIP {
                return Hit::Edge(t);
            }
        }
        let Some(t) = self.row_at(y) else {
            return Hit::Lane(None);
        };
        let Some(track) = p.tracks.get(t) else {
            return Hit::Lane(None);
        };
        if track.extra.show_alternatives {
            for k in 0..track.extra.alternatives.len() {
                if self.alternative(p, t, k, f32::MAX).contains(x, y) {
                    return Hit::Alternative(t, k);
                }
            }
        }
        for r in (0..track.regions.len()).rev() {
            let full = self.region(p, t, r);
            let region = &track.regions[r];
            // The loop handle sits at the end of the repeats.
            let loop_end = self.x_of(p.region_loop_end_beats(region));
            if x >= loop_end - LOOP_GRIP && x < loop_end && y >= full.y && y < full.y + full.h / 2.0
            {
                return Hit::Region(t, r, Part::Loop);
            }
            if let Some(folder) = &region.folder {
                let toggle = Area::new(full.x, full.y, FOLDER_TOGGLE_W, FOLDER_HEAD_H);
                if toggle.contains(x, y) {
                    return Hit::TakeToggle(t, r);
                }
                if folder.open {
                    let n = folder.takes.len();
                    if let Some(take) = (0..n).find(|&k| Self::take_row(full, n, k).contains(x, y))
                    {
                        return Hit::TakeRow(t, r, take);
                    }
                }
            }
            if full.contains(x, y) {
                let grip = RESIZE_GRIP.min(full.w / 4.0);
                let part = if x < full.x + grip {
                    Part::Left
                } else if x >= full.right() - grip {
                    Part::Right
                } else {
                    Part::Body
                };
                return Hit::Region(t, r, part);
            }
        }
        Hit::Lane(Some(t))
    }
}

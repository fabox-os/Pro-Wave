//! How the score is cut into systems and pages, and where a beat is on them.
use super::lanes::Lane;
use super::view::{Project, LANE_H, PAGE_GAP, PAGE_H, RULER_H};
use super::{BAR_GAP, CLEF_W};
use crate::piano_roll::Area;

/// One line of music on screen: the beats `from..to` of the region on show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct System {
    pub top: f32,
    pub from: f32,
    pub to: f32,
    /// Where beat `from` is, and the clefs' left edge.
    pub left: f32,
    pub x0: f32,
    pub scroll: bool,
}

/// What every system of the frame is drawn with.
pub struct Frame {
    pub body: Area,
    pub beat_px: f32,
    pub fifths: i8,
    pub lanes: Vec<Lane>,
    /// The start of the region on show, in the song.
    pub origin: f64,
}

/// The room before the first note: the key signature and the time signature.
pub fn lead(fifths: i8) -> f32 {
    14.0 + fifths.unsigned_abs() as f32 * 9.0 + 30.0 + BAR_GAP
}

/// The room from a system's left to the end of its key and time signature.
pub fn signature_w(fifths: i8) -> f32 {
    28.0 + fifths.unsigned_abs() as f32 * 9.0
}

/// The height of a page holding `lanes` grand staves a system, and the systems that fit it.
pub fn page_size(lanes: usize) -> (f32, usize) {
    let height = lanes.max(1) as f32 * LANE_H;
    let per_page = (((PAGE_H - RULER_H) / height) as usize).max(1);
    ((RULER_H + per_page as f32 * height).max(PAGE_H), per_page)
}

/// Splits the region's bars into systems of pages, returning the systems and the page count.
pub fn page_systems(f: &Frame, bars: &[f32], scroll_y: f32) -> (Vec<System>, usize) {
    let left = f.body.x + CLEF_W;
    let room = (f.body.w - CLEF_W - lead(f.fifths) - 20.0).max(f.beat_px);
    let mut lines: Vec<(f32, f32)> = Vec::new();
    for w in bars.windows(2) {
        match lines.last_mut() {
            Some(line) if (w[1] - line.0) * f.beat_px <= room => line.1 = w[1],
            _ => lines.push((w[0], w[1])),
        }
    }
    let height = f.lanes.len().max(1) as f32 * LANE_H;
    let (page_h, per_page) = page_size(f.lanes.len());
    let systems = lines
        .iter()
        .enumerate()
        .map(|(i, &(from, to))| {
            let page = (i / per_page) as f32;
            let top =
                f.body.y + page * (page_h + PAGE_GAP) + RULER_H + (i % per_page) as f32 * height
                    - scroll_y;
            System {
                top,
                from,
                to,
                left,
                x0: left + lead(f.fifths),
                scroll: false,
            }
        })
        .collect();
    (systems, lines.len().div_ceil(per_page).max(1))
}

impl Frame {
    pub fn x_of(&self, sys: &System, beat: f32) -> f32 {
        sys.x0 + (beat - sys.from) * self.beat_px
    }

    pub fn beat_at(&self, sys: &System, x: f32) -> f32 {
        sys.from + (x - sys.x0) / self.beat_px
    }

    /// Where the region of `lane` starts, in beats from the region on show.
    pub fn offset(&self, p: &Project, lane: Lane) -> f32 {
        let start = p.region_start_beats(&p.tracks[lane.ti].regions[lane.ri]);
        (start - self.origin) as f32
    }

    pub fn lane_top(&self, sys: &System, k: usize) -> f32 {
        sys.top + k as f32 * LANE_H
    }
}

/// The curves of the treble clef, in staff spaces from the G line: the tail below the staff,
/// the long stroke up to the top, the hump, the big loop round the G line and the small curl
/// inside it. Also what File > Print draws.
pub const TREBLE_CLEF: [[(f32, f32); 4]; 6] = [
    [(-0.9, 3.0), (-0.5, 3.9), (0.5, 3.8), (0.4, 2.6)],
    [(0.4, 2.6), (0.2, 0.0), (-0.4, -1.8), (0.1, -3.4)],
    [(0.1, -3.4), (0.6, -5.0), (1.4, -4.4), (1.0, -3.0)],
    [(1.0, -3.0), (0.4, -1.2), (-1.6, -0.2), (-1.4, 1.3)],
    [(-1.4, 1.3), (-1.0, 2.6), (1.6, 2.4), (1.3, 0.6)],
    [(1.3, 0.6), (1.0, -0.6), (-0.5, -0.7), (-0.3, 0.3)],
];

/// The curves of the bass clef, in staff spaces from the F line.
pub const BASS_CLEF: [[(f32, f32); 4]; 2] = [
    [(-0.7, 0.0), (0.0, -1.9), (2.0, -1.4), (1.8, 0.5)],
    [(1.8, 0.5), (1.5, 2.3), (0.4, 3.0), (-1.0, 3.8)],
];

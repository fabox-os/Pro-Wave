//! How the score is cut into systems and pages, and the staves under the notes.
use super::draw::*;
use super::lanes::Lane;
use super::layout::{signature_steps, EPS};
use super::view::{Staves, LANE_H, PAGE_GAP, PAGE_H, RULER_H};
use super::Staff;
use super::{BAR_GAP, CLEF_W, INK, SPACE, STAFF_INK};
use crate::i18n::trf;
use crate::model::Project;
use crate::widgets::TEXT_DIM;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Rect, Stroke};

/// One line of music on screen: the beats `from..to` of the region on show.
#[derive(Clone, Copy)]
pub(super) struct System {
    pub(super) top: f32,
    pub(super) from: f32,
    pub(super) to: f32,
    /// Where beat `from` is, and the clefs' left edge.
    pub(super) left: f32,
    pub(super) x0: f32,
    pub(super) scroll: bool,
}

/// What every system of the frame is drawn with.
pub(super) struct Frame {
    pub(super) body: Rect,
    pub(super) beat_px: f32,
    pub(super) fifths: i8,
    pub(super) lanes: Vec<Lane>,
    /// The start of the region on show, in the song.
    pub(super) origin: f64,
}

impl Frame {
    pub(super) fn x_of(&self, sys: &System, beat: f32) -> f32 {
        sys.x0 + (beat - sys.from) * self.beat_px
    }

    pub(super) fn beat_at(&self, sys: &System, x: f32) -> f32 {
        sys.from + (x - sys.x0) / self.beat_px
    }

    /// Where the region of `lane` starts, in beats from the region on show.
    pub(super) fn offset(&self, p: &Project, lane: Lane) -> f32 {
        let start = p.region_start_beats(&p.tracks[lane.ti].regions[lane.ri]);
        (start - self.origin) as f32
    }

    pub(super) fn lane_top(&self, sys: &System, k: usize) -> f32 {
        sys.top + k as f32 * LANE_H
    }
}

/// The room before the first note: the key signature and the time signature.
pub(super) fn lead(fifths: i8) -> f32 {
    14.0 + fifths.unsigned_abs() as f32 * 9.0 + 30.0 + BAR_GAP
}

/// Splits the region's bars into systems of pages, returning the systems and the page count.
pub(super) fn page_systems(f: &Frame, bars: &[f32], scroll_y: f32) -> (Vec<System>, usize) {
    let left = f.body.left() + CLEF_W;
    let room = (f.body.width() - CLEF_W - lead(f.fifths) - 20.0).max(f.beat_px);
    let mut lines: Vec<(f32, f32)> = Vec::new();
    for w in bars.windows(2) {
        match lines.last_mut() {
            Some(line) if (w[1] - line.0) * f.beat_px <= room => line.1 = w[1],
            _ => lines.push((w[0], w[1])),
        }
    }
    let height = f.lanes.len().max(1) as f32 * LANE_H;
    let per_page = (((PAGE_H - RULER_H) / height) as usize).max(1);
    let page_h = (RULER_H + per_page as f32 * height).max(PAGE_H);
    let systems = lines
        .iter()
        .enumerate()
        .map(|(i, &(from, to))| {
            let page = (i / per_page) as f32;
            let top = f.body.top()
                + page * (page_h + PAGE_GAP)
                + RULER_H
                + (i % per_page) as f32 * height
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

/// A thin ruler at the head of each page, with its number.
pub(super) fn page_rulers(g: &Painter, body: Rect, pages: usize, page_h: f32, scroll_y: f32) {
    for page in 0..pages {
        let top = body.top() + page as f32 * (page_h + PAGE_GAP) - scroll_y;
        if top > body.bottom() || top + RULER_H < body.top() {
            continue;
        }
        let ruler = Rect::from_min_size(pos2(body.left(), top), vec2(body.width(), RULER_H));
        g.rect_filled(ruler, 0.0, Color32::from_gray(0x3a));
        let mut x = ruler.left() + 10.0;
        let mut k = 0;
        while x < ruler.right() {
            let h = if k % 5 == 0 { 7.0 } else { 3.5 };
            g.line_segment(
                [pos2(x, ruler.bottom() - h), pos2(x, ruler.bottom())],
                Stroke::new(1.0, TEXT_DIM),
            );
            x += 10.0;
            k += 1;
        }
        g.text(
            ruler.right_center() - vec2(8.0, 0.0),
            Align2::RIGHT_CENTER,
            trf("Page {} of {}", &[&(page + 1), &pages]),
            FontId::proportional(10.0),
            INK,
        );
    }
}

/// The staves of one lane of one system with their clefs, signatures and bar lines.
pub(super) fn draw_staves(
    g: &Painter,
    gs: &Painter,
    p: &Project,
    f: &Frame,
    sys: &System,
    lay: &Staves,
    bars: &[f32],
) {
    let right = if sys.scroll {
        f.body.right()
    } else {
        (f.x_of(sys, sys.to) - BAR_GAP + 2.0).min(f.body.right())
    };
    let first = p.beats_to_bar(f.origin).floor().max(0.0) as u32;
    let bar = bars
        .partition_point(|b| *b <= sys.from + EPS)
        .saturating_sub(1);
    let (num, den) = p.signature_of_bar(first + bar as u32);
    for (staff, bottom) in [
        (Staff::Treble, lay.treble_bottom),
        (Staff::Bass, lay.bass_bottom),
    ] {
        for k in 0..5 {
            let y = bottom - k as f32 * SPACE;
            g.line_segment(
                [pos2(f.body.left() + 6.0, y), pos2(right, y)],
                Stroke::new(1.0, STAFF_INK),
            );
        }
        match staff {
            Staff::Treble => treble_clef(g, pos2(f.body.left() + 24.0, lay.y(staff, 39))),
            Staff::Bass => bass_clef(g, pos2(f.body.left() + 24.0, lay.y(staff, 33))),
        }
        // The signatures do not scroll: they stay at the left of the staff.
        let sig_x = sys.left + 6.0;
        for (i, step) in signature_steps(f.fifths, staff).into_iter().enumerate() {
            let at = pos2(sig_x + i as f32 * 9.0, lay.y(staff, step));
            if f.fifths > 0 {
                sharp(g, at);
            } else {
                flat(g, at);
            }
        }
        let tx = sig_x + f.fifths.unsigned_abs() as f32 * 9.0 + 12.0;
        for (text, y) in [
            (num.to_string(), bottom - 3.0 * SPACE),
            (den.to_string(), bottom - SPACE),
        ] {
            g.text(
                pos2(tx, y),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(17.0),
                INK,
            );
        }
    }
    g.line_segment(
        [
            pos2(f.body.left() + 6.0, lay.treble_bottom - 4.0 * SPACE),
            pos2(f.body.left() + 6.0, lay.bass_bottom),
        ],
        Stroke::new(2.0, STAFF_INK),
    );
    for (i, &b) in bars.iter().enumerate().take(bars.len().saturating_sub(1)) {
        if b < sys.from - EPS || b > sys.to - EPS {
            continue;
        }
        // A bar line stands clear of the notes of its first beat.
        let x = f.x_of(sys, b) - BAR_GAP;
        if x < sys.left - 2.0 || x > f.body.right() + 2.0 {
            continue;
        }
        for (top, bottom) in [
            (lay.treble_bottom - 4.0 * SPACE, lay.treble_bottom),
            (lay.bass_bottom - 4.0 * SPACE, lay.bass_bottom),
        ] {
            gs.line_segment([pos2(x, top), pos2(x, bottom)], Stroke::new(1.0, STAFF_INK));
        }
        gs.text(
            pos2(x + 3.0, lay.treble_bottom - 4.0 * SPACE - 14.0),
            Align2::LEFT_CENTER,
            format!("{}", i + 1),
            FontId::proportional(10.0),
            TEXT_DIM,
        );
    }
}

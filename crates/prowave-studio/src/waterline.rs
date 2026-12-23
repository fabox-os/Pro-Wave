//! Waterline, the Marquee tool of the Tracks area (Tool menu > Marquee Tool): a drag in the
//! lanes selects a stretch of time on one or more neighbouring tracks, on the Snap grid. What is
//! done with it:
//! - Delete removes the material inside it; regions that cross its edges are cut there first.
//! - Edit > Cut and Copy cut or copy that material (the pieces inside, as regions); Paste puts
//!   them at the playhead as it pastes regions.
//! - Split at Playhead with a marquee cuts the regions at both of its edges, and the pieces
//!   inside become the selected regions.
//! - Shift with the tool moves the nearer edge of the marquee (and takes in more tracks)
//!   instead of starting a new one; a click elsewhere in the lanes clears it.
//!
//! Regions that cannot be cut (reversed audio, a take folder) are left alone where they cross an
//! edge; ones wholly inside are removed, copied or selected.
pub use crate::model::Project;
use crate::model::Region;
use crate::tracks_area::TracksView;

/// A marquee: from `start` to `end` (quarter notes, `start < end`) on the tracks `first..=last`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Range {
    pub start: f64,
    pub end: f64,
    pub first: usize,
    pub last: usize,
}

impl Range {
    /// The range between two corners: (time, track) where a drag began and where it is now.
    pub fn between(a: (f64, usize), b: (f64, usize)) -> Self {
        Self {
            start: a.0.min(b.0),
            end: a.0.max(b.0),
            first: a.1.min(b.1),
            last: a.1.max(b.1),
        }
    }

    /// Whether it covers any time at all.
    pub fn is_empty(&self) -> bool {
        self.end - self.start < 1e-9
    }

    /// The corner a Shift-drag keeps: the edge further from the pointer, so the nearer one
    /// follows it, and the end track further from it.
    pub fn far_corner(&self, beat: f64, track: usize) -> (f64, usize) {
        let t = if track.abs_diff(self.first) >= track.abs_diff(self.last) {
            self.first
        } else {
            self.last
        };
        let b = if (beat - self.start).abs() > (beat - self.end).abs() {
            self.start
        } else {
            self.end
        };
        (b, t)
    }

    /// The tracks it covers that exist.
    fn tracks(&self, p: &Project) -> std::ops::Range<usize> {
        self.first.min(p.tracks.len())..(self.last + 1).min(p.tracks.len())
    }
}

/// The marquee and the drag that is making it.
#[derive(Default)]
pub struct State {
    pub range: Option<Range>,
    /// While a drag is in progress: the corner it is anchored at.
    pub anchor: Option<(f64, usize)>,
    /// A Shift-drag: the tracks the marquee had, which it keeps (it only takes in more).
    keep: Option<(usize, usize)>,
}

impl State {
    /// A drag (or a click) begins at `at`; with `adjust` (Shift) an existing marquee keeps its
    /// far corner and the near one follows the pointer.
    pub fn begin(&mut self, at: (f64, usize), adjust: bool) {
        let (anchor, keep) = match (adjust, self.range) {
            (true, Some(r)) => (r.far_corner(at.0, at.1), Some((r.first, r.last))),
            _ => (at, None),
        };
        self.anchor = Some(anchor);
        self.keep = keep;
        self.range = Some(Range::between(anchor, at));
    }

    /// The pointer is at `at`: the marquee reaches there from the anchor.
    pub fn drag(&mut self, at: (f64, usize)) {
        let Some(anchor) = self.anchor else {
            return;
        };
        let mut r = Range::between(anchor, at);
        if let Some((first, last)) = self.keep {
            r.first = r.first.min(first);
            r.last = r.last.max(last);
        }
        self.range = Some(r);
    }

    /// The button is let go. A click that moved nowhere clears the marquee.
    pub fn end(&mut self) {
        self.anchor = None;
        self.keep = None;
        if self.range.is_some_and(|r| r.is_empty()) {
            self.range = None;
        }
    }

    /// The marquee, when it covers some time.
    pub fn active(&self) -> Option<Range> {
        self.range.filter(|r| !r.is_empty())
    }
}

const EPS: f64 = 1e-6;

/// The indexes of the regions of track `t` that lie wholly inside `a..b`.
fn inside(p: &Project, t: usize, a: f64, b: f64) -> Vec<usize> {
    p.tracks[t]
        .regions
        .iter()
        .enumerate()
        .filter(|(_, r)| p.region_start_beats(r) >= a - EPS && p.region_end_beats(r) <= b + EPS)
        .map(|(i, _)| i)
        .collect()
}

/// Cuts every region of track `t` that crosses `a` or `b` there (where it can be cut). A cut
/// appends its right piece to the track, so the regions still to look at keep their indexes.
pub fn cut_at_edges(p: &mut Project, t: usize, a: f64, b: f64) {
    for ri in 0..p.tracks[t].regions.len() {
        if crate::region_edit::can_split_at_beat(p, t, ri, b) {
            crate::region_edit::split_region(p, t, ri, b);
        }
        if crate::region_edit::can_split_at_beat(p, t, ri, a) {
            crate::region_edit::split_region(p, t, ri, a);
        }
    }
}

/// Whether the marquee holds any material: a region inside it, or one crossing it.
pub fn has_material(p: &Project, v: &TracksView) -> bool {
    let Some(r) = v.marquee.active() else {
        return false;
    };
    r.tracks(p).any(|t| {
        p.tracks[t]
            .regions
            .iter()
            .any(|x| p.region_start_beats(x) < r.end - EPS && p.region_end_beats(x) > r.start + EPS)
    })
}

/// Delete with a marquee: removes the material inside it, cutting the regions that cross its
/// edges there. The marquee stays; no region is selected after. Returns whether anything
/// changed.
pub fn delete(p: &mut Project, v: &mut TracksView) -> bool {
    let Some(r) = v.marquee.active() else {
        return false;
    };
    let mut changed = false;
    for t in r.tracks(p) {
        cut_at_edges(p, t, r.start, r.end);
        for ri in inside(p, t, r.start, r.end).into_iter().rev() {
            p.tracks[t].regions.remove(ri);
            changed = true;
        }
    }
    v.clear_selection();
    p.song_rev += 1;
    changed
}

/// The material inside the marquee as regions (the pieces of the ones crossing its edges),
/// earliest first, without changing the project.
pub fn pieces(p: &Project, v: &TracksView) -> Vec<Region> {
    let Some(r) = v.marquee.active() else {
        return Vec::new();
    };
    let mut scratch = p.clone();
    let mut out = Vec::new();
    for t in r.tracks(&scratch) {
        cut_at_edges(&mut scratch, t, r.start, r.end);
        out.extend(
            inside(&scratch, t, r.start, r.end)
                .into_iter()
                .map(|ri| scratch.tracks[t].regions[ri].clone()),
        );
    }
    out.sort_by(|a, b| a.start_bar.total_cmp(&b.start_bar));
    out
}

/// Edit > Copy with a marquee: the material inside it goes to the clipboard. Returns whether
/// there was any.
pub fn copy(p: &Project, v: &TracksView, clip: &mut crate::region_edit::RegionClip) -> bool {
    let got = pieces(p, v);
    if got.is_empty() {
        return false;
    }
    *clip = got;
    true
}

/// Edit > Cut with a marquee: Copy, then Delete.
pub fn cut(p: &mut Project, v: &mut TracksView, clip: &mut crate::region_edit::RegionClip) {
    if copy(p, v, clip) {
        delete(p, v);
    }
}

/// Whether Split at Playhead with this marquee cuts anything.
pub fn can_split(p: &Project, v: &TracksView) -> bool {
    let Some(r) = v.marquee.active() else {
        return false;
    };
    r.tracks(p).any(|t| {
        (0..p.tracks[t].regions.len()).any(|ri| {
            crate::region_edit::can_split_at_beat(p, t, ri, r.start)
                || crate::region_edit::can_split_at_beat(p, t, ri, r.end)
        })
    })
}

/// Split at Playhead with a marquee: the regions on its tracks are cut at both of its edges, and
/// the pieces inside it are selected. Returns whether anything was cut.
pub fn split(p: &mut Project, v: &mut TracksView) -> bool {
    let Some(r) = v.marquee.active() else {
        return false;
    };
    if !can_split(p, v) {
        return false;
    }
    let mut picked = Vec::new();
    for t in r.tracks(p) {
        cut_at_edges(p, t, r.start, r.end);
        picked.extend(inside(p, t, r.start, r.end).into_iter().map(|ri| (t, ri)));
    }
    v.select_many(&picked);
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{Note, TrackKind};

    /// Two MIDI tracks; track 0 has a one-bar region at bars 1, 3 and 5 (beats 0, 8, 16), each
    /// with a note at its start; track 1 has one region from bar 1 to 6 (beats 0 to 20).
    fn rig() -> (Project, TracksView) {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        p.add_track(TrackKind::Instrument);
        for bar in [1.0, 3.0, 5.0] {
            let ri = p.add_empty_region(0, bar).unwrap();
            p.tracks[0].regions[ri].len_bars = 1.0;
            p.tracks[0].regions[ri].notes.push(Note {
                start: 0.0,
                len: 1.0,
                pitch: 60,
                vel: 100,
                ..Default::default()
            });
        }
        let long = p.add_empty_region(1, 1.0).unwrap();
        p.tracks[1].regions[long].len_bars = 5.0;
        (p, TracksView::default())
    }

    fn spans(p: &Project, t: usize) -> Vec<(f64, f64)> {
        let mut s: Vec<(f64, f64)> = p.tracks[t]
            .regions
            .iter()
            .map(|r| (p.region_start_beats(r), p.region_end_beats(r)))
            .collect();
        s.sort_by(|a, b| a.0.total_cmp(&b.0));
        s
    }

    #[test]
    fn a_range_is_the_rectangle_between_two_corners_and_shift_moves_the_nearer_edge() {
        let r = Range::between((6.0, 2), (2.0, 0));
        assert_eq!((r.start, r.end, r.first, r.last), (2.0, 6.0, 0, 2));
        assert!(!r.is_empty());
        assert!(Range::between((3.0, 0), (3.0, 0)).is_empty());
        // Shift-drag near the end keeps the start and the track furthest away.
        assert_eq!(r.far_corner(5.5, 2), (2.0, 0));
        let mut s = State::default();
        s.begin((2.0, 0), false);
        s.drag((6.0, 1));
        s.end();
        assert_eq!(s.active().map(|r| (r.start, r.end)), Some((2.0, 6.0)));
        s.begin((7.0, 1), true);
        s.drag((9.0, 1));
        s.end();
        let r = s.active().unwrap();
        assert_eq!((r.start, r.end), (2.0, 9.0));
        assert_eq!((r.first, r.last), (0, 1), "it keeps the tracks it had");
        // A click that moved nowhere clears it.
        s.begin((4.0, 0), false);
        s.end();
        assert!(s.active().is_none() && s.range.is_none());
    }

    #[test]
    fn delete_removes_the_material_inside_and_cuts_the_regions_that_cross_the_edges() {
        let (mut p, mut v) = rig();
        // 10 to 20 on track 1 only: the long region is cut at both edges, its middle goes.
        v.marquee.range = Some(Range::between((4.0, 1), (12.0, 1)));
        assert!(delete(&mut p, &mut v));
        assert_eq!(spans(&p, 1), vec![(0.0, 4.0), (12.0, 20.0)]);
        assert_eq!(spans(&p, 0).len(), 3, "track 0 is not in it");
        // Track 0: a range over its second region only.
        v.marquee.range = Some(Range::between((8.0, 0), (12.0, 0)));
        assert!(delete(&mut p, &mut v));
        assert_eq!(spans(&p, 0), vec![(0.0, 4.0), (16.0, 20.0)]);
    }

    #[test]
    fn copy_gives_the_pieces_inside_without_changing_the_project_and_cut_takes_them_out() {
        let (mut p, mut v) = rig();
        v.marquee.range = Some(Range::between((2.0, 0), (10.0, 0)));
        let mut clip = Vec::new();
        assert!(copy(&p, &v, &mut clip));
        let beats: Vec<f64> = clip.iter().map(|r| p.region_start_beats(r)).collect();
        assert_eq!(
            beats,
            vec![2.0, 8.0],
            "the tail of the first, the head of the second"
        );
        assert_eq!(spans(&p, 0).len(), 3, "copy changes nothing");
        cut(&mut p, &mut v, &mut clip);
        assert_eq!(spans(&p, 0), vec![(0.0, 2.0), (10.0, 12.0), (16.0, 20.0)]);
    }

    #[test]
    fn split_cuts_at_both_edges_and_selects_the_pieces_inside() {
        let (mut p, mut v) = rig();
        assert!(!can_split(&p, &v), "no marquee");
        v.marquee.range = Some(Range::between((4.0, 1), (12.0, 1)));
        assert!(can_split(&p, &v));
        assert!(split(&mut p, &mut v));
        assert_eq!(spans(&p, 1), vec![(0.0, 4.0), (4.0, 12.0), (12.0, 20.0)]);
        let sel = v.selection();
        assert_eq!(sel.len(), 1);
        let r = &p.tracks[sel[0].0].regions[sel[0].1];
        assert_eq!(
            (p.region_start_beats(r), p.region_end_beats(r)),
            (4.0, 12.0)
        );
        // The cut regions are whole afterwards: nothing left to cut at the same edges.
        assert!(!can_split(&p, &v));
        assert!(has_material(&p, &v));
    }
}

//! Undertow, the Drag modes of the Tracks area beyond Overlap and X-Fade (the **Drag** pop-up of
//! the Tracks area's menu bar): what happens to the other regions of a track when regions are
//! dropped on it (Pointer-tool drag), or deleted from it.
//!
//! - **No Overlap:** where two regions overlap after a drop, the earlier one is shortened so that
//!   it ends where the later one begins. Two regions that start at the same place are left as
//!   they are: neither is earlier.
//! - **Shuffle L:** the regions of the track close up to the left. A region taken away (moved off,
//!   or deleted) leaves no gap: the regions after it move left by its length. A region dropped in
//!   a gap starts where the region before it ends; dropped on the first half of a region it goes
//!   in front of it, on the second half behind it, and the regions from there on move right by
//!   its length (so two regions dragged over each other swap places).
//! - **Shuffle R:** the same, mirrored: regions before a region taken away move right by its
//!   length; a region dropped in a gap ends where the region after it starts, and the regions
//!   before it move left by its length, no further than the start of the song.
//!
//! Also here, whatever the Drag mode: Edit > Shuffle Left within Selection and Shuffle Right
//! within Selection ("remove the gaps between regions"): on each track, Shuffle Left leaves the
//! first selected region where it is and moves each later selected one to start where the
//! selected one before it ends; Shuffle Right leaves the last one where it is and moves each
//! earlier one to end where the selected one after it starts. Regions that are not selected do
//! not move and do not count.
pub use crate::model::Project;
use crate::tracks_area::DragMode;
use crate::tracks_area::TracksView;

const EPS: f64 = 1e-6;

/// Region `r` of track `t` starts at `beats`.
fn set_start(p: &mut Project, t: usize, r: usize, beats: f64) {
    p.tracks[t].regions[r].start_bar = p.beats_to_bar(beats.max(0.0)) as f32 + 1.0;
}

/// Region `r` of track `t` ends at `beats` (its start stays).
fn set_end(p: &mut Project, t: usize, r: usize, beats: f64) {
    let end_bar = p.beats_to_bar(beats) as f32 + 1.0;
    let reg = &mut p.tracks[t].regions[r];
    reg.len_bars = (end_bar - reg.start_bar).max(1.0 / 64.0);
}

/// Where region `r` of track `t` starts and ends (quarter notes).
fn span(p: &Project, t: usize, r: usize) -> (f64, f64) {
    let reg = &p.tracks[t].regions[r];
    (p.region_start_beats(reg), p.region_end_beats(reg))
}

/// Moves every region of track `t` not in `skip` that `pick` takes (by its start and end) by
/// `by` quarter notes.
fn shift(p: &mut Project, t: usize, skip: &[usize], by: f64, pick: impl Fn(f64, f64) -> bool) {
    for r in 0..p.tracks[t].regions.len() {
        if skip.contains(&r) {
            continue;
        }
        let (s, e) = span(p, t, r);
        if pick(s, e) {
            set_start(p, t, r, s + by);
        }
    }
}

/// The end of a drag of regions in Drag mode `mode`: `group` is each dragged region's track,
/// index and the start it had before the drag; the regions are where they were dropped.
pub fn after_drop(p: &mut Project, group: &[(usize, usize, f64)], mode: DragMode) {
    let landed: Vec<(usize, usize)> = group.iter().map(|&(t, r, _)| (t, r)).collect();
    let from: Vec<(usize, f64)> = group.iter().map(|&(t, _, s0)| (t, s0)).collect();
    after_drop_from(p, &from, &landed, mode);
}

/// [`after_drop`] for regions that may have changed tracks: `from` is the track each one left
/// and where it started there, `landed` where each one is now.
pub fn after_drop_from(
    p: &mut Project,
    from: &[(usize, f64)],
    landed: &[(usize, usize)],
    mode: DragMode,
) {
    match mode {
        DragMode::Overlap | DragMode::XFade => return,
        DragMode::NoOverlap => no_overlap(p, landed),
        DragMode::ShuffleL | DragMode::ShuffleR => {
            let right = mode == DragMode::ShuffleR;
            let left: Vec<(usize, f64, f64)> = from
                .iter()
                .zip(landed)
                .filter_map(|(&(t, s0), &(now, r))| {
                    let reg = p.tracks.get(now)?.regions.get(r)?;
                    Some((t, s0, p.region_len_beats(reg)))
                })
                .collect();
            close_gaps(p, &left, landed, right);
            insert(p, landed, right);
        }
    }
    p.song_rev += 1;
}

/// No Overlap: each landed region and the regions it overlaps on its track; the earlier of two
/// is shortened to where the later begins.
fn no_overlap(p: &mut Project, landed: &[(usize, usize)]) {
    for &(t, x) in landed {
        for o in 0..p.tracks[t].regions.len() {
            if o == x {
                continue;
            }
            let (xs, xe) = span(p, t, x);
            let (os, oe) = span(p, t, o);
            if os < xs - EPS && oe > xs + EPS {
                set_end(p, t, o, xs);
            } else if xs < os - EPS && xe > os + EPS {
                set_end(p, t, x, os);
            }
        }
        p.tracks[t].regions[x].params.crossfade = false;
    }
}

/// Shuffle: the places the regions were taken from close up. `left`: (track, start, length) of
/// each region before the drop.
fn close_gaps(p: &mut Project, left: &[(usize, f64, f64)], landed: &[(usize, usize)], right: bool) {
    let mut gone = left.to_vec();
    // Shuffle L: the latest first, so the regions after an earlier one are still after it when
    // it is done; Shuffle R: the earliest first.
    gone.sort_by(|a, b| a.1.total_cmp(&b.1));
    if !right {
        gone.reverse();
    }
    for (t, s0, len) in gone {
        let skip: Vec<usize> = landed.iter().filter(|l| l.0 == t).map(|l| l.1).collect();
        if right {
            shift(p, t, &skip, len, |_, e| e <= s0 + EPS);
        } else {
            shift(p, t, &skip, -len, |s, _| s >= s0 + len - EPS);
        }
    }
}

/// Shuffle: each landed region takes its place among the others on its track.
fn insert(p: &mut Project, landed: &[(usize, usize)], right: bool) {
    let mut order = landed.to_vec();
    order.sort_by(|a, b| span(p, a.0, a.1).0.total_cmp(&span(p, b.0, b.1).0));
    if right {
        order.reverse();
    }
    for (k, &(t, x)) in order.iter().enumerate() {
        // The landed regions still to place do not count yet.
        let skip: Vec<usize> = order[k..]
            .iter()
            .filter(|l| l.0 == t)
            .map(|l| l.1)
            .collect();
        let others: Vec<(f64, f64)> = (0..p.tracks[t].regions.len())
            .filter(|r| !skip.contains(r))
            .map(|r| span(p, t, r))
            .collect();
        let (xs, xe) = span(p, t, x);
        let len = xe - xs;
        if right {
            // Where its end lands: in a region, before or after it; in a gap, at the start of
            // the region that follows.
            let at = match others.iter().find(|&&(s, e)| s < xe - EPS && xe <= e + EPS) {
                Some(&(s, e)) if xe > (s + e) / 2.0 => e,
                Some(&(s, _)) => s,
                None => others
                    .iter()
                    .map(|o| o.0)
                    .filter(|&s| s >= xe - EPS)
                    .fold(f64::INFINITY, f64::min),
            };
            let at = if at.is_finite() { at } else { xe };
            // The regions before move left by its length, no further than the song's start.
            let earliest = others
                .iter()
                .filter(|o| o.1 <= at + EPS)
                .map(|o| o.0)
                .fold(f64::INFINITY, f64::min);
            let by = if earliest.is_finite() {
                len.min(earliest)
            } else {
                0.0
            };
            shift(p, t, &skip, -by, |_, e| e <= at + EPS);
            set_start(p, t, x, (at - len).max(0.0));
        } else {
            let at = match others.iter().find(|&&(s, e)| s - EPS <= xs && xs < e - EPS) {
                Some(&(s, e)) if xs < (s + e) / 2.0 => s,
                Some(&(_, e)) => e,
                None => others
                    .iter()
                    .map(|o| o.1)
                    .filter(|&e| e <= xs + EPS)
                    .fold(f64::NEG_INFINITY, f64::max),
            };
            let at = if at.is_finite() { at } else { xs };
            shift(p, t, &skip, len, |s, _| s >= at - EPS);
            set_start(p, t, x, at);
        }
        p.tracks[t].regions[x].params.crossfade = false;
    }
}

/// Delete in a Shuffle mode: before the regions `sel` are removed, the others on their tracks
/// move by each one's length to close its place (Shuffle L: the ones after it move left; Shuffle
/// R: the ones before it move right).
pub fn close_deleted(p: &mut Project, sel: &[(usize, usize)], mode: DragMode) {
    let right = match mode {
        DragMode::ShuffleL => false,
        DragMode::ShuffleR => true,
        _ => return,
    };
    let left: Vec<(usize, f64, f64)> = sel
        .iter()
        .filter(|&&(t, r)| p.tracks.get(t).is_some_and(|x| r < x.regions.len()))
        .map(|&(t, r)| {
            let (s, e) = span(p, t, r);
            (t, s, e - s)
        })
        .collect();
    close_gaps(p, &left, sel, right);
}

/// The selected regions of each track that has two or more, earliest first.
fn selected_runs(p: &Project, v: &TracksView) -> Vec<(usize, Vec<usize>)> {
    let mut out: Vec<(usize, Vec<usize>)> = Vec::new();
    for (t, r) in v.selection() {
        if p.tracks.get(t).is_none_or(|x| r >= x.regions.len()) {
            continue;
        }
        match out.iter_mut().find(|(ot, _)| *ot == t) {
            Some((_, rs)) => rs.push(r),
            None => out.push((t, vec![r])),
        }
    }
    out.retain(|(_, rs)| rs.len() > 1);
    for (t, rs) in &mut out {
        rs.sort_by(|&a, &b| span(p, *t, a).0.total_cmp(&span(p, *t, b).0));
    }
    out
}

/// Whether Shuffle Left / Right would move anything: some track has two selected regions with a
/// gap (or an overlap) between them.
pub fn can_shuffle(p: &Project, v: &TracksView) -> bool {
    selected_runs(p, v).iter().any(|(t, rs)| {
        rs.windows(2)
            .any(|w| (span(p, *t, w[1]).0 - span(p, *t, w[0]).1).abs() > EPS)
    })
}

/// Edit > Shuffle Left (`right` false) or Shuffle Right within Selection: the selected regions
/// of each track close up to the first (or the last) of them, in one step.
pub fn shuffle_selected(p: &mut Project, v: &TracksView, right: bool) {
    let runs = selected_runs(p, v);
    if runs.is_empty() {
        return;
    }
    for (t, rs) in runs {
        if right {
            for k in (0..rs.len() - 1).rev() {
                let next_start = span(p, t, rs[k + 1]).0;
                let (s, e) = span(p, t, rs[k]);
                set_start(p, t, rs[k], next_start - (e - s));
            }
        } else {
            for k in 1..rs.len() {
                let prev_end = span(p, t, rs[k - 1]).1;
                set_start(p, t, rs[k], prev_end);
            }
        }
    }
    p.song_rev += 1;
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    /// One instrument track with "A" bars 1-2, "B" bars 2-3 and "C" bars 5-6 (4/4); each region
    /// is one bar.
    fn project() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        for (name, bar) in [("A", 1.0), ("B", 2.0), ("C", 5.0)] {
            let ri = p.add_empty_region(0, bar).unwrap();
            p.tracks[0].regions[ri].len_bars = 1.0;
            p.tracks[0].regions[ri].name = name.into();
        }
        p
    }

    /// Each region of track 0 as (name, start bar, end bar), earliest first.
    fn places(p: &Project) -> Vec<(String, f32, f32)> {
        let mut out: Vec<(String, f32, f32)> = p.tracks[0]
            .regions
            .iter()
            .map(|r| (r.name.clone(), r.start_bar, r.start_bar + r.len_bars))
            .collect();
        out.sort_by(|a, b| a.1.total_cmp(&b.1));
        out
    }

    fn at(v: &[(&str, f32, f32)]) -> Vec<(String, f32, f32)> {
        v.iter().map(|&(n, s, e)| (n.to_string(), s, e)).collect()
    }

    /// Drops region `r` of track 0 `delta` quarter notes on, as the drag leaves it, then runs
    /// the Drag mode.
    fn drop_by(p: &mut Project, r: usize, delta: f64, mode: DragMode) {
        let s0 = p.region_start_beats(&p.tracks[0].regions[r]);
        set_start(p, 0, r, s0 + delta);
        after_drop(p, &[(0, r, s0)], mode);
    }

    #[test]
    fn overlap_and_xfade_leave_the_regions_as_dropped() {
        for mode in [DragMode::Overlap, DragMode::XFade] {
            let mut p = project();
            drop_by(&mut p, 2, -16.0, mode);
            assert_eq!(
                places(&p),
                at(&[("A", 1.0, 2.0), ("C", 1.0, 2.0), ("B", 2.0, 3.0)]),
                "C dropped on A: both stay",
            );
        }
    }

    #[test]
    fn no_overlap_shortens_the_earlier_of_two_that_overlap() {
        let mut p = project();
        // B (bars 2-3) is dragged half a bar left: it now starts at bar 1.5, inside A.
        drop_by(&mut p, 1, -2.0, DragMode::NoOverlap);
        assert_eq!(
            places(&p),
            at(&[("A", 1.0, 1.5), ("B", 1.5, 2.5), ("C", 5.0, 6.0)])
        );
        // Two regions that start at the same place stay as they are.
        let mut q = project();
        drop_by(&mut q, 1, -4.0, DragMode::NoOverlap);
        assert_eq!(
            places(&q),
            at(&[("A", 1.0, 2.0), ("B", 1.0, 2.0), ("C", 5.0, 6.0)])
        );
    }

    #[test]
    fn shuffle_left_closes_the_gap_a_region_leaves_and_puts_a_drop_in_a_gap_after_its_neighbour() {
        let mut p = project();
        // C is dragged away from the end and dropped in the gap between B and nothing (bar 4):
        // it starts where B ends.
        drop_by(&mut p, 2, -4.0, DragMode::ShuffleL);
        assert_eq!(
            places(&p),
            at(&[("A", 1.0, 2.0), ("B", 2.0, 3.0), ("C", 3.0, 4.0)])
        );
        // A is dragged far right: B and C close up to the left, and A lands behind them.
        let mut q = project();
        drop_by(&mut q, 0, 24.0, DragMode::ShuffleL);
        let got = places(&q);
        assert_eq!(got[0].0, "B");
        assert_eq!(got[0].1, 1.0, "B moved left by A's length");
        assert_eq!(got.last().unwrap().0, "A");
    }

    #[test]
    fn shuffle_right_puts_a_region_before_the_next_one_and_deleting_moves_the_earlier_ones_right() {
        // A is dragged to the far right: nothing is after it, so it ends there, and B and C
        // (which were after it) stay.
        let mut p = project();
        drop_by(&mut p, 0, 28.0, DragMode::ShuffleR);
        let got = places(&p);
        assert_eq!(got.last().unwrap().0, "A");
        // C dropped on the second half of B ends where the next region starts.
        let mut q = project();
        drop_by(&mut q, 2, -10.0, DragMode::ShuffleR);
        let c = q.tracks[0].regions.iter().find(|r| r.name == "C").unwrap();
        let b = q.tracks[0].regions.iter().find(|r| r.name == "B").unwrap();
        assert!(c.start_bar + c.len_bars <= b.start_bar + b.len_bars + 1e-3);
        // Delete: the regions before the deleted one move right by its length.
        let mut r = project();
        close_deleted(&mut r, &[(0, 2)], DragMode::ShuffleR);
        r.tracks[0].regions.remove(2);
        assert_eq!(places(&r), at(&[("A", 2.0, 3.0), ("B", 3.0, 4.0)]));
    }

    #[test]
    fn delete_in_a_shuffle_mode_closes_the_place_of_the_deleted_region() {
        let mut p = project();
        close_deleted(&mut p, &[(0, 0)], DragMode::ShuffleL);
        p.tracks[0].regions.remove(0);
        assert_eq!(places(&p), at(&[("B", 1.0, 2.0), ("C", 4.0, 5.0)]));
        // Other modes close nothing.
        let mut q = project();
        close_deleted(&mut q, &[(0, 0)], DragMode::NoOverlap);
        q.tracks[0].regions.remove(0);
        assert_eq!(places(&q), at(&[("B", 2.0, 3.0), ("C", 5.0, 6.0)]));
    }

    #[test]
    fn shuffle_within_the_selection_closes_the_gaps_between_the_selected_regions_only() {
        let mut p = project();
        let mut v = TracksView::default();
        v.select_many(&[(0, 0), (0, 2)]);
        assert!(can_shuffle(&p, &v), "A and C have a gap between them");
        shuffle_selected(&mut p, &v, false);
        // Shuffle Left: C starts where A ends; B did not move.
        assert_eq!(
            places(&p),
            at(&[("A", 1.0, 2.0), ("B", 2.0, 3.0), ("C", 2.0, 3.0)])
        );
        let mut q = project();
        shuffle_selected(&mut q, &v, true);
        // Shuffle Right: A ends where C starts.
        let a = q.tracks[0].regions.iter().find(|r| r.name == "A").unwrap();
        assert_eq!(a.start_bar + a.len_bars, 5.0);
        // One selected region, or none: nothing to do.
        v.select_only(0, 1);
        assert!(!can_shuffle(&q, &v));
    }
}

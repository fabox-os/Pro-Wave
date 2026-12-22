//! What the Marquee key commands do to the Tracks area's marquee (see [`crate::waterline`]):
//! moving and resizing it, making it from the playhead, the regions or the locators, and
//! working on the material inside it.
use crate::model::{Project, Region};
use crate::tracks_area::TracksView;
use crate::waterline::Range;

/// Two times closer than this (quarter notes) are the same.
const EPS: f64 = 1e-6;

/// The marquee, else one made where Logic starts it: one bar from `at` on the selected track.
fn or_new(p: &Project, v: &TracksView, at: f64) -> Range {
    let track = p.selected_track.min(p.tracks.len().saturating_sub(1));
    v.marquee.active().unwrap_or(Range {
        start: at,
        end: at + p.bar_len_at(at),
        first: track,
        last: track,
    })
}

/// Keeps `r` inside the project and puts it on screen. A marquee without length is cleared.
fn put(p: &Project, v: &mut TracksView, r: Range) {
    let last_track = p.tracks.len().saturating_sub(1);
    let r = Range {
        start: r.start.max(0.0),
        end: r.end.max(0.0),
        first: r.first.min(last_track),
        last: r.last.min(last_track),
    };
    v.marquee.range = (!r.is_empty()).then_some(r);
}

/// Set Marquee Start to Playhead: its end stays, or lies a marquee's length later.
pub(crate) fn start_to(p: &Project, v: &mut TracksView, at: f64) {
    let r = or_new(p, v, at);
    let end = if at < r.end - EPS {
        r.end
    } else {
        at + (r.end - r.start)
    };
    put(
        p,
        v,
        Range {
            start: at,
            end,
            ..r
        },
    );
}

/// Set Marquee End to Playhead: its start stays, or lies a marquee's length earlier.
pub(crate) fn end_to(p: &Project, v: &mut TracksView, at: f64) {
    let r = or_new(p, v, (at - p.bar_len_at(at)).max(0.0));
    let start = if at > r.start + EPS {
        r.start
    } else {
        (at - (r.end - r.start)).max(0.0)
    };
    put(
        p,
        v,
        Range {
            start,
            end: at,
            ..r
        },
    );
}

/// A marquee around the selected regions.
pub(crate) fn around_regions(p: &Project, v: &mut TracksView) {
    let picked = v.selection();
    let spans = picked.iter().filter_map(|&(t, r)| {
        let region = p.tracks.get(t)?.regions.get(r)?;
        Some((t, p.region_start_beats(region), p.region_end_beats(region)))
    });
    let range = spans.fold(None, |range: Option<Range>, (t, start, end)| {
        Some(range.map_or(
            Range {
                start,
                end,
                first: t,
                last: t,
            },
            |r| Range {
                start: r.start.min(start),
                end: r.end.max(end),
                first: r.first.min(t),
                last: r.last.max(t),
            },
        ))
    });
    if let Some(r) = range {
        put(p, v, r);
    }
}

/// A marquee from the left to the right locator, on the marquee's tracks or the selected one.
pub(crate) fn from_locators(p: &Project, v: &mut TracksView) {
    let r = or_new(p, v, p.cycle_start);
    put(
        p,
        v,
        Range {
            start: p.cycle_start,
            end: p.cycle_end,
            ..r
        },
    );
}

/// The locators take the marquee's ends and Cycle comes on.
pub(crate) fn to_locators(p: &mut Project, v: &TracksView) {
    if let Some(r) = v.marquee.active() {
        (p.cycle_start, p.cycle_end, p.cycle) = (r.start, r.end, true);
    }
}

/// Selects the regions that play inside the marquee.
pub(crate) fn select_regions(p: &mut Project, v: &mut TracksView) {
    let Some(r) = v.marquee.active() else {
        return;
    };
    let mut picked = Vec::new();
    for (t, track) in p.tracks.iter().enumerate() {
        if !(r.first..=r.last).contains(&t) {
            continue;
        }
        for (i, region) in track.regions.iter().enumerate() {
            if p.region_start_beats(region) < r.end - EPS
                && p.region_end_beats(region) > r.start + EPS
            {
                picked.push((t, i));
            }
        }
    }
    v.clear_selection();
    if let Some(&(t, _)) = picked.first() {
        p.selected_track = t;
        v.select_many(&picked);
    }
}

/// Moves the marquee `by` tracks, keeping as many tracks as it has.
pub(crate) fn move_tracks(p: &Project, v: &mut TracksView, by: isize) {
    let Some(r) = v.marquee.active() else {
        return;
    };
    let height = r.last - r.first;
    let most = p.tracks.len().saturating_sub(1 + height);
    let first = r.first.saturating_add_signed(by).min(most);
    put(
        p,
        v,
        Range {
            first,
            last: first + height,
            ..r
        },
    );
}

/// Takes in one more track above (`by` -1) or below (`by` 1).
pub(crate) fn extend_tracks(p: &Project, v: &mut TracksView, by: isize) {
    let Some(r) = v.marquee.active() else {
        return;
    };
    let r = if by < 0 {
        Range {
            first: r.first.saturating_sub(1),
            ..r
        }
    } else {
        Range {
            last: r.last + 1,
            ..r
        }
    };
    put(p, v, r);
}

/// The marquee reaches over every track.
pub(crate) fn all_tracks(p: &Project, v: &mut TracksView) {
    if let Some(r) = v.marquee.active() {
        put(
            p,
            v,
            Range {
                first: 0,
                last: usize::MAX,
                ..r
            },
        );
    }
}

/// Moves the start by `start` and the end by `end` quarter notes. An end that would pass the
/// other leaves the marquee as it was.
pub(crate) fn resize(p: &Project, v: &mut TracksView, start: f64, end: f64) {
    let Some(r) = v.marquee.active() else {
        return;
    };
    let next = Range {
        start: (r.start + start).max(0.0),
        end: r.end + end,
        ..r
    };
    if next.end > next.start + EPS {
        put(p, v, next);
    }
}

/// Moves the marquee `by` quarter notes, stopping at the start of the project.
pub(crate) fn shift(p: &Project, v: &mut TracksView, by: f64) {
    let Some(r) = v.marquee.active() else {
        return;
    };
    let by = by.max(-r.start);
    resize(p, v, by, by);
}

/// The next (`forward`) or previous of `marks` from `from`.
fn next_mark(marks: &[f64], from: f64, forward: bool) -> Option<f64> {
    let later = marks.iter().copied().filter(|&m| m > from + 1e-4);
    let earlier = marks.iter().copied().filter(|&m| m < from - 1e-4);
    if forward {
        later.min_by(f64::total_cmp)
    } else {
        earlier.max_by(f64::total_cmp)
    }
}

/// Moves the start (or with `end`, the end) to the next or previous of `marks`.
pub(crate) fn edge_to_mark(
    p: &Project,
    v: &mut TracksView,
    marks: &[f64],
    end: bool,
    forward: bool,
) {
    let Some(r) = v.marquee.active() else {
        return;
    };
    let from = if end { r.end } else { r.start };
    if let Some(mark) = next_mark(marks, from, forward) {
        let by = mark - from;
        let (start, end) = if end { (0.0, by) } else { (by, 0.0) };
        resize(p, v, start, end);
    }
}

/// Doubles or halves the marquee's length, from its start.
pub(crate) fn scale(p: &Project, v: &mut TracksView, factor: f64) {
    if let Some(r) = v.marquee.active() {
        resize(p, v, 0.0, (r.end - r.start) * (factor - 1.0));
    }
}

/// Where the last region ends, in quarter notes.
fn project_end(p: &Project) -> f64 {
    p.tracks
        .iter()
        .flat_map(|t| &t.regions)
        .map(|r| p.region_end_beats(r))
        .fold(0.0, f64::max)
}

pub(crate) fn extend_to_start(p: &Project, v: &mut TracksView) {
    if let Some(r) = v.marquee.active() {
        resize(p, v, -r.start, 0.0);
    }
}

pub(crate) fn extend_to_end(p: &Project, v: &mut TracksView) {
    if let Some(r) = v.marquee.active() {
        resize(p, v, 0.0, (project_end(p) - r.end).max(0.0));
    }
}

/// Repeats the material inside the marquee right after it, and moves the marquee there.
/// Returns whether there was material.
pub(crate) fn repeat_contents(p: &mut Project, v: &mut TracksView) -> bool {
    let Some(r) = v.marquee.active() else {
        return false;
    };
    let length = r.end - r.start;
    // The pieces are cut on a copy, so the material stays whole where it was.
    let mut scratch = p.clone();
    let mut copies: Vec<(usize, Region)> = Vec::new();
    for t in r.first..=r.last.min(p.tracks.len().saturating_sub(1)) {
        crate::waterline::cut_at_edges(&mut scratch, t, r.start, r.end);
        for region in &scratch.tracks[t].regions {
            let start = scratch.region_start_beats(region);
            if start >= r.start - EPS && scratch.region_end_beats(region) <= r.end + EPS {
                let mut copy = region.clone();
                copy.start_bar = p.beats_to_bar(start + length) as f32 + 1.0;
                copies.push((t, copy));
            }
        }
    }
    if copies.is_empty() {
        return false;
    }
    for (t, copy) in copies {
        p.tracks[t].regions.push(copy);
    }
    p.song_rev += 1;
    shift(p, v, length);
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    fn rig() -> (Project, TracksView) {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        p.add_track(TrackKind::Instrument);
        p.add_track(TrackKind::Instrument);
        let r = p.add_midi_region(1, 2.0, 1.0).unwrap();
        p.tracks[1].regions[r].name = "A".into();
        p.selected_track = 1;
        (p, TracksView::default())
    }

    fn at(v: &TracksView) -> (f64, f64, usize, usize) {
        let r = v.marquee.active().unwrap();
        (r.start, r.end, r.first, r.last)
    }

    #[test]
    fn the_ends_go_to_the_playhead_and_move_around() {
        let (p, mut v) = rig();
        start_to(&p, &mut v, 2.0);
        assert_eq!(at(&v), (2.0, 6.0, 1, 1), "a bar from the playhead");
        end_to(&p, &mut v, 4.0);
        assert_eq!(at(&v), (2.0, 4.0, 1, 1));
        start_to(&p, &mut v, 8.0);
        assert_eq!(at(&v), (8.0, 10.0, 1, 1), "past the end: same length");
        end_to(&p, &mut v, 1.0);
        assert_eq!(at(&v), (0.0, 1.0, 1, 1));
        scale(&p, &mut v, 2.0);
        assert_eq!(at(&v), (0.0, 2.0, 1, 1));
        scale(&p, &mut v, 0.5);
        shift(&p, &mut v, -5.0);
        assert_eq!(at(&v), (0.0, 1.0, 1, 1), "not before the start");
        resize(&p, &mut v, 3.0, 0.0);
        assert_eq!(at(&v), (0.0, 1.0, 1, 1), "an edge does not pass the other");
    }

    #[test]
    fn it_moves_and_grows_over_tracks() {
        let (p, mut v) = rig();
        start_to(&p, &mut v, 0.0);
        move_tracks(&p, &mut v, 5);
        assert_eq!((at(&v).2, at(&v).3), (2, 2));
        extend_tracks(&p, &mut v, -1);
        extend_tracks(&p, &mut v, 1);
        assert_eq!((at(&v).2, at(&v).3), (1, 2));
        move_tracks(&p, &mut v, -1);
        assert_eq!((at(&v).2, at(&v).3), (0, 1));
        all_tracks(&p, &mut v);
        assert_eq!((at(&v).2, at(&v).3), (0, 2));
    }

    #[test]
    fn marks_locators_and_regions_shape_it() {
        let (mut p, mut v) = rig();
        v.select_only(1, 0);
        around_regions(&p, &mut v);
        assert_eq!(at(&v), (4.0, 8.0, 1, 1));
        edge_to_mark(&p, &mut v, &[5.0, 7.0, 9.0], false, true);
        edge_to_mark(&p, &mut v, &[5.0, 7.0, 9.0], true, true);
        assert_eq!((at(&v).0, at(&v).1), (5.0, 9.0));
        edge_to_mark(&p, &mut v, &[1.0, 7.0], false, false);
        assert_eq!(at(&v).0, 1.0);
        to_locators(&mut p, &v);
        assert_eq!((p.cycle_start, p.cycle_end, p.cycle), (1.0, 9.0, true));
        extend_to_start(&p, &mut v);
        extend_to_end(&p, &mut v);
        assert_eq!((at(&v).0, at(&v).1), (0.0, 9.0));
        v.clear_selection();
        select_regions(&mut p, &mut v);
        assert_eq!(v.selection(), [(1, 0)]);
        (p.cycle_start, p.cycle_end) = (12.0, 16.0);
        from_locators(&p, &mut v);
        assert_eq!((at(&v).0, at(&v).1), (12.0, 16.0));
    }

    #[test]
    fn repeating_copies_the_material_after_the_marquee() {
        let (mut p, mut v) = rig();
        start_to(&p, &mut v, 4.0);
        end_to(&p, &mut v, 6.0);
        assert!(repeat_contents(&mut p, &mut v));
        let spans: Vec<(f64, f64)> = p.tracks[1]
            .regions
            .iter()
            .map(|r| (p.region_start_beats(r), p.region_end_beats(r)))
            .collect();
        assert_eq!(spans, [(4.0, 8.0), (6.0, 8.0)]);
        assert_eq!((at(&v).0, at(&v).1), (6.0, 8.0));
        shift(&p, &mut v, 20.0);
        assert!(!repeat_contents(&mut p, &mut v), "nothing there");
    }
}

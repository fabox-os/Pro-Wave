//! Puts the bars of the song in another order, with everything that sits on them: regions,
//! automation, markers, chords, tempo and signature changes and arrangement sections. It is
//! what moving, copying and deleting a section of the Arrangement track does.
//!
//! - A region that reaches over a cut is split there (a looped one is first written out as
//!   copies). Flex regions cannot be split: they stay whole and go with their first bar.
//! - Automation and tempo keep the value they had at the start and end of each moved stretch.
use crate::arrangement::Section;
use crate::chords::Chord;
use crate::model::{AutoPoint, Marker, Project, Region, SigOwned, TempoPoint};
use crate::region_edit::{can_split_at_beat, split_region};

/// Bars `.0` up to (not including) `.1` of the song as it is, counted from 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Piece(pub u32, pub u32);

/// A stretch of the song and where it goes, in bars counted from 0. The last one of a new
/// order has no end.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Span {
    from: f64,
    to: f64,
    at: f64,
}

/// Two bar positions closer than this are the same (region starts are `f32`).
const EPS: f64 = 1e-4;
/// How far before a cut the last value of a moved stretch is written.
const TICK: f64 = 1.0 / 960.0;

/// The pieces one after another from bar 0, then everything from bar `tail` on. Stretches that
/// stay next to one another are one.
fn plan(pieces: &[Piece], tail: u32) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut at = 0.0;
    let all = pieces
        .iter()
        .map(|p| (f64::from(p.0), f64::from(p.1)))
        .chain(std::iter::once((f64::from(tail), f64::INFINITY)));
    for (from, to) in all {
        if to <= from {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.to == from && last.at + (last.to - last.from) == at => last.to = to,
            _ => out.push(Span { from, to, at }),
        }
        at += to - from;
    }
    out
}

impl Span {
    fn holds(&self, bar: f64) -> bool {
        bar >= self.from - EPS && bar < self.to - EPS
    }

    fn goes_to(&self, bar: f64) -> f64 {
        self.at + (bar - self.from).max(0.0)
    }
}

/// The part of `r` between bars `a` and `b` (counted from 0), cut as Split at Playhead cuts.
/// `None` when it cannot be cut there.
fn part(p: &mut Project, t: usize, r: &Region, a: f64, b: f64) -> Option<Region> {
    let regions = &mut p.tracks.get_mut(t)?.regions;
    let kept = std::mem::take(regions);
    regions.push(r.clone());
    let out = cut_to(p, t, a, b);
    p.tracks[t].regions = kept;
    out
}

/// Cuts the only region of track `t` down to bars `a..b`.
fn cut_to(p: &mut Project, t: usize, a: f64, b: f64) -> Option<Region> {
    let start = f64::from(p.tracks[t].regions[0].start_bar) - 1.0;
    if a > start + EPS {
        let at = p.bar_to_beats(a);
        if !can_split_at_beat(p, t, 0, at) {
            return None;
        }
        split_region(p, t, 0, at)?;
        p.tracks[t].regions.remove(0);
    }
    let r = &p.tracks[t].regions[0];
    let end = f64::from(r.start_bar) - 1.0 + f64::from(r.len_bars);
    if b < end - EPS {
        let at = p.bar_to_beats(b);
        if !can_split_at_beat(p, t, 0, at) {
            return None;
        }
        split_region(p, t, 0, at)?;
        p.tracks[t].regions.truncate(1);
    }
    p.tracks[t].regions.pop()
}

/// `r` as the regions that play what it plays: a looped region that reaches over one of
/// `cuts` becomes itself and one copy for each repeat.
fn unrolled(p: &mut Project, t: usize, r: Region, cuts: &[f64]) -> Vec<Region> {
    if r.params.loop_beats <= 0.0 {
        return vec![r];
    }
    let start = f64::from(r.start_bar) - 1.0;
    let end = p.beats_to_bar(p.region_loop_end_beats(&r));
    if !cuts.iter().any(|&c| c > start + EPS && c < end - EPS) {
        return vec![r];
    }
    let repeats = p.loop_repeats(&r);
    let whole = p.region_len_beats(&r);
    let mut base = r;
    base.params.loop_beats = 0.0;
    let mut out = vec![base.clone()];
    for (at, len) in repeats {
        let from = p.beats_to_bar(at);
        let mut copy = base.clone();
        copy.start_bar = from as f32 + 1.0;
        copy.len_bars = (p.beats_to_bar(at + whole) - from) as f32;
        if len < whole - 1e-6 {
            if let Some(cut) = part(p, t, &copy, from, p.beats_to_bar(at + len)) {
                copy = cut;
            }
        }
        out.push(copy);
    }
    out
}

/// The regions of track `t` put where `spans` says.
fn move_regions(p: &mut Project, t: usize, spans: &[Span]) {
    let cuts: Vec<f64> = spans.iter().flat_map(|s| [s.from, s.to]).collect();
    let old = std::mem::take(&mut p.tracks[t].regions);
    let mut out = Vec::with_capacity(old.len());
    for region in old {
        for r in unrolled(p, t, region, &cuts) {
            let start = f64::from(r.start_bar) - 1.0;
            let end = start + f64::from(r.len_bars);
            for s in spans {
                let (a, b) = (start.max(s.from), end.min(s.to));
                if b - a <= EPS {
                    continue;
                }
                let whole = a - start <= EPS && end - b <= EPS;
                let (piece, from) = match (!whole).then(|| part(p, t, &r, a, b)).flatten() {
                    Some(piece) => (piece, a),
                    // Whole, or a region that cannot be cut: it goes with its first bar.
                    None if s.holds(start) => (r.clone(), start),
                    None => continue,
                };
                let mut piece = piece;
                piece.start_bar = s.goes_to(from) as f32 + 1.0;
                out.push(piece);
            }
        }
    }
    p.tracks[t].regions = out;
}

/// The signature of every bar in its new place.
fn moved_signatures(old: &SigOwned, spans: &[Span]) -> SigOwned {
    if old.changes.is_empty() {
        return old.clone();
    }
    let last = old.changes.last().map_or(0, |c| c.bar);
    let bars = spans
        .last()
        .map_or(0.0, |s| s.at + (f64::from(last) - s.from).max(0.0) + 1.0);
    let bars = (bars as u32).min(crate::model::MAX_SIG_BAR);
    let mut out = SigOwned {
        first: old.first,
        changes: Vec::new(),
    };
    let mut before = None;
    for bar in 0..bars {
        let at = f64::from(bar);
        let Some(s) = spans
            .iter()
            .find(|s| at >= s.at && at < s.at + (s.to - s.from))
        else {
            continue;
        };
        let sig = old.as_ref().signature_of_bar((s.from + at - s.at) as u32);
        match before {
            None => out.first = sig,
            Some(b) if b != sig => out.changes.push(crate::model::SigChange {
                bar: bar + 1,
                num: sig.0,
                den: sig.1,
            }),
            Some(_) => {}
        }
        before = Some(sig);
    }
    out
}

/// Beats in the old song and in the new one of a stretch: its start, its end and where it goes.
fn beats(s: &Span, old: &SigOwned, new: &SigOwned) -> (f64, f64, f64) {
    let from = old.as_ref().bar_to_beats(s.from);
    let to = if s.to.is_finite() {
        old.as_ref().bar_to_beats(s.to)
    } else {
        f64::INFINITY
    };
    (from, to, new.as_ref().bar_to_beats(s.at))
}

/// The points of an automation lane in their new places.
fn move_lane(
    points: &[AutoPoint],
    spans: &[Span],
    old: &SigOwned,
    new: &SigOwned,
) -> Vec<AutoPoint> {
    if points.is_empty() {
        return Vec::new();
    }
    // (point, written here to hold a value at a cut)
    let mut out: Vec<(AutoPoint, bool)> = Vec::new();
    let value = |beat| prowave_engine::lane_value(points, beat).unwrap_or(0.0);
    for s in spans {
        let (from, to, at) = beats(s, old, new);
        if !points.iter().any(|p| (p.beat - from).abs() < 1e-9) {
            let curve = points
                .iter()
                .rev()
                .find(|p| p.beat <= from)
                .map_or(0.0, |p| p.curve);
            let mut point = AutoPoint::new(at, value(from));
            point.curve = curve;
            out.push((point, true));
        }
        for p in points
            .iter()
            .filter(|p| p.beat >= from - 1e-9 && p.beat < to - 1e-9)
        {
            let mut point = *p;
            point.beat = at + (p.beat - from);
            out.push((point, false));
        }
        let last = to - TICK;
        if to.is_finite() && last > from && !points.iter().any(|p| (p.beat - last).abs() < 1e-9) {
            out.push((AutoPoint::new(at + (last - from), value(last)), true));
        }
    }
    out.sort_by(|a, b| a.0.beat.total_cmp(&b.0.beat));
    // A written point that says nothing its neighbours do not is left out.
    let mut i = 0;
    while i < out.len() {
        let same = |j: usize| out.get(j).is_none_or(|n| n.0.value == out[i].0.value);
        if out.len() > 1 && out[i].1 && same(i.wrapping_sub(1)) && same(i + 1) {
            out.remove(i);
        } else {
            i += 1;
        }
    }
    out.truncate(crate::model::Automation::MAX_POINTS);
    out.into_iter().map(|(p, _)| p).collect()
}

/// The tempo track in its new order.
fn move_tempo(p: &mut Project, spans: &[Span], old: &SigOwned, new: &SigOwned) {
    if p.tempo_changes.is_empty() {
        return;
    }
    let points = p.tempo_points();
    let ramps_at = |beat: f64| {
        points
            .iter()
            .rev()
            .find(|t| t.beat <= beat)
            .is_some_and(|t| t.ramp)
    };
    let mut out: Vec<(TempoPoint, bool)> = Vec::new();
    for s in spans {
        let (from, to, at) = beats(s, old, new);
        if !points.iter().any(|t| (t.beat - from).abs() < 1e-9) {
            let point = TempoPoint {
                beat: at,
                bpm: p.tempo_at(from),
                ramp: ramps_at(from),
            };
            out.push((point, true));
        }
        for t in points
            .iter()
            .filter(|t| t.beat >= from - 1e-9 && t.beat < to - 1e-9)
        {
            let mut point = *t;
            point.beat = at + (t.beat - from);
            out.push((point, false));
        }
        let last = to - TICK;
        if to.is_finite() && last > from && ramps_at(last) {
            let point = TempoPoint {
                beat: at + (last - from),
                bpm: p.tempo_at(last),
                ramp: false,
            };
            out.push((point, true));
        }
    }
    out.sort_by(|a, b| a.0.beat.total_cmp(&b.0.beat));
    let mut kept: Vec<TempoPoint> = Vec::with_capacity(out.len());
    for (t, written) in out {
        let says_nothing =
            written && !t.ramp && kept.last().is_some_and(|l| !l.ramp && l.bpm == t.bpm);
        if !says_nothing {
            kept.push(t);
        }
    }
    if let Some(first) = kept.first().copied() {
        p.tempo = first.bpm;
        p.tempo_ramp = first.ramp;
        p.tempo_changes = kept.split_off(1);
        p.tidy_tempo();
    }
}

fn move_markers(markers: &[Marker], spans: &[Span], old: &SigOwned, new: &SigOwned) -> Vec<Marker> {
    let mut out = Vec::new();
    for m in markers {
        let bar = old.as_ref().beats_to_bar(m.beat);
        for s in spans.iter().filter(|s| s.holds(bar)) {
            out.push(Marker {
                beat: new.as_ref().bar_to_beats(s.goes_to(bar)),
                ..m.clone()
            });
        }
    }
    out
}

fn move_chords(chords: &[Chord], spans: &[Span], old: &SigOwned, new: &SigOwned) -> Vec<Chord> {
    let mut out = Vec::new();
    for c in chords {
        let start = old.as_ref().beats_to_bar(c.beat);
        let end = old.as_ref().beats_to_bar(c.end());
        for s in spans {
            let (a, b) = (start.max(s.from), end.min(s.to));
            if b - a <= EPS {
                continue;
            }
            let beat = new.as_ref().bar_to_beats(s.goes_to(a));
            let len = new.as_ref().bar_to_beats(s.goes_to(b)) - beat;
            out.push(Chord { beat, len, ..*c });
        }
    }
    out
}

fn move_sections(sections: &[Section], spans: &[Span]) -> Vec<Section> {
    let mut out = Vec::new();
    for x in sections {
        let start = f64::from(x.start_bar);
        for s in spans.iter().filter(|s| s.holds(start)) {
            out.push(Section {
                start_bar: s.goes_to(start) as u32,
                ..x.clone()
            });
        }
    }
    out
}

/// Makes the song the `pieces` one after another, then everything from bar `tail` on.
pub(crate) fn rearrange(p: &mut Project, pieces: &[Piece], tail: u32) {
    let spans = plan(pieces, tail);
    // Regions first: they are cut with the signatures they were made with.
    for t in 0..p.tracks.len() {
        move_regions(p, t, &spans);
    }
    let old = SigOwned {
        first: p.sig,
        changes: p.sig_changes.clone(),
    };
    let new = moved_signatures(&old, &spans);
    for t in &mut p.tracks {
        t.auto.volume = move_lane(&t.auto.volume, &spans, &old, &new);
        t.auto.pan = move_lane(&t.auto.pan, &spans, &old, &new);
        for lane in &mut t.auto.fx {
            lane.points = move_lane(&lane.points, &spans, &old, &new);
        }
        for lane in &mut t.auto.sends {
            lane.points = move_lane(&lane.points, &spans, &old, &new);
        }
        t.auto.prune();
        t.auto.last = None;
    }
    move_tempo(p, &spans, &old, &new);
    p.markers = move_markers(&p.markers, &spans, &old, &new);
    p.chords = move_chords(&p.chords, &spans, &old, &new);
    p.arrangement = move_sections(&p.arrangement, &spans);
    p.sig = new.first;
    p.sig_changes = new.changes;
    p.tidy_signatures();
    p.tidy_markers();
    p.tidy_chords();
    p.tidy_arrangement();
    p.song_rev += 1;
}

/// Removes the regions between bars `from` and `to`, cutting those that reach outside.
pub(crate) fn clear(p: &mut Project, from: u32, to: u32) {
    let (from, to) = (f64::from(from), f64::from(to));
    let spans = [
        Span {
            from: 0.0,
            to: from,
            at: 0.0,
        },
        Span {
            from: to,
            to: f64::INFINITY,
            at: to,
        },
    ];
    for t in 0..p.tracks.len() {
        move_regions(p, t, &spans);
    }
    p.song_rev += 1;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretches_that_stay_together_are_one() {
        // Moving bars 4..6 to bar 2.
        let spans = plan(&[Piece(0, 2), Piece(4, 6), Piece(2, 4)], 6);
        let got: Vec<(f64, f64, f64)> = spans.iter().map(|s| (s.from, s.to, s.at)).collect();
        assert_eq!(
            got,
            vec![
                (0.0, 2.0, 0.0),
                (4.0, 6.0, 2.0),
                (2.0, 4.0, 4.0),
                (6.0, f64::INFINITY, 6.0)
            ]
        );
        assert_eq!(plan(&[Piece(0, 0), Piece(0, 4)], 4).len(), 1);
    }
}

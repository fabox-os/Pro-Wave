//! Autopunch (Logic: Record > Autopunch): with it on, only what is recorded between punch in
//! and punch out is kept, in place of what was on the track there. The range is the red bar in
//! the lower half of the ruler: drag its middle to move it, its ends to resize it.
use crate::menu_features::Feature;
pub use crate::model::Project;
use crate::ViewState;

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked,
    apply,
    ..Feature::NONE
};

const LABELS: &[&str] = &["Autopunch"];

/// The punch in and out beats while Autopunch is on.
pub fn range(p: &Project) -> Option<(f64, f64)> {
    (p.autopunch && p.punch_end > p.punch_start).then_some((p.punch_start, p.punch_end))
}

fn checked(_label: &str, p: &Project, _s: &ViewState) -> bool {
    p.autopunch
}

pub fn apply(_label: &str, p: &mut Project, _s: &mut ViewState) {
    p.autopunch = !p.autopunch;
    if p.autopunch && p.punch_end <= p.punch_start {
        // The cycle's range, or the four bars from the playhead's.
        if p.cycle_end > p.cycle_start {
            (p.punch_start, p.punch_end) = (p.cycle_start, p.cycle_end);
        } else {
            let bar = p.beats_to_bar(p.position_beats).floor();
            (p.punch_start, p.punch_end) = (p.bar_to_beats(bar), p.bar_to_beats(bar + 4.0));
        }
    }
}

/// The shortest punch range, in beats.
const MIN: f64 = 0.25;
/// How wide the ends' grab areas are, in points.
pub const EDGE: f32 = 6.0;

/// What a drag of the punch range in the ruler holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Move,
    In,
    Out,
}

/// The pointer of a drag of `part` is at `beat` (snapped), `by` beats further than it was.
pub fn drag(p: &mut Project, part: Part, beat: f64, by: f64) {
    let Some((start, end)) = range(p) else {
        return;
    };
    match part {
        Part::In => p.punch_start = beat.min(end - MIN),
        Part::Out => p.punch_end = beat.max(start + MIN),
        Part::Move => {
            let to = (start + by).max(0.0);
            (p.punch_start, p.punch_end) = (to, to + (end - start));
        }
    }
}

/// Cuts what was on track `t` out of the punched region `r`'s stretch, so the recording takes
/// its place. Regions that cannot be cut are left unless they lie wholly inside it. Returns
/// the recording's new index.
pub fn replace(p: &mut Project, t: usize, r: usize) -> usize {
    let Some(track) = p.tracks.get_mut(t).filter(|t| r < t.regions.len()) else {
        return r;
    };
    let new = track.regions.remove(r);
    let (from, to) = (p.region_start_beats(&new), p.region_end_beats(&new));
    for cut in [from, to] {
        let count = p.tracks[t].regions.len();
        for i in 0..count {
            let region = &p.tracks[t].regions[i];
            if region.audio.is_some() && crate::region_edit::can_split_at_beat(p, t, i, cut) {
                crate::region_edit::split_region(p, t, i, cut);
            }
        }
    }
    let inside: Vec<bool> = p.tracks[t]
        .regions
        .iter()
        .map(|x| {
            x.audio.is_some()
                && p.region_start_beats(x) >= from - 1e-3
                && p.region_end_beats(x) <= to + 1e-3
        })
        .collect();
    let mut at = 0;
    p.tracks[t].regions.retain(|_| {
        at += 1;
        !inside[at - 1]
    });
    p.tracks[t].regions.push(new);
    p.song_rev += 1;
    p.tracks[t].regions.len() - 1
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

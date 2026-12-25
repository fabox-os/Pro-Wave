//! The Tempo track (Logic Pro: Global Tracks > Tempo): tempo points and curves, and what a
//! pointer does with them. The interfaces draw the lane and give heights in their own units.
use crate::model::{Project, TempoPoint, MAX_BPM, MIN_BPM};

/// The closest two tempo points may be, in quarter notes.
pub const MIN_GAP: f64 = 0.25;
/// Margin above and below the slowest and fastest tempo, in BPM.
const MARGIN: f32 = 8.0;
/// Room above and below the fastest and slowest tempo of the lane, in the lane's units.
pub const PAD: f32 = 7.0;

/// BPM range the lane shows: every tempo of the song with a margin, rounded to fives.
pub fn range(p: &Project) -> (f32, f32) {
    let (lo, hi) = p
        .tempo_changes
        .iter()
        .map(|t| t.bpm)
        .fold((p.tempo, p.tempo), |(lo, hi), b| (lo.min(b), hi.max(b)));
    let lo = ((lo - MARGIN) / 5.0).floor() * 5.0;
    let hi = ((hi + MARGIN) / 5.0).ceil() * 5.0;
    (lo.max(MIN_BPM), hi.min(MAX_BPM))
}

/// A lane `height` high whose top is at `top`, showing the tempos of `range`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub top: f32,
    pub height: f32,
    pub range: (f32, f32),
}

impl Scale {
    pub fn y_of(&self, bpm: f32) -> f32 {
        let (lo, hi) = self.range;
        let t = ((bpm - lo) / (hi - lo).max(1.0)).clamp(0.0, 1.0);
        self.top + self.height - PAD - t * (self.height - 2.0 * PAD)
    }

    pub fn bpm_of(&self, y: f32) -> f32 {
        let (lo, hi) = self.range;
        let t = (self.top + self.height - PAD - y) / (self.height - 2.0 * PAD).max(1.0);
        (lo + t * (hi - lo)).round().clamp(MIN_BPM, MAX_BPM)
    }
}

/// Moves point `i` of `points` (the start tempo is 0) to `beat` and `bpm`. A change stays
/// between its neighbours, so the order of the changes never flips; the start tempo only
/// changes its speed. `beat` is already snapped.
pub fn drag_point(p: &mut Project, points: &[TempoPoint], i: usize, beat: f64, bpm: f32) {
    let Some(&point) = points.get(i) else {
        return;
    };
    if i == 0 {
        p.tempo = bpm;
        return;
    }
    let prev = points[i - 1].beat;
    let next = points.get(i + 1).map_or(f64::INFINITY, |n| n.beat);
    let lo = prev + MIN_GAP;
    let hi = next - MIN_GAP;
    let beat = if lo <= hi {
        beat.clamp(lo, hi)
    } else {
        point.beat
    };
    if let Some(change) = p.tempo_changes.get_mut(i - 1) {
        change.beat = beat;
        change.bpm = bpm;
    }
}

/// Removes tempo change `i` (the first change after the start tempo is 0).
pub fn delete(p: &mut Project, i: usize) {
    if i < p.tempo_changes.len() {
        p.tempo_changes.remove(i);
        p.tidy_tempo();
    }
}

/// The points that show between the beats `from` and `to`: one before and one after them too,
/// so that the line enters and leaves the view.
pub fn in_view(points: &[TempoPoint], from: f64, to: f64) -> std::ops::Range<usize> {
    let first = points.partition_point(|t| t.beat <= from).saturating_sub(1);
    let last = points.partition_point(|t| t.beat <= to);
    first..(last + 1).min(points.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_range_holds_every_tempo_with_a_margin() {
        let mut p = Project::empty();
        p.tempo = 120.0;
        assert_eq!(range(&p), (110.0, 130.0));
        p.add_tempo_change(16.0, 90.0);
        p.add_tempo_change(32.0, 171.0);
        assert_eq!(range(&p), (80.0, 180.0));
        p.tempo = 6.0;
        assert_eq!(range(&p).0, MIN_BPM);
    }

    #[test]
    fn y_and_bpm_are_inverse_within_the_lane() {
        let lane = Scale {
            top: 100.0,
            height: 46.0,
            range: (100.0, 140.0),
        };
        for bpm in [100.0, 117.0, 140.0] {
            assert_eq!(lane.bpm_of(lane.y_of(bpm)), bpm);
        }
        assert!(lane.y_of(140.0) < lane.y_of(100.0), "faster is higher");
    }

    #[test]
    fn a_dragged_change_stays_between_its_neighbours() {
        let mut p = Project::empty();
        p.add_tempo_change(16.0, 100.0);
        p.add_tempo_change(32.0, 100.0);
        let points = p.tempo_points();
        drag_point(&mut p, &points, 1, 40.0, 130.0);
        assert_eq!(p.tempo_changes[0].beat, 32.0 - MIN_GAP);
        assert_eq!(p.tempo_changes[0].bpm, 130.0);
        drag_point(&mut p, &points, 0, 40.0, 90.0);
        assert_eq!(p.tempo, 90.0);
        assert_eq!(p.tempo_changes.len(), 2);
    }

    #[test]
    fn only_the_points_around_the_view_are_listed() {
        let mut p = Project::empty();
        for i in 1..10 {
            p.add_tempo_change(f64::from(i) * 16.0, 100.0);
        }
        let points = p.tempo_points();
        assert_eq!(in_view(&points, 0.0, 8.0), 0..2);
        assert_eq!(in_view(&points, 40.0, 70.0), 2..6);
        assert_eq!(in_view(&points, 500.0, 600.0), 9..10);
    }
}

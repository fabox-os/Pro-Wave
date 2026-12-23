//! What an AAF export states about a track's volume and pan: the fader and the knob, or what
//! their automation (the track's and its regions') plays, as the mixer applies them.
use crate::model::AutoTarget;
pub use crate::model::Project;
use prowave_engine::lane_value;
use prowave_engine::pan_gains;
use prowave_engine::AutoPoint;
use prowave_export::aaf::Level;
use prowave_export::aaf::Mix;
use prowave_export::aaf::MAX_POINTS;

/// How often a moving setting is read, in seconds, unless that gives too many points.
const STEP_SECONDS: f64 = 0.05;
/// A point is left out when the line through its neighbours is this close to it.
const CLOSE: f32 = 0.001;

/// The side of a stereo track that a mono track of the file holds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    /// The track has mono audio only, and one track in the file.
    Mono,
    Left,
    Right,
}

/// The gain and the pan (0 left to 1 right) of one track of the file, for a fader at `db` and
/// a pan knob at `pan` (-1 to 1) on a strip of `width` (Stereo Pan) or none (Balance).
fn heard(db: f32, pan: f32, width: Option<f32>, side: Side) -> (f32, f32) {
    let gain = 10f32.powf(db / 20.0);
    let place = |p: f32| (p.clamp(-1.0, 1.0) + 1.0) / 2.0;
    match (side, width) {
        (Side::Mono, _) => (gain, place(pan)),
        // Balance turns one side down and the other up; neither moves.
        (Side::Left, None) => (pan_gains(gain, pan, None)[0], 0.0),
        (Side::Right, None) => (pan_gains(gain, pan, None)[1], 1.0),
        (Side::Left, Some(w)) => (gain, place(pan - w)),
        (Side::Right, Some(w)) => (gain, place(pan + w)),
    }
}

/// The level and pan of `side` of `track`, over `frames` frames at `rate`.
pub fn track_mix(p: &Project, track: usize, side: Side, rate: u32, frames: u64) -> Mix {
    let t = &p.tracks[track];
    // The lanes the mixer plays, with what it adds to their values.
    let lanes: Vec<(AutoTarget, Vec<AutoPoint>, f32)> = crate::region_automation::lanes_of(p, t)
        .filter(|(target, points, follow)| {
            matches!(target, AutoTarget::Volume | AutoTarget::Pan) && *follow && !points.is_empty()
        })
        .map(|(target, points, _)| {
            let offset = crate::engine_sync::lane_offset(p, track, target);
            (target, points.into_owned(), offset)
        })
        .collect();
    let fader = p.track_mix_of(track).0;
    let tempo = p.tempo_map();
    let at = |frame: u64| {
        let beat = tempo.beat_at(frame as f64 / f64::from(rate));
        let value = |target: AutoTarget, fixed: f32| {
            lanes
                .iter()
                .find(|l| l.0 == target)
                .and_then(|l| Some(lane_value(&l.1, beat)? + l.2))
                .unwrap_or(fixed)
        };
        heard(
            value(AutoTarget::Volume, fader),
            value(AutoTarget::Pan, t.pan),
            t.stereo_width,
            side,
        )
    };
    if lanes.is_empty() || frames == 0 {
        let (gain, pan) = at(0);
        return Mix {
            gain: Level::Fixed(gain),
            pan: Level::Fixed(pan),
        };
    }
    // Every automation point, with the frame before it (where a step starts), and the lines
    // between them read at a steady step.
    let mut marks: Vec<u64> = lanes
        .iter()
        .flat_map(|l| &l.1)
        .map(|point| (tempo.seconds_at(point.beat) * f64::from(rate)).round() as u64)
        .flat_map(|frame| [frame.saturating_sub(1), frame])
        .chain([0, frames])
        .map(|frame| frame.min(frames))
        .collect();
    let step = ((STEP_SECONDS * f64::from(rate)) as u64)
        .max(frames / (MAX_POINTS as u64 / 2))
        .max(1);
    marks.extend((0..frames).step_by(step as usize));
    marks.sort_unstable();
    marks.dedup();
    let read: Vec<(u64, (f32, f32))> = marks.iter().map(|&frame| (frame, at(frame))).collect();
    let level = |pick: fn(&(f32, f32)) -> f32| {
        let points = thinned(read.iter().map(|(frame, both)| (*frame, pick(both))));
        match points.as_slice() {
            [(_, first), ..] if points.iter().all(|(_, v)| (v - first).abs() < CLOSE) => {
                Level::Fixed(*first)
            }
            _ => Level::Moving(points),
        }
    };
    Mix {
        gain: level(|both| both.0),
        pan: level(|both| both.1),
    }
}

/// The points that a straight line between their neighbours does not already give, at most
/// [`MAX_POINTS`].
fn thinned(points: impl Iterator<Item = (u64, f32)>) -> Vec<(u64, f32)> {
    let mut kept: Vec<(u64, f32)> = Vec::new();
    // The points since the last one kept, which the next line has to pass close to.
    let mut skipped: Vec<(u64, f32)> = Vec::new();
    for point in points {
        if let (Some(&from), Some(&last)) = (kept.last(), skipped.last()) {
            let on_line = |&(frame, v): &(u64, f32)| {
                let t = (frame - from.0) as f32 / (point.0 - from.0).max(1) as f32;
                (from.1 + (point.1 - from.1) * t - v).abs() < CLOSE
            };
            // A long straight stretch is cut now and then, to bound the work.
            if skipped.len() >= 64 || !skipped.iter().all(on_line) {
                kept.push(last);
                skipped.clear();
            }
        }
        if kept.is_empty() {
            kept.push(point);
        } else {
            skipped.push(point);
        }
    }
    kept.extend(skipped.last().copied());
    let every = kept.len().div_ceil(MAX_POINTS.max(1)).max(1);
    kept.into_iter().step_by(every).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    fn fixed(level: &Level) -> f32 {
        match level {
            Level::Fixed(v) => *v,
            Level::Moving(points) => panic!("moves: {points:?}"),
        }
    }

    fn project() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        let t = p.add_track(TrackKind::Audio);
        p.tracks[t].volume_db = -6.0206;
        p.tracks[t].pan = 0.5;
        p
    }

    #[test]
    fn the_fader_and_the_knob_are_stated_as_they_are_heard() {
        let p = project();
        let mono = track_mix(&p, 0, Side::Mono, 48_000, 96_000);
        assert!((fixed(&mono.gain) - 0.5).abs() < 1e-3);
        assert!((fixed(&mono.pan) - 0.75).abs() < 1e-6);
        // Balance: the two sides keep their places, and the right one is the louder.
        let left = track_mix(&p, 0, Side::Left, 48_000, 96_000);
        let right = track_mix(&p, 0, Side::Right, 48_000, 96_000);
        assert_eq!((fixed(&left.pan), fixed(&right.pan)), (0.0, 1.0));
        let [l, r, ..] = pan_gains(0.5, 0.5, None);
        assert!((fixed(&left.gain) - l).abs() < 1e-3);
        assert!((fixed(&right.gain) - r).abs() < 1e-3);
        assert!(l < r);
    }

    #[test]
    fn volume_automation_moves_the_gain_and_leaves_the_pan() {
        let mut p = project();
        // Two seconds at 120 bpm: from 0 dB to -20 dB, then held.
        let lane = p.tracks[0].auto.lane_mut(AutoTarget::Volume);
        lane.extend([AutoPoint::new(0.0, 0.0), AutoPoint::new(4.0, -20.0)]);
        let mix = track_mix(&p, 0, Side::Mono, 48_000, 192_000);
        assert!((fixed(&mix.pan) - 0.75).abs() < 1e-6);
        let Level::Moving(points) = mix.gain else {
            panic!("the gain moves");
        };
        assert!(points.len() > 2 && points.len() < 200, "{}", points.len());
        let value = |frame: u64| {
            let i = points
                .partition_point(|q| q.0 <= frame)
                .clamp(1, points.len() - 1);
            let (a, b) = (points[i - 1], points[i]);
            a.1 + (b.1 - a.1) * (frame - a.0) as f32 / (b.0 - a.0) as f32
        };
        // Straight lines in gain follow the straight line in dB.
        for (frame, db) in [(0, 0.0), (24_000, -5.0), (48_000, -10.0), (96_000, -20.0)] {
            let expected = 10f32.powf(db / 20.0);
            assert!((value(frame) - expected).abs() < 0.005, "{frame}");
        }
        assert!((value(192_000) - 0.1).abs() < 0.005);
    }
}

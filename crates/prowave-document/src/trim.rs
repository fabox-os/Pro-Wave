//! Trim automation (Logic: the Trim switch of Touch and Latch): while a control is held, its
//! lane is not replaced but moved by as much as the control is moved from where the lane stood
//! when it was grabbed. The engine plays the lane as it was plus that offset, and the pass
//! writes the lane moved over the stretch it went over.

use prowave_engine::lane_value;

use crate::model::{AutoPoint, AutoTarget, Automation, Track};
use crate::region_automation::slice;

/// How long the lane takes to move to the offset at the start of a pass and back at its end,
/// in beats (a sixty-fourth), so it does not jump.
const RAMP: f64 = 1.0 / 64.0;

/// The pass in progress.
#[derive(Clone, Debug, PartialEq)]
pub struct TrimPass {
    pub target: AutoTarget,
    /// The lane as it was when the pass started.
    pub original: Vec<AutoPoint>,
    /// The lane's value when the control was grabbed: the offset is measured from it.
    pub reference: f32,
    start: f64,
    end: f64,
    /// The offset over time (beats and lane units), written like a lane.
    offsets: Vec<AutoPoint>,
    /// The offset last kept, so the newest point can move with the playhead until then.
    kept: Option<(f64, f32)>,
}

/// Offsets closer in beats than this are kept as one unless they move.
const STEP: f64 = 0.125;

impl TrimPass {
    /// Notes the offset at `beat`: the newest point moves with the playhead until it is worth
    /// keeping, as written automation is thinned.
    fn record(&mut self, beat: f64, offset: f32) {
        if !beat.is_finite() || !offset.is_finite() || self.offsets.len() >= Automation::MAX_POINTS
        {
            return;
        }
        let small = match self.target {
            AutoTarget::Volume => 0.1,
            AutoTarget::Pan => 0.01,
            AutoTarget::Fx { .. } | AutoTarget::Send { .. } | AutoTarget::Instrument { .. } => {
                0.004
            }
            AutoTarget::Position { .. } => 0.01,
        };
        let kept = self.kept.filter(|(b, _)| beat >= *b);
        match kept {
            Some((from, value)) => {
                self.offsets.retain(|p| p.beat <= from);
                self.offsets.push(AutoPoint::new(beat, offset));
                if beat - from < STEP && (offset - value).abs() < small {
                    return;
                }
            }
            None => {
                self.offsets.retain(|p| p.beat < beat);
                self.offsets.push(AutoPoint::new(beat, offset));
            }
        }
        self.kept = Some((beat, offset));
    }

    /// The lane `original` with the offsets of the pass added from its start to `end`.
    fn lane(&self) -> Vec<AutoPoint> {
        let (lo, hi) = Automation::range(self.target);
        let base = self.original.first().map_or(0.0, |p| p.value);
        let offsets = &self.offsets;
        let offset = |beat: f64| lane_value(offsets, beat).unwrap_or(0.0);
        let from = (self.start + RAMP).min(self.end);
        // The knots of the trimmed stretch: the lane's and the offset's.
        let mut beats: Vec<f64> = slice(&self.original, base, from, self.end.max(from))
            .iter()
            .map(|p| p.beat)
            .chain(offsets.iter().map(|p| p.beat))
            .filter(|&b| b >= from && b <= self.end)
            .chain([from, self.end])
            .collect();
        beats.sort_by(f64::total_cmp);
        beats.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        // Nothing of the old lane is before a pass that started at beat 0.
        let mut out = slice(&self.original, base, 0.0, self.start);
        out.extend(beats.iter().map(|&b| {
            let v = lane_value(&self.original, b).unwrap_or(base) + offset(b);
            AutoPoint::new(b, v.clamp(lo, hi))
        }));
        let back = self.end + RAMP;
        out.extend(slice(&self.original, base, back, f64::INFINITY));
        out.truncate(Automation::MAX_POINTS);
        out
    }
}

/// How much the control of `t` has moved from where the pass grabbed it, in lane units.
pub fn offset(t: &Track, target: AutoTarget) -> Option<(f32, &[AutoPoint])> {
    let pass = t.auto.trim_pass.as_ref().filter(|p| p.target == target)?;
    let value = crate::automation::current(t, target);
    Some((value - pass.reference, &pass.original))
}

/// Writes the pass of the held control up to `beat`: starts it when there is none.
pub fn write(t: &mut Track, target: AutoTarget, beat: f64) {
    let value = crate::automation::current(t, target);
    let restart = t
        .auto
        .trim_pass
        .as_ref()
        .is_none_or(|p| p.target != target || beat < p.start);
    if restart {
        let original = t.auto.lane(target).to_vec();
        let Some(reference) = lane_value(&original, beat) else {
            return;
        };
        t.auto.trim_pass = Some(TrimPass {
            target,
            original,
            reference,
            start: beat,
            end: beat,
            offsets: Vec::new(),
            kept: None,
        });
    }
    let Some(pass) = t.auto.trim_pass.as_mut() else {
        return;
    };
    pass.end = beat.max(pass.start);
    pass.record(beat, value - pass.reference);
    let lane = pass.lane();
    *t.auto.lane_mut(target) = lane;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AutoMode, Project, TrackKind};

    fn track_with_ramp() -> Track {
        let mut p = Project::empty();
        let i = p.add_track(TrackKind::Audio);
        let mut t = p.tracks.swap_remove(i);
        t.auto.mode = AutoMode::Touch;
        t.auto.trim = true;
        t.auto.volume = vec![AutoPoint::new(0.0, -20.0), AutoPoint::new(8.0, -4.0)];
        t
    }

    fn at(t: &Track, beat: f64) -> f32 {
        lane_value(&t.auto.volume, beat).unwrap_or(f32::NAN)
    }

    #[test]
    fn a_trim_pass_moves_the_lane_by_the_fader_move_and_leaves_the_rest() {
        let mut t = track_with_ramp();
        // Grabbed at beat 2, where the lane says -16 dB, and pushed 3 dB up.
        t.volume_db = -13.0;
        write(&mut t, AutoTarget::Volume, 2.0);
        for beat in [2.5, 3.0, 4.0] {
            write(&mut t, AutoTarget::Volume, beat);
        }
        for (beat, want) in [(1.0, -18.0), (2.5, -12.0), (3.5, -10.0), (6.0, -8.0)] {
            assert!(
                (at(&t, beat) - want).abs() < 0.05,
                "{beat}: {}",
                at(&t, beat)
            );
        }
        // Moved down while still held: what was passed keeps its offset.
        t.volume_db = -19.0;
        write(&mut t, AutoTarget::Volume, 5.0);
        write(&mut t, AutoTarget::Volume, 6.0);
        assert!((at(&t, 2.5) - -12.0).abs() < 0.05, "{}", at(&t, 2.5));
        assert!((at(&t, 5.5) - -12.0).abs() < 0.05, "{}", at(&t, 5.5));
        assert!((at(&t, 7.0) - -6.0).abs() < 0.05, "{}", at(&t, 7.0));
    }

    #[test]
    fn the_engine_gets_the_lane_as_it_was_and_the_offset() {
        let mut t = track_with_ramp();
        t.volume_db = -13.0;
        write(&mut t, AutoTarget::Volume, 2.0);
        let (offset, original) = offset(&t, AutoTarget::Volume).unwrap();
        assert!((offset - 3.0).abs() < 1e-4, "{offset}");
        assert_eq!(original.len(), 2);
    }
}

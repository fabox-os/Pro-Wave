//! The steps of the Step Editor's lanes: what each holds, and setting or clearing one.
use super::{most, Lane, StepLanes, STEP};
use crate::model::{Control, Note, Project, Region, Track, TrackKind};

/// Most steps and lanes shown.
pub const MOST_STEPS: usize = 4096;
/// The controllers Add Lane offers besides the notes: modulation, volume, pan, expression,
/// sustain, brightness and pitch bend.
pub const ADD_CONTROLS: [u8; 7] = [1, 7, 10, 11, 64, 74, crate::model::PITCH_BEND];

fn in_step(start: f32, step: usize) -> bool {
    let from = step as f32 * STEP;
    start >= from - 1e-3 && start < from + STEP - 1e-3
}

/// The step a start is in, as [`value`] reads it.
fn step_at(start: f32) -> usize {
    ((start + 1e-3) / STEP).floor().max(0.0) as usize
}

/// What step `step` of a lane holds: a note's velocity or the last controller value in it.
pub fn value(r: &Region, lane: Lane, step: usize) -> Option<u16> {
    match lane {
        Lane::Note(pitch) => r
            .notes
            .iter()
            .find(|n| n.pitch == pitch && in_step(n.start, step))
            .map(|n| u16::from(n.vel)),
        Lane::Control(num) => r
            .controls
            .iter()
            .filter(|c| c.num == num && c.chan == 0 && in_step(c.start, step))
            .max_by(|a, b| a.start.total_cmp(&b.start))
            .map(|c| c.val),
    }
}

/// What the steps `from..to` of a lane hold, as [`value`] reads each, in one pass over the
/// region.
pub fn values(r: &Region, lane: Lane, from: usize, to: usize) -> Vec<Option<u16>> {
    let mut out = vec![None; to.saturating_sub(from)];
    match lane {
        Lane::Note(pitch) => {
            for n in r.notes.iter().filter(|n| n.pitch == pitch) {
                let step = step_at(n.start);
                if step >= from && step < to && in_step(n.start, step) {
                    out[step - from].get_or_insert(u16::from(n.vel));
                }
            }
        }
        Lane::Control(num) => {
            let mut at = vec![f32::MIN; out.len()];
            for c in r.controls.iter().filter(|c| c.num == num && c.chan == 0) {
                let step = step_at(c.start);
                if step >= from && step < to && in_step(c.start, step) && c.start >= at[step - from]
                {
                    at[step - from] = c.start;
                    out[step - from] = Some(c.val);
                }
            }
        }
    }
    out
}

/// Sets a step's value, or clears it with `None`. Returns true if the region changed.
pub fn set(r: &mut Region, lane: Lane, step: usize, to: Option<u16>) -> bool {
    if step >= MOST_STEPS || value(r, lane, step) == to.map(|v| v.min(most(lane))) {
        return false;
    }
    let start = step as f32 * STEP;
    match lane {
        Lane::Note(pitch) => {
            let here = |n: &Note| n.pitch == pitch && in_step(n.start, step);
            match to {
                None => r.notes.retain(|n| !here(n)),
                Some(v) => {
                    let vel = v.clamp(1, 127) as u8;
                    match r.notes.iter_mut().find(|n| here(n)) {
                        Some(n) => n.vel = vel,
                        None => r.notes.push(Note {
                            start,
                            len: STEP,
                            pitch,
                            vel,
                            ..Note::default()
                        }),
                    }
                }
            }
        }
        Lane::Control(num) => {
            r.controls
                .retain(|c| !(c.num == num && c.chan == 0 && in_step(c.start, step)));
            if let Some(v) = to {
                r.controls.push(Control {
                    start,
                    num,
                    val: v.min(most(lane)),
                    chan: 0,
                });
                r.controls.sort_by(|a, b| a.start.total_cmp(&b.start));
            }
        }
    }
    true
}

/// The value a height in a lane stands for: `up` is how far above its foot, in parts of the
/// height a full step takes.
pub fn value_at(lane: Lane, up: f32) -> u16 {
    (up.clamp(0.0, 1.0) * f32::from(most(lane))).round() as u16
}

/// What a lane of track `t` is called.
pub fn lane_name(t: &Track, lane: Lane) -> String {
    match lane {
        Lane::Note(pitch) => {
            crate::step_editor::row_label(pitch, t.kind == TrackKind::Drummer, t.drums.as_ref())
        }
        Lane::Control(num) => crate::piano_lane::name(crate::piano_lane::LaneParam::Control(num)),
    }
}

/// The region the Step Editor shows: the Piano Roll's, unless it is a take folder.
pub fn region(p: &Project, s: &crate::ViewState) -> Option<(usize, usize)> {
    crate::piano_roll::target_region(p, s).filter(|&(t, r)| p.tracks[t].regions[r].folder.is_none())
}

/// How many steps region `(ti, ri)` has.
pub fn steps_of(p: &Project, (ti, ri): (usize, usize)) -> usize {
    let beats = p.region_len_beats(&p.tracks[ti].regions[ri]);
    ((beats / f64::from(STEP)).ceil() as usize).clamp(1, MOST_STEPS)
}

/// Brings the lanes in step with region `(ti, ri)`: those it starts with when it is another,
/// and with Auto Define a lane for what it has got since.
pub fn follow(state: &mut StepLanes, p: &Project, (ti, ri): (usize, usize)) {
    if state.shown_for != Some((ti, ri)) {
        state.shown_for = Some((ti, ri));
        state.lanes = super::lanes_of(&p.tracks[ti].regions[ri]);
    }
    if state.auto_define {
        super::ops::define(&mut state.lanes, &p.tracks[ti].regions[ri]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_steps_of_a_stretch_read_as_one_step_does() {
        let mut r = crate::model::Project::demo().tracks[0].regions[0].clone();
        r.notes = [0.0, 0.2499, 0.25, 0.4, 1.0, 7.5]
            .iter()
            .enumerate()
            .map(|(i, &start)| Note {
                start,
                pitch: 36,
                vel: 10 + i as u8,
                ..Note::default()
            })
            .collect();
        r.controls = [(0.3, 1), (0.26, 2), (0.26, 3), (2.0, 4)]
            .iter()
            .map(|&(start, val)| Control {
                start,
                num: 11,
                val,
                chan: 0,
            })
            .collect();
        for lane in [Lane::Note(36), Lane::Control(11), Lane::Note(40)] {
            let each: Vec<_> = (0..40).map(|k| value(&r, lane, k)).collect();
            assert_eq!(values(&r, lane, 0, 40), each, "{lane:?}");
            assert_eq!(values(&r, lane, 3, 6), each[3..6], "{lane:?}");
        }
    }
}

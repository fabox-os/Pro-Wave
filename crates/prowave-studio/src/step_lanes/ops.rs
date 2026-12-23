//! What the Step Editor's key commands do with the lanes of the region on show.
use super::lanes_of;
use super::most;
use super::Lane;
use super::StepLanes;
use super::MOST_LANES;
use crate::model::Control;
use crate::model::Note;
pub use crate::model::Project;
use crate::model::Region;
use crate::ViewState;

/// Copy Lane: the lane copied and what it held.
pub struct Copied {
    lane: Lane,
    /// (start, length, value) of each event.
    events: Vec<(f32, f32, u16)>,
}

#[cfg(any(test, feature = "test-support"))]
impl StepLanes {
    /// The lanes and what was copied, for the key command check.
    pub fn describe(&self) -> String {
        let copied = self.copied.as_ref().map(|c| (c.lane, c.events.len()));
        format!("{:?} {copied:?}", self.lanes)
    }
}

/// Adds a lane for each pitch and controller of the region that has none.
pub fn define(lanes: &mut Vec<Lane>, r: &Region) {
    let mut used = lanes_of(r);
    if r.notes.is_empty() && r.controls.is_empty() {
        used.clear();
    }
    for lane in used {
        super::add_lane(lanes, lane);
    }
}

/// The region the Step Editor works on, with the window open and its lanes read.
fn on<'a>(p: &'a mut Project, s: &'a mut ViewState) -> Option<(&'a mut Region, &'a mut StepLanes)> {
    let (t, r) = crate::piano_roll::target_region(p, s)?;
    let region = &mut p.tracks[t].regions[r];
    if region.folder.is_some() {
        return None;
    }
    let state = &mut s.step_lanes;
    if state.shown_for != Some((t, r)) {
        state.shown_for = Some((t, r));
        state.lanes = lanes_of(region);
    }
    state.open = true;
    state.selected = state.selected.min(state.lanes.len().saturating_sub(1));
    Some((region, state))
}

/// The lane after `lane` that is not on show yet: the next pitch down, or the next controller.
fn unused(lanes: &[Lane], lane: Lane) -> Option<Lane> {
    let next = |l: Lane| match l {
        Lane::Note(p) => Lane::Note(p.checked_sub(1).unwrap_or(127)),
        Lane::Control(n) => Lane::Control((n + 1) % 120),
    };
    std::iter::successors(Some(next(lane)), |&l| Some(next(l)))
        .take(128)
        .find(|l| !lanes.contains(l))
}

/// Create Lane: a new lane below the selected one.
pub fn create_lane(p: &mut Project, s: &mut ViewState) {
    let Some((_, state)) = on(p, s) else { return };
    if state.lanes.len() >= MOST_LANES {
        return;
    }
    let from = state.lanes.get(state.selected).copied();
    let Some(lane) = unused(&state.lanes, from.unwrap_or(Lane::Note(61))) else {
        return;
    };
    let at = (state.selected + 1).min(state.lanes.len());
    state.lanes.insert(at, lane);
    state.selected = at;
}

pub fn delete_lane(p: &mut Project, s: &mut ViewState) {
    let Some((_, state)) = on(p, s) else { return };
    if state.selected < state.lanes.len() {
        state.lanes.remove(state.selected);
        state.selected = state.selected.min(state.lanes.len().saturating_sub(1));
    }
}

pub fn step_lane(p: &mut Project, s: &mut ViewState, down: bool) {
    let Some((_, state)) = on(p, s) else { return };
    state.selected = if down {
        (state.selected + 1).min(state.lanes.len().saturating_sub(1))
    } else {
        state.selected.saturating_sub(1)
    };
}

pub fn events(r: &Region, lane: Lane) -> Vec<(f32, f32, u16)> {
    match lane {
        Lane::Note(pitch) => r
            .notes
            .iter()
            .filter(|n| n.pitch == pitch)
            .map(|n| (n.start, n.len, u16::from(n.vel)))
            .collect(),
        Lane::Control(num) => r
            .controls
            .iter()
            .filter(|c| c.num == num && c.chan == 0)
            .map(|c| (c.start, super::STEP, c.val))
            .collect(),
    }
}

pub fn copy_lane(p: &mut Project, s: &mut ViewState) {
    let Some((region, state)) = on(p, s) else {
        return;
    };
    let Some(&lane) = state.lanes.get(state.selected) else {
        return;
    };
    let events = events(region, lane);
    state.copied = Some(Copied { lane, events });
}

/// Paste Lane: what was copied replaces what the selected lane holds. Between notes and a
/// controller the values are scaled to what the lane takes.
pub fn paste_lane(p: &mut Project, s: &mut ViewState) {
    let Some((region, state)) = on(p, s) else {
        return;
    };
    let Some(&lane) = state.lanes.get(state.selected) else {
        return;
    };
    let Some(copied) = &state.copied else { return };
    let (from, to) = (u32::from(most(copied.lane)), u32::from(most(lane)));
    let scaled = |v: u16| (u32::from(v) * to / from.max(1)) as u16;
    match lane {
        Lane::Note(pitch) => {
            region.notes.retain(|n| n.pitch != pitch);
            region
                .notes
                .extend(copied.events.iter().map(|&(start, len, v)| Note {
                    start,
                    len,
                    pitch,
                    vel: scaled(v).clamp(1, 127) as u8,
                    ..Note::default()
                }));
            region.notes.sort_by(|a, b| a.start.total_cmp(&b.start));
        }
        Lane::Control(num) => {
            region.controls.retain(|c| c.num != num || c.chan != 0);
            region
                .controls
                .extend(copied.events.iter().map(|&(start, _, v)| Control {
                    start,
                    num,
                    val: scaled(v),
                    chan: 0,
                }));
            region.controls.sort_by(|a, b| a.start.total_cmp(&b.start));
        }
    }
    p.song_rev += 1;
}

pub fn toggle_auto_define(p: &mut Project, s: &mut ViewState) {
    s.step_lanes.auto_define = !s.step_lanes.auto_define;
    s.step_lanes.open = true;
    if let Some((region, state)) = on(p, s) {
        if state.auto_define {
            define(&mut state.lanes, region);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    #[test]
    fn a_lane_is_copied_to_another_and_lanes_come_and_go() {
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Instrument);
        let r = p.add_midi_region(t, 1.0, 1.0).unwrap();
        p.tracks[t].regions[r].notes.push(Note {
            start: 1.0,
            len: 0.5,
            pitch: 60,
            vel: 90,
            ..Note::default()
        });
        let mut s = ViewState::new();
        s.tracks.select_only(t, r);
        p.selected_track = t;
        copy_lane(&mut p, &mut s);
        create_lane(&mut p, &mut s);
        assert_eq!(s.step_lanes.lanes, [Lane::Note(60), Lane::Note(59)]);
        paste_lane(&mut p, &mut s);
        let pitches: Vec<u8> = p.tracks[t].regions[r]
            .notes
            .iter()
            .map(|n| n.pitch)
            .collect();
        assert_eq!(pitches, [60, 59]);
        delete_lane(&mut p, &mut s);
        assert_eq!(s.step_lanes.lanes, [Lane::Note(60)]);
        toggle_auto_define(&mut p, &mut s);
        assert_eq!(s.step_lanes.lanes, [Lane::Note(60), Lane::Note(59)]);
        step_lane(&mut p, &mut s, true);
        assert_eq!(s.step_lanes.selected, 1);
    }
}

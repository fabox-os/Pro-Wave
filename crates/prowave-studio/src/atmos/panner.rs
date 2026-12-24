//! The 3D Object Panner and the Surround Panner of a track, and the puck a placed track's
//! strip shows where its pan knob was. Dragging the puck is automation like any other control:
//! in Touch and Latch it is written while the project plays.
use super::{move_puck, placeable};
use crate::i18n::tr;
use crate::model::{AutoMode, AutoTarget, Project, Track};
use prowave_engine::spatial::Role;

/// The automation target a drag of the puck holds.
const HELD: AutoTarget = AutoTarget::Position { axis: 0 };

/// Where the track is at `beat`: its lanes while it plays them.
pub fn position_at(t: &Track, beat: f64) -> [f32; 3] {
    let mut at = t.params.spatial.position;
    for (axis, v) in at.iter_mut().enumerate() {
        let target = AutoTarget::Position { axis: axis as u8 };
        *v = t.auto.played(target, beat).unwrap_or(*v);
    }
    at
}

/// The puck can be moved: in Read the lanes rule.
pub fn editable(t: &Track) -> bool {
    !(t.auto.mode == AutoMode::Read && t.auto.spatial.iter().any(|l| !l.is_empty()))
}

/// Where the strip of track `i` shows the puck instead of its pan knob: its place in the room,
/// `None` when the knob stays.
pub fn strip_puck(p: &Project, i: usize) -> Option<[f32; 3]> {
    let t = p.tracks.get(i)?;
    if !p.atmos.on || t.params.spatial.role == Role::Stereo || t.output > 0 || !placeable(t) {
        return None;
    }
    Some(position_at(t, p.position_beats))
}

/// The puck was dragged to `to`.
pub fn move_to(p: &mut Project, i: usize, to: [f32; 3]) {
    if let Some(t) = p.tracks.get_mut(i).filter(|t| editable(t)) {
        move_puck(t, to);
    }
}

/// The puck was let go: automation stops writing.
pub fn release(p: &mut Project, i: usize) {
    let (beat, playing) = (p.position_beats, p.playing);
    if let Some(t) = p.tracks.get_mut(i) {
        crate::automation::released(t, HELD, beat, playing);
    }
}

/// The name of the way a track goes into the room.
pub fn role_label(role: Role) -> &'static str {
    match role {
        Role::Stereo => tr("Stereo"),
        Role::Surround => tr("Surround Panner"),
        Role::Object => tr("3D Object"),
    }
}

/// The ways a track can go into the room, in the order of the list.
pub const ROLES: [Role; 3] = [Role::Stereo, Role::Surround, Role::Object];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_placed_track_has_a_puck_and_a_drag_moves_it() {
        let mut p = Project::demo();
        assert_eq!(strip_puck(&p, 0), None);
        p.atmos.on = true;
        p.tracks[0].params.spatial.role = Role::Object;
        assert!(strip_puck(&p, 0).is_some());
        move_to(&mut p, 0, [-0.5, 0.5, 0.25]);
        assert_eq!(strip_puck(&p, 0), Some([-0.5, 0.5, 0.25]));
        release(&mut p, 0);
        p.tracks[0].output = 1;
        assert_eq!(strip_puck(&p, 0), None, "a bus places it");
    }
}

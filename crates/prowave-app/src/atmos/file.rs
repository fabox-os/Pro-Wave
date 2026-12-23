//! The room in the project file.

use crate::model::{AutoTarget, Project};
use crate::project_io::{points_from_doc, points_to_doc};
use prowave_engine::spatial::{Monitor, Placement, Role};
use prowave_project::{AtmosDoc, PlacementDoc};

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Stereo => "stereo",
        Role::Surround => "surround",
        Role::Object => "object",
    }
}

/// What the file keeps: nothing for a project that never used Atmos.
pub(crate) fn to_doc(p: &Project) -> Option<AtmosDoc> {
    let tracks: Vec<PlacementDoc> = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            t.params.spatial != Placement::default() || t.auto.spatial.iter().any(|l| !l.is_empty())
        })
        .map(|(track, t)| {
            let s = t.params.spatial;
            PlacementDoc {
                track,
                role: role_name(s.role).into(),
                position: s.position,
                size: s.size,
                spread: s.spread,
                lfe: s.lfe,
                stereo: s.stereo,
                lanes: std::array::from_fn(|axis| points_to_doc(&t.auto.spatial[axis])),
            }
        })
        .collect();
    let stereo_monitor = p.atmos.monitor == Monitor::Stereo;
    (p.atmos.on || stereo_monitor || !tracks.is_empty()).then_some(AtmosDoc {
        on: p.atmos.on,
        stereo_monitor,
        tracks,
    })
}

/// Puts what the file keeps into `p`, whose tracks are loaded, with every value made safe.
pub(crate) fn apply_doc(p: &mut Project, doc: Option<&AtmosDoc>) {
    let Some(doc) = doc else {
        return;
    };
    p.atmos.on = doc.on;
    p.atmos.monitor = if doc.stereo_monitor {
        Monitor::Stereo
    } else {
        Monitor::Binaural
    };
    for d in doc.tracks.iter().take(p.tracks.len()) {
        let Some(t) = p.tracks.get_mut(d.track) else {
            continue;
        };
        let role = match d.role.as_str() {
            "surround" => Role::Surround,
            "object" => Role::Object,
            _ => Role::Stereo,
        };
        t.params.spatial = Placement {
            role,
            position: d.position,
            size: d.size,
            spread: d.spread,
            lfe: d.lfe,
            stereo: d.stereo,
        }
        .sanitized();
        for (axis, lane) in d.lanes.iter().enumerate() {
            t.auto.spatial[axis] = points_from_doc(AutoTarget::Position { axis: axis as u8 }, lane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::waker::Waker;

    #[test]
    fn the_room_is_saved_and_loaded_and_bad_files_are_made_safe() {
        let mut p = Project::demo();
        assert_eq!(to_doc(&p), None);
        p.atmos.on = true;
        p.atmos.monitor = Monitor::Stereo;
        let t = &mut p.tracks[1];
        t.params.spatial = Placement {
            role: Role::Object,
            position: [0.5, -1.0, 0.75],
            size: 0.25,
            spread: 0.5,
            lfe: 0.0,
            stereo: false,
        };
        t.auto.set_point(AutoTarget::Position { axis: 2 }, 1.0, 0.5);
        let (doc, _) = crate::project_io::to_doc(&p);
        let waker = Waker::default();
        let (q, _) = crate::project_io::from_doc(&doc, std::path::Path::new("."), &waker);
        assert_eq!(q.atmos, p.atmos);
        assert_eq!(q.tracks[1].params.spatial, p.tracks[1].params.spatial);
        assert_eq!(q.tracks[1].auto.spatial, p.tracks[1].auto.spatial);
        let mut bad = to_doc(&p).expect("the room is in use");
        bad.tracks[0].position = [9.0, f32::NAN, -3.0];
        bad.tracks[0].role = "sideways".into();
        bad.tracks.push(PlacementDoc {
            track: 9_999,
            ..PlacementDoc::default()
        });
        let mut r = Project::demo();
        apply_doc(&mut r, Some(&bad));
        let s = r.tracks[1].params.spatial;
        assert_eq!((s.role, s.position), (Role::Stereo, [1.0, 1.0, 0.0]));
    }
}

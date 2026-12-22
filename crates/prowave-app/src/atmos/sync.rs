//! What the engine, and a render for a master, are told of a project's room.

use crate::model::{Project, Track, TrackKind};
use prowave_engine::spatial::{Role, Setup, StripSetup, MAX_OBJECTS};
use prowave_engine::MAX_TRACKS;

/// Whether a track of this kind can be placed: it makes a sound of its own.
pub(crate) fn placeable(t: &Track) -> bool {
    matches!(
        t.kind,
        TrackKind::Instrument
            | TrackKind::Audio
            | TrackKind::Drummer
            | TrackKind::Aria
            | TrackKind::Aux
    )
}

/// The room's settings. Object channels are given out in track order; the objects past the
/// limit stay in the bed.
pub(crate) fn setup(p: &Project) -> Setup {
    if !p.atmos.on {
        return Setup::default();
    }
    let mut used = 0;
    let strips = p
        .tracks
        .iter()
        .take(MAX_TRACKS)
        .map(|t| {
            let mut placement = t.params.spatial;
            // What plays into a bus reaches the room through the bus's strip.
            if t.output > 0 || !placeable(t) {
                placement.role = Role::Stereo;
            }
            let n = placement.objects();
            let first = if n > 0 && used + n <= MAX_OBJECTS {
                used += n;
                used - n
            } else {
                MAX_OBJECTS
            };
            StripSetup {
                placement,
                first_object: first as u8,
            }
        })
        .collect();
    Setup {
        active: true,
        monitor: p.atmos.monitor,
        strips,
    }
}

/// Where one object channel comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ObjectSource {
    pub track: usize,
    /// 0 or 1: the left or right of a stereo object.
    pub side: usize,
    /// The track has two objects.
    pub paired: bool,
}

/// The object channels of the room, in their order.
pub(crate) fn objects(p: &Project) -> Vec<ObjectSource> {
    let setup = setup(p);
    let mut out = Vec::new();
    for (track, s) in setup.strips.iter().enumerate() {
        let n = s.placement.objects();
        if n == 0 || usize::from(s.first_object) + n > MAX_OBJECTS {
            continue;
        }
        out.extend((0..n).map(|side| ObjectSource {
            track,
            side,
            paired: n == 2,
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objects_are_numbered_in_track_order_up_to_the_limit() {
        let mut p = Project::demo();
        assert_eq!(setup(&p), Setup::default());
        p.atmos.on = true;
        assert!(setup(&p).active);
        p.tracks[0].params.spatial.role = Role::Object;
        p.tracks[0].params.spatial.stereo = false;
        p.tracks[1].params.spatial.role = Role::Object;
        let got = objects(&p);
        assert_eq!(
            got.iter().map(|o| (o.track, o.side)).collect::<Vec<_>>(),
            [(0, 0), (1, 0), (1, 1)]
        );
        // A track that plays into a bus is in the bus's strip.
        p.tracks[1].output = 1;
        assert_eq!(objects(&p).len(), 1);
        p.tracks[1].output = 0;
        let many = p.tracks[1].clone();
        p.tracks
            .extend(std::iter::repeat_with(|| many.clone()).take(80));
        let got = objects(&p);
        assert!(got.len() <= MAX_OBJECTS && got.len() >= MAX_OBJECTS - 1);
        assert_eq!(setup(&p).objects(), got.len());
    }
}

//! Spotlight, the Solo tool of the Tracks area (Tool menu > Solo Tool): while the button is
//! held down on a region, the song plays from where it was pressed with only that region heard;
//! letting go stops it again (or goes on playing everything, when the song was playing before).
//!
//! The region is kept in `Project::spotlight` (not saved, not an undo step). The engine is not
//! told anything new: `engine_sync` leaves every other region out of the song it sends while it
//! is set, as it leaves out muted regions ([`heard`]).
pub use crate::model::Project;
use crate::model::Region;

/// Whether region `r` (index `ri`) of track `ti` is heard: it is not muted, and no other region
/// is held with the Solo tool.
pub fn heard(p: &Project, ti: usize, ri: usize, r: &Region) -> bool {
    !r.params.mute && p.spotlight.is_none_or(|x| x == (ti, ri))
}

/// The Solo tool is pressed on region `(t, r)` at `at` (quarter notes): the song plays from
/// there with that region alone. Returns whether the song was playing before, to be given back
/// to [`end`]; `None` while recording, or when there is no such region: nothing changes.
pub fn begin(p: &mut Project, (t, r): (usize, usize), at: f64) -> Option<bool> {
    if p.recording || p.tracks.get(t).and_then(|x| x.regions.get(r)).is_none() {
        return None;
    }
    let was = p.playing;
    p.spotlight = Some((t, r));
    p.position_beats = at.max(0.0);
    p.playing = true;
    p.song_rev += 1;
    Some(was)
}

/// The button is let go: every region is heard again, and the song stops unless it was playing
/// before the press.
pub fn end(p: &mut Project, was_playing: bool) {
    p.spotlight = None;
    p.playing = was_playing;
    p.song_rev += 1;
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{Note, TrackKind};

    fn project() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        p.add_track(TrackKind::Instrument);
        for (ti, regions) in [(0, 2), (1, 1)] {
            for k in 0..regions {
                let ri = p.add_empty_region(ti, 1.0 + 4.0 * k as f32).unwrap();
                p.tracks[ti].regions[ri].notes.push(Note {
                    start: 0.0,
                    len: 1.0,
                    pitch: 60,
                    vel: 100,
                    ..Default::default()
                });
            }
        }
        p
    }

    fn notes(p: &Project) -> usize {
        crate::engine_sync::song_notes_for_test(p).len()
    }

    #[test]
    fn only_the_held_region_is_heard_and_letting_go_gives_everything_back() {
        let mut p = project();
        assert_eq!(notes(&p), 3);
        let rev = p.song_rev;
        let was = begin(&mut p, (0, 1), 6.0).unwrap();
        assert!(!was);
        assert!(p.playing);
        assert_eq!(p.position_beats, 6.0);
        assert!(p.song_rev > rev, "the engine gets the song again");
        assert_eq!(notes(&p), 1, "the held region alone");
        assert!(heard(&p, 0, 1, &p.tracks[0].regions[1]));
        assert!(!heard(&p, 0, 0, &p.tracks[0].regions[0]));
        assert!(!heard(&p, 1, 0, &p.tracks[1].regions[0]));
        end(&mut p, was);
        assert!(!p.playing);
        assert_eq!(notes(&p), 3);
    }

    #[test]
    fn it_gives_the_song_back_playing_when_it_was_playing_and_does_nothing_while_recording() {
        let mut p = project();
        p.playing = true;
        let was = begin(&mut p, (1, 0), 0.0).unwrap();
        assert!(was);
        end(&mut p, was);
        assert!(p.playing, "it was playing before the press");
        p.recording = true;
        assert!(begin(&mut p, (0, 0), 0.0).is_none());
        assert!(p.spotlight.is_none());
        p.recording = false;
        assert!(begin(&mut p, (9, 0), 0.0).is_none(), "no such region");
    }

    #[test]
    fn a_muted_region_stays_silent_even_when_held() {
        let mut p = project();
        p.tracks[0].regions[1].params.mute = true;
        begin(&mut p, (0, 1), 0.0).unwrap();
        assert_eq!(notes(&p), 0);
    }
}

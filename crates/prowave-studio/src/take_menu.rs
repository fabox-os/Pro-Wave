//! Record > New Take and Delete Take (Logic Pro: take recording and take folders).
//!
//! While recording, New Take ends the pass and starts the next one from where the recording
//! began. Stopped, it records a new take onto the selected MIDI region: the region becomes a
//! take folder whose comp plays the newest take. Delete Take removes the take of the selected
//! folder that plays at the playhead (or the one the folder starts with).
use crate::menu_features::Feature;
pub use crate::model::Project;
pub use crate::model::TrackKind;
use crate::ViewState;

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled,
    apply,
    ..Feature::NONE
};

const LABELS: &[&str] = &["New Take", "Delete Take"];

/// The selected region, when a take can be recorded onto it: a MIDI region that is not made
/// from settings (Pattern, Drummer) on an instrument track.
fn midi_region(p: &Project, s: &ViewState) -> Option<(usize, usize)> {
    let (t, r) = s.tracks.selected?;
    let track = p.tracks.get(t)?;
    let region = track.regions.get(r)?;
    let plays_midi = matches!(track.kind, TrackKind::Instrument | TrackKind::ExternalMidi);
    (plays_midi && region.audio.is_none() && region.generated.is_none()).then_some((t, r))
}

/// The selected region, when it is a take folder.
fn folder(p: &Project, s: &ViewState) -> Option<(usize, usize)> {
    let (t, r) = s.tracks.selected?;
    let region = p.tracks.get(t)?.regions.get(r)?;
    region.folder.as_ref().map(|_| (t, r))
}

fn enabled(label: &str, p: &Project, s: &ViewState) -> bool {
    match label {
        "New Take" => s.rec.active() || midi_region(p, s).is_some(),
        _ => !s.rec.active() && folder(p, s).is_some(),
    }
}

fn apply(label: &str, p: &mut Project, s: &mut ViewState) {
    match label {
        "New Take" => new_take(p, s),
        _ => delete_take(p, s),
    }
}

fn new_take(p: &mut Project, s: &mut ViewState) {
    if s.rec.active() {
        s.rec.next_take(p);
        return;
    }
    let Some((t, r)) = midi_region(p, s) else {
        return;
    };
    p.selected_track = t;
    p.position_beats = p.region_start_beats(&p.tracks[t].regions[r]);
    s.rec.record_onto(p, t, r);
    p.recording = true;
    p.playing = true;
}

fn delete_take(p: &mut Project, s: &mut ViewState) {
    let Some((t, r)) = folder(p, s) else { return };
    let start = p.region_start_beats(&p.tracks[t].regions[r]);
    let at = (p.position_beats - start) as f32;
    let region = &mut p.tracks[t].regions[r];
    let Some(mut takes) = region.folder.take() else {
        return;
    };
    let victim = takes
        .take_at(at)
        .or_else(|| takes.comp.first().map(|c| c.take))
        .unwrap_or(0);
    takes.remove_take(victim);
    if takes.takes.len() > 1 {
        region.folder = Some(takes);
        s.status = crate::audio_takes::apply(p, t, r);
    } else {
        // One take left: an ordinary region again.
        let last = takes.takes.pop().unwrap_or_default();
        region.notes = last.notes;
        region.controls = last.controls;
        if last.audio.is_some() {
            region.audio = last.audio;
        }
    }
    p.song_rev += 1;
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{Note, Take, TakeFolder};
    use crate::recorder::{self, LiveNote, Outcome};

    fn note(pitch: u8) -> Note {
        Note {
            start: 0.0,
            len: 1.0,
            pitch,
            vel: 90,
            ..Default::default()
        }
    }

    /// One empty instrument track with a one-bar region holding pitch 60, selected.
    fn project() -> (Project, ViewState) {
        let mut p = Project::empty();
        p.count_in = false;
        p.tracks.truncate(1);
        p.tracks[0].regions.clear();
        let r = p.add_midi_region(0, 3.0, 1.0).unwrap();
        p.tracks[0].regions[r].notes = vec![note(60)];
        p.selected_track = 0;
        let mut s = ViewState::new();
        s.tracks.select_only(0, r);
        (p, s)
    }

    /// Plays one note of the recording, one beat after the current position, and stops.
    fn play(p: &mut Project, s: &mut ViewState, pitch: u8) {
        let at = p.position_beats;
        recorder::update(&mut s.rec, p, &[]);
        p.position_beats = at + 0.5;
        recorder::update(&mut s.rec, p, &[LiveNote::On { pitch, vel: 90 }]);
        p.position_beats = at + 1.5;
        recorder::update(&mut s.rec, p, &[LiveNote::Off { pitch }]);
    }

    #[test]
    fn a_new_take_on_a_region_makes_it_a_take_folder_playing_the_new_one() {
        let (mut p, mut s) = project();
        assert!(enabled("New Take", &p, &s));
        apply("New Take", &mut p, &mut s);
        assert!(p.recording && p.playing);
        assert_eq!(p.position_beats, 8.0, "from the region's start");
        play(&mut p, &mut s, 67);
        p.playing = false;
        assert_eq!(
            recorder::update(&mut s.rec, &mut p, &[]),
            Outcome::Finished(Some((0, 0)))
        );
        assert_eq!(p.tracks[0].regions.len(), 1);
        let region = &p.tracks[0].regions[0];
        assert!(!region.params.mute);
        let folder = region.folder.as_ref().unwrap();
        assert_eq!(folder.takes.len(), 2);
        assert_eq!(region.notes[0].pitch, 67);
    }

    #[test]
    fn new_take_while_recording_keeps_the_pass_and_starts_over() {
        let (mut p, mut s) = project();
        p.tracks[0].regions.clear();
        s.tracks.clear_selection();
        p.position_beats = 4.0;
        p.recording = true;
        p.playing = true;
        recorder::update(&mut s.rec, &mut p, &[]);
        play(&mut p, &mut s, 62);
        assert!(enabled("New Take", &p, &s));
        apply("New Take", &mut p, &mut s);
        assert_eq!(p.position_beats, 4.0);
        play(&mut p, &mut s, 65);
        p.playing = false;
        recorder::update(&mut s.rec, &mut p, &[]);
        let region = &p.tracks[0].regions[0];
        let folder = region.folder.as_ref().unwrap();
        assert_eq!(folder.takes.len(), 2);
        assert_eq!(folder.takes[0].notes[0].pitch, 62);
        assert_eq!(region.notes[0].pitch, 65);
    }

    #[test]
    fn delete_take_removes_the_playing_take_and_ends_the_folder_with_one_left() {
        let (mut p, mut s) = project();
        let takes = [60, 64, 67].map(|pitch| Take {
            notes: vec![note(pitch)],
            controls: Vec::new(),
            audio: None,
        });
        let region = &mut p.tracks[0].regions[0];
        let folder = TakeFolder::new(takes.to_vec(), 4.0);
        folder.apply(&mut region.notes, &mut region.controls);
        region.folder = Some(folder);
        assert!(enabled("Delete Take", &p, &s));
        apply("Delete Take", &mut p, &mut s);
        let region = &p.tracks[0].regions[0];
        assert_eq!(region.folder.as_ref().unwrap().takes.len(), 2);
        assert_eq!(region.notes[0].pitch, 64, "the take before takes over");
        apply("Delete Take", &mut p, &mut s);
        let region = &p.tracks[0].regions[0];
        assert!(region.folder.is_none());
        assert_eq!(region.notes[0].pitch, 60);
        assert!(!enabled("Delete Take", &p, &s));
    }
}

//! What the engine is told besides the notes so that each note plays as written: its
//! Articulation ID (for Pro Wave's instruments) and its MPE member channel. Both go as
//! controls on the timeline at the note's start, which the engine takes before the notes of
//! the same beat.
use crate::model::Region;
use crate::model::Track;
pub use crate::model::TrackKind;
use prowave_engine::ControlEvent;
use prowave_engine::NoteEvent;
use prowave_instruments::ARTICULATION_CONTROL;
use prowave_instruments::CONTROL_OUT_CHANNEL;
use prowave_instruments::NOTE_OUT_CHANNEL;

fn control(beat: f64, track: u16, number: u8, value: u16) -> ControlEvent {
    ControlEvent {
        beat,
        track,
        number,
        value,
    }
}

/// The controls of one region. A control on an MPE member channel is announced as such: an
/// external instrument gets it on that channel, and in the engine it moves only the notes of
/// that channel.
pub fn region_controls(r: &Region, origin: f64, track: u16, out: &mut Vec<ControlEvent>) {
    for c in &r.controls {
        let Some(c) = c.repaired() else { continue };
        let beat = origin + f64::from(c.start);
        if c.chan != 0 {
            out.push(control(beat, track, CONTROL_OUT_CHANNEL, u16::from(c.chan)));
        }
        out.push(control(beat, track, c.num, c.val));
    }
}

/// The setups of the notes of track `ti`, when it uses articulations or member channels.
pub fn note_setups(
    p: &crate::model::Project,
    ti: usize,
    track: u16,
    t: &Track,
    out: &mut Vec<ControlEvent>,
) {
    let external = t.kind == TrackKind::ExternalMidi;
    let uses = |f: fn(&crate::model::Note) -> u8| {
        t.regions.iter().any(|r| r.notes.iter().any(|n| f(n) != 0))
    };
    let arts = !external && uses(|n| n.art);
    let channels = uses(|n| n.chan);
    if !arts && !channels {
        return;
    }
    // The same notes, with the same timing, as `engine_sync` plays.
    let mut events: Vec<NoteEvent> = Vec::new();
    let mut sources = Vec::new();
    for (ri, r) in t.regions.iter().enumerate() {
        if !crate::spotlight::heard(p, ti, ri, r) {
            continue;
        }
        let first = std::iter::once((p.region_start_beats(r), f64::INFINITY));
        // Region Inspector > Clip Length cuts the region's own notes, not its repeats.
        let end = if r.params.midi.clip_length {
            p.region_end_beats(r)
        } else {
            f64::INFINITY
        };
        for (origin, play) in first.chain(p.loop_repeats(r)) {
            let until = if play.is_finite() { origin + play } else { end };
            for (event, note) in crate::engine_sync::region_notes_with_source(
                t,
                r,
                origin,
                track,
                &p.groove_templates,
            ) {
                if event.start_beat < until - 1e-9 {
                    events.push(event);
                    sources.push(note);
                }
            }
        }
    }
    if t.params.follow_groove && !t.params.groove {
        if let Some(groove) = crate::groove::template(p) {
            crate::groove::apply(&mut events, &groove);
        }
    }
    for (event, note) in events.iter().zip(sources) {
        let key = u16::from(event.pitch) << 8;
        if arts {
            let value = key | u16::from(note.art);
            out.push(control(
                event.start_beat,
                track,
                ARTICULATION_CONTROL,
                value,
            ));
        }
        if channels {
            let value = key | u16::from(note.chan);
            out.push(control(event.start_beat, track, NOTE_OUT_CHANNEL, value));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Control, Note, Project};

    fn setups(p: &Project, ti: usize) -> Vec<(f64, u8, u16)> {
        let mut out = Vec::new();
        note_setups(p, ti, ti as u16, &p.tracks[ti], &mut out);
        out.iter().map(|c| (c.beat, c.number, c.value)).collect()
    }

    fn with_notes(kind: TrackKind, notes: Vec<Note>) -> (Project, usize) {
        let mut p = Project::empty();
        let ti = p.add_track(kind);
        let mut r = Project::demo().tracks[0].regions[0].clone();
        r.start_bar = 1.0;
        r.notes = notes;
        r.controls.clear();
        p.tracks[ti].regions.push(r);
        (p, ti)
    }

    fn note(start: f32, pitch: u8, art: u8, chan: u8) -> Note {
        Note {
            start,
            len: 0.5,
            pitch,
            vel: 90,
            art,
            chan,
            score: Default::default(),
        }
    }

    #[test]
    fn articulations_are_set_before_each_note_with_its_transposed_pitch() {
        let (mut p, ti) = with_notes(
            TrackKind::Instrument,
            vec![note(0.0, 60, 3, 0), note(1.0, 62, 0, 0)],
        );
        p.tracks[ti].params.transpose = 12;
        assert_eq!(
            setups(&p, ti),
            [
                (0.0, ARTICULATION_CONTROL, (72 << 8) | 3),
                (1.0, ARTICULATION_CONTROL, 74 << 8),
            ]
        );
        // No articulation anywhere: nothing is added.
        p.tracks[ti].regions[0].notes[0].art = 0;
        assert!(setups(&p, ti).is_empty());
    }

    #[test]
    fn member_channels_reach_the_instrument_that_plays_the_note() {
        let notes = vec![note(0.0, 60, 0, 1), note(0.0, 64, 0, 2)];
        let (mut p, ti) = with_notes(TrackKind::ExternalMidi, notes);
        p.tracks[ti].regions[0].controls = vec![Control {
            start: 0.0,
            num: crate::model::PITCH_BEND,
            val: 9000,
            chan: 2,
        }];
        for kind in [TrackKind::ExternalMidi, TrackKind::Instrument] {
            p.tracks[ti].kind = kind;
            assert_eq!(
                setups(&p, ti),
                [
                    (0.0, NOTE_OUT_CHANNEL, (60 << 8) | 1),
                    (0.0, NOTE_OUT_CHANNEL, (64 << 8) | 2),
                ]
            );
            let mut out = Vec::new();
            region_controls(&p.tracks[ti].regions[0], 0.0, ti as u16, &mut out);
            assert_eq!(
                out.iter().map(|c| (c.number, c.value)).collect::<Vec<_>>(),
                [(CONTROL_OUT_CHANNEL, 2), (crate::model::PITCH_BEND, 9000)]
            );
        }
    }
}

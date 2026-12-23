//! What a track plays and where it goes, read from the project: the signal route of a
//! strip and the notes of a region as they sound.
use crate::model::{Project, Region, Track, TrackKind};
use prowave_engine::{InputSource, NoteEvent, Route, SendSpec};

/// Where track `i`'s signal goes: its sends, for an Aux strip the bus it listens to, and for an
/// audio track monitoring a bus the bus it hears.
pub fn route_of(p: &Project, i: usize) -> Route {
    let Some(t) = p.tracks.get(i) else {
        return Route::default();
    };
    // An audio track whose input is a bus hears it while its I button is on (as a device input
    // is heard), through the strip that is fed from the bus. So does a Drum Machine's track,
    // which adds what its pads' tracks play into the bus.
    let pads = crate::drum_tracks::is_drum_stack(t);
    let input_bus = match t.input {
        _ if pads => t.aux_bus,
        InputSource::Bus(bus) if t.kind == TrackKind::Audio && t.monitor => bus,
        _ => 0,
    };
    let mut route = Route {
        bus_in: if pads { 0 } else { p.aux_bus_of(i) },
        input_bus,
        output: t.output,
        ..Route::default()
    };
    // An Aux strip does not send (a loop through the buses would never end).
    if t.kind != TrackKind::Aux {
        for (slot, s) in route.sends.iter_mut().zip(&t.sends) {
            if let Some(bus) = s.bus {
                *slot = SendSpec {
                    bus,
                    level: s.level,
                    pre: s.pre,
                    tap: s.tap,
                };
            }
        }
    }
    route.sanitized()
}

/// Notes of one MIDI region as the engine should play them, with the Region Inspector
/// (quantize, transpose, velocity) and Track Inspector (transpose, velocity, key and
/// velocity limits) applied non-destructively, as Logic does on playback.
pub fn region_notes(
    t: &Track,
    r: &Region,
    origin: f64,
    track: u16,
    grooves: &[crate::groove::Saved],
) -> Vec<NoteEvent> {
    // An Aria track's notes are sung (its regions' sound plays); they are not played.
    if t.kind == TrackKind::Aria {
        return Vec::new();
    }
    region_notes_with_source(t, r, origin, track, grooves)
        .map(|(event, _)| event)
        .collect()
}

/// [`region_notes`], each event with the note it comes from, as the region plays it.
pub fn region_notes_with_source(
    t: &Track,
    r: &Region,
    origin: f64,
    track: u16,
    grooves: &[crate::groove::Saved],
) -> impl Iterator<Item = (NoteEvent, crate::model::Note)> {
    let (rp, tp) = (r.params, t.params);
    let played = rp.midi.play(&r.notes, rp.quantize, grooves);
    played.into_iter().filter_map(move |n| {
        let start = n.start;
        let pitch =
            n.pitch as i32 + rp.transpose as i32 + rp.loop_shift as i32 + tp.transpose as i32;
        let vel = (n.vel as i32 + rp.velocity as i32 + tp.velocity as i32).clamp(1, 127);
        let in_keys = (tp.key_limit.0 as i32..=tp.key_limit.1 as i32).contains(&pitch);
        let in_vels = (tp.vel_limit.0 as i32..=tp.vel_limit.1 as i32).contains(&vel);
        (in_keys && in_vels && (0..=127).contains(&pitch)).then_some((
            NoteEvent {
                start_beat: origin + start as f64,
                end_beat: origin + (start + n.len) as f64,
                pitch: pitch as u8,
                vel: vel as u8,
                track,
            },
            n,
        ))
    })
}

/// Region Inspector > Clip Length: the region's own notes end where it ends.
pub fn clip_length(p: &Project, r: &Region, notes: &mut Vec<NoteEvent>) {
    if r.params.midi.clip_length {
        let end = p.region_end_beats(r);
        notes.retain(|n| n.start_beat < end - 1e-9);
        notes
            .iter_mut()
            .for_each(|n| n.end_beat = n.end_beat.min(end));
    }
}

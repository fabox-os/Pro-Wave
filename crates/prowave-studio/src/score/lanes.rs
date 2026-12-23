//! The staves the Score Editor shows, one grand staff per lane: the region on show, each voice
//! of its chords on its own staff (Explode Polyphony), or the tracks of its stack, or of the
//! whole song, over its time (Explode Folders).
use crate::model::Note;
pub use crate::model::Project;
pub use crate::model::TrackKind;

/// The most lanes drawn.
const MAX_LANES: usize = 32;
/// The most staves Explode Polyphony makes of one region.
const MAX_VOICES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lane {
    pub ti: usize,
    pub ri: usize,
    /// The voice shown, highest first; `None`: every note.
    pub voice: Option<usize>,
}

/// Which voice each note is in: of the notes starting together, the highest is voice 0.
pub fn voices(notes: &[Note]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by(|&a, &b| {
        notes[a]
            .start
            .total_cmp(&notes[b].start)
            .then(notes[b].pitch.cmp(&notes[a].pitch))
    });
    let mut out = vec![0; notes.len()];
    let mut start = f32::NEG_INFINITY;
    let mut rank = 0;
    for i in order {
        if (notes[i].start - start).abs() > 1e-2 {
            start = notes[i].start;
            rank = 0;
        }
        out[i] = rank.min(MAX_VOICES - 1);
        rank += 1;
    }
    out
}

/// The notes of a lane and, for each, its index in the region.
pub fn lane_notes(p: &Project, lane: Lane) -> (Vec<Note>, Vec<usize>) {
    let notes = &p.tracks[lane.ti].regions[lane.ri].notes;
    match lane.voice {
        None => (notes.clone(), (0..notes.len()).collect()),
        Some(v) => {
            let of = voices(notes);
            let chosen: Vec<usize> = (0..notes.len()).filter(|&i| of[i] == v).collect();
            (chosen.iter().map(|&i| notes[i]).collect(), chosen)
        }
    }
}

/// The tracks Explode Folders shows with `ti`: its track stack, or every track.
fn family(p: &Project, ti: usize) -> Vec<usize> {
    let mut top = ti;
    while top > 0 && p.tracks[top].indent > 0 {
        top -= 1;
    }
    let depth = p.tracks[top].indent;
    let inside = p.tracks[top + 1..].iter().take_while(|t| t.indent > depth);
    let stacked = top..top + 1 + inside.count();
    if stacked.len() > 1 {
        stacked.collect()
    } else {
        (0..p.tracks.len()).collect()
    }
}

/// The lanes for the region `ri` of track `ti`, with its own first when nothing is exploded.
pub fn lanes(p: &Project, ti: usize, ri: usize) -> Vec<Lane> {
    let settings = &p.extras.score;
    let mut regions = Vec::new();
    if settings.explode_folders {
        let shown = &p.tracks[ti].regions[ri];
        let from = p.region_start_beats(shown);
        let to = from + p.region_len_beats(shown);
        for t in family(p, ti) {
            let track = &p.tracks[t];
            if track.kind == TrackKind::Audio || !track.kind.has_regions() {
                continue;
            }
            // The first region of the track that plays at the same time.
            let found = track.regions.iter().position(|r| {
                let start = p.region_start_beats(r);
                r.audio.is_none()
                    && r.folder.is_none()
                    && start < to - 1e-6
                    && start + p.region_len_beats(r) > from + 1e-6
            });
            let found = if t == ti { Some(ri) } else { found };
            regions.extend(found.map(|r| (t, r)));
        }
    } else {
        regions.push((ti, ri));
    }
    let mut out = Vec::new();
    for (t, r) in regions {
        if settings.explode_polyphony {
            let notes = &p.tracks[t].regions[r].notes;
            let count = voices(notes).into_iter().max().map_or(1, |v| v + 1);
            out.extend((0..count).map(|v| Lane {
                ti: t,
                ri: r,
                voice: Some(v),
            }));
        } else {
            out.push(Lane {
                ti: t,
                ri: r,
                voice: None,
            });
        }
    }
    out.truncate(MAX_LANES);
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn note(start: f32, pitch: u8) -> Note {
        Note {
            start,
            len: 1.0,
            pitch,
            vel: 90,
            ..Default::default()
        }
    }

    #[test]
    fn exploding_gives_each_voice_and_track_its_own_lane() {
        let notes = [note(0.0, 60), note(0.0, 67), note(1.0, 62), note(0.0, 64)];
        assert_eq!(voices(&notes), [2, 0, 0, 1]);

        let mut p = Project::empty();
        let a = p.add_track(TrackKind::Instrument);
        let b = p.add_track(TrackKind::Instrument);
        for t in [a, b] {
            let r = p.add_midi_region(t, 1.0, 1.0).unwrap();
            p.tracks[t].regions[r].notes = notes.to_vec();
        }
        assert_eq!(lanes(&p, a, 0).len(), 1);
        p.extras.score.explode_folders = true;
        assert_eq!(lanes(&p, a, 0).len(), 2);
        p.extras.score.explode_polyphony = true;
        let all = lanes(&p, a, 0);
        assert_eq!(all.len(), 6);
        let (second, at) = lane_notes(&p, all[1]);
        assert_eq!((second[0].pitch, at), (64, vec![3]));
    }
}

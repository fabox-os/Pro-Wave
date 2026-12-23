//! Groove Track (Logic: Track > Track Header > Groove Track): one track sets the feel, and the
//! tracks that follow it play their notes with its timing. The groove is how far, on average,
//! the groove track's hits sit from each sixteenth of the bar (ahead, behind, swung); a note
//! of a following track near a sixteenth is moved by that much instead of its own distance.
//!
//! A MIDI groove track gives its notes' starts; an audio one the hits found in its recordings,
//! read in the background whenever its regions or the tempo change. Following MIDI tracks are
//! moved as they play; following audio tracks get Flex markers (see `groove_follow`).
use crate::model::{Project, TrackKind};
pub use prowave_document::groove::*;
use std::sync::mpsc::Receiver;

use crate::waker::Waker;
use crate::ViewState;
use std::sync::mpsc::channel;
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;
/// Reading the audio groove track's recordings for their hits.
#[derive(Default)]
pub struct GrooveState {
    pub job: Option<(u64, HitsJob)>,
    /// The song the following audio tracks were last looked at (see `groove_follow`).
    pub followed: Option<(u64, u64)>,
}

/// The hits found (beats), or why the recordings could not be read.
type HitsJob = Receiver<Result<Vec<f64>, String>>;

/// What the audio groove track's hits depend on: its recordings, where they are, the tempo.
fn audio_key(p: &Project, i: usize) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |w: u64| h = (h ^ w).wrapping_mul(0x0000_0100_0000_01b3);
    let map = p.tempo_map();
    for r in &p.tracks[i].regions {
        if let Some(a) = &r.audio {
            for b in a.file.path.to_string_lossy().bytes() {
                mix(u64::from(b));
            }
            mix(map.seconds_at(p.region_start_beats(r)).to_bits());
            mix(u64::from(r.params.mute));
            let (start, len) = a.part();
            mix(start);
            mix(len);
        }
    }
    mix(u64::from(p.tempo.to_bits()));
    for c in &p.tempo_changes {
        mix(c.beat.to_bits());
        mix(u64::from(c.bpm.to_bits()));
    }
    h.max(1)
}

/// Keeps the audio groove track's hits up to date. Call once per frame.
pub fn poll(waker: &Waker, p: &mut Project, s: &mut ViewState) {
    if let Some((key, rx)) = &s.groove.job {
        match rx.try_recv() {
            Err(TryRecvError::Empty) => {
                waker.wake_after(std::time::Duration::from_millis(100));
                return;
            }
            Err(TryRecvError::Disconnected) => s.groove.job = None,
            Ok(result) => {
                let key = *key;
                s.groove.job = None;
                match result {
                    Ok(hits) => {
                        p.groove_onsets = Arc::new(hits);
                        p.groove_key = key;
                        p.song_rev += 1;
                    }
                    Err(e) => {
                        // Not tried again until something changes.
                        p.groove_key = key;
                        s.status = Some(crate::i18n::trf("Groove Track: {}", &[&e]));
                    }
                }
            }
        }
    }
    let Some(i) = groove_track(p).filter(|i| p.tracks[*i].kind == TrackKind::Audio) else {
        return;
    };
    let key = audio_key(p, i);
    if key == p.groove_key || s.groove.job.is_some() {
        return;
    }
    let map = p.tempo_map();
    // Each region: its file, where it starts in seconds, and the part of the file it plays in
    // seconds (the whole file when it plays all of it).
    let files: Vec<(prowave_engine::AudioFile, f64, (f64, f64))> = p.tracks[i]
        .regions
        .iter()
        .filter(|r| !r.params.mute)
        .filter_map(|r| {
            let a = r.audio.as_ref()?;
            let sr = f64::from(a.file.sample_rate.max(1));
            let (start, len) = a.part();
            let span = if a.plays_part() {
                (start as f64 / sr, (start + len) as f64 / sr)
            } else {
                (0.0, f64::INFINITY)
            };
            Some((
                a.file.clone(),
                map.seconds_at(p.region_start_beats(r)),
                span,
            ))
        })
        .collect();
    let (tx, rx) = channel();
    let spawned = std::thread::Builder::new()
        .name("prowave-groove".into())
        .spawn(move || {
            let mut hits = Vec::new();
            // Regions of the same file (a loop repeated) are read once.
            let mut read: std::collections::HashMap<std::path::PathBuf, Vec<f64>> =
                Default::default();
            for (file, at, (from, to)) in &files {
                if !read.contains_key(&file.path) {
                    match file.analyze() {
                        Ok(found) => {
                            read.insert(file.path.clone(), found.onsets);
                        }
                        Err(e) => {
                            let _ = tx.send(Err(e.to_string()));
                            return;
                        }
                    }
                }
                // Only the hits inside the part the region plays, placed where that part starts.
                hits.extend(
                    read[&file.path]
                        .iter()
                        .filter(|&&o| o >= *from && o < *to)
                        .map(|&o| map.beat_at(*at + (o - *from))),
                );
                if hits.len() > 2_000_000 {
                    break;
                }
            }
            let _ = tx.send(Ok(hits));
        });
    if spawned.is_ok() {
        s.groove.job = Some((key, rx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Note;
    use prowave_engine::NoteEvent;

    fn note(start: f64) -> NoteEvent {
        NoteEvent {
            start_beat: start,
            end_beat: start + 0.2,
            pitch: 60,
            vel: 100,
            track: 0,
        }
    }

    #[test]
    fn the_groove_is_the_average_distance_from_each_sixteenth() {
        // Swung eighths: the off-beat eighth (slot 2) is late by 0.08, the downbeats on time.
        let hits: Vec<f64> = (0..8)
            .flat_map(|b| [b as f64, b as f64 + 0.5 + 0.08])
            .collect();
        let t = template_of(&hits, 4.0).unwrap();
        assert_eq!(t.slots.len(), 16);
        assert!(t.slots[0].abs() < 1e-9);
        assert!((t.slots[2] - 0.08).abs() < 1e-9);
        assert_eq!(
            (t.slots[1], t.slots[3]),
            (0.0, 0.0),
            "no hits there: the grid"
        );
        assert!(template_of(&[], 4.0).is_none());
        // Hits far from any sixteenth do not count.
        assert!(template_of(&[0.125, 1.375], 4.0).is_none());
    }

    #[test]
    fn a_groove_keeps_each_beat_of_the_bar_apart() {
        // A late snare on beats 2 and 4, kicks on time on 1 and 3.
        let hits = [0.0, 1.05, 2.0, 3.05];
        let t = template_of(&hits, 4.0).unwrap();
        assert!(t.slots[0].abs() < 1e-9 && t.slots[8].abs() < 1e-9);
        assert!((t.slots[4] - 0.05).abs() < 1e-9 && (t.slots[12] - 0.05).abs() < 1e-9);
        assert!((t.quantize(4.9) - 5.05).abs() < 1e-9, "the next bar too");
        assert!((t.quantize(6.01) - 6.0).abs() < 1e-9);
        // Sixteenths the groove has no hit on take the average of their place in a beat.
        assert!((t.slots[1]).abs() < 1e-9);
        assert_ne!(t.fingerprint(), Template::default().fingerprint());
    }

    #[test]
    fn following_notes_take_the_groove() {
        let t = Template {
            slots: vec![0.0, 0.0, 0.08, -0.02],
            ..Default::default()
        };
        let mut notes = vec![note(1.0), note(1.5), note(1.51), note(1.75), note(1.125)];
        apply(&mut notes, &t);
        let starts: Vec<f64> = notes.iter().map(|n| n.start_beat).collect();
        assert!((starts[0] - 1.0).abs() < 1e-9);
        assert!((starts[1] - 1.58).abs() < 1e-9);
        assert!(
            (starts[2] - 1.58).abs() < 1e-9,
            "its own lateness is replaced"
        );
        assert!((starts[3] - 1.73).abs() < 1e-9);
        assert!(
            (starts[4] - 1.125).abs() < 1e-9,
            "a thirty-second between is left"
        );
        assert!(notes
            .iter()
            .all(|n| (n.end_beat - n.start_beat - 0.2).abs() < 1e-9));
        // A note at the very start cannot go before it.
        let mut first = vec![note(0.0)];
        apply(
            &mut first,
            &Template {
                slots: vec![-0.05, 0.0, 0.0, 0.0],
                ..Default::default()
            },
        );
        assert_eq!(first[0].start_beat, 0.0);
    }

    #[test]
    fn a_midi_groove_track_moves_the_tracks_that_follow_it() {
        let mut p = Project::demo();
        p.tracks.truncate(2);
        for t in &mut p.tracks {
            t.kind = TrackKind::Instrument;
            t.regions.truncate(1);
            t.regions[0].start_bar = 1.0;
            t.regions[0].params = Default::default();
        }
        // Track 0 swings its off-beats by a twelfth of a beat; track 1 plays straight.
        p.tracks[0].regions[0].notes = (0..8)
            .map(|k| Note {
                start: k as f32 * 0.5 + if k % 2 == 1 { 1.0 / 12.0 } else { 0.0 },
                len: 0.25,
                pitch: 40,
                vel: 100,
                ..Default::default()
            })
            .collect();
        p.tracks[1].regions[0].notes = (0..8)
            .map(|k| Note {
                start: k as f32 * 0.5,
                len: 0.25,
                pitch: 60,
                vel: 100,
                ..Default::default()
            })
            .collect();
        set_groove_track(&mut p, Some(0));
        assert_eq!(groove_track(&p), Some(0));
        p.tracks[1].params.follow_groove = true;
        let played = crate::engine_sync::song_notes_for_test(&p);
        let off: Vec<f64> = played
            .iter()
            .filter(|n| n.pitch == 60)
            .map(|n| n.start_beat - (n.start_beat * 2.0).round() / 2.0)
            .collect();
        assert!(off.iter().any(|d| (d - 1.0 / 12.0).abs() < 1e-3), "{off:?}");
        // Not following: straight again.
        p.tracks[1].params.follow_groove = false;
        let played = crate::engine_sync::song_notes_for_test(&p);
        assert!(played
            .iter()
            .filter(|n| n.pitch == 60)
            .all(|n| (n.start_beat * 2.0 - (n.start_beat * 2.0).round()).abs() < 1e-6));
        // Only one groove track at a time.
        set_groove_track(&mut p, Some(1));
        assert!(!p.tracks[0].params.groove && p.tracks[1].params.groove);
        assert!(!p.tracks[1].params.follow_groove);
    }
}

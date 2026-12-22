//! Groove Track (Logic: Track > Track Header > Groove Track): one track sets the feel, and the
//! tracks that follow it play their notes with its timing. The groove is how far, on average,
//! the groove track's hits sit from each sixteenth of the bar (ahead, behind, swung); a note
//! of a following track near a sixteenth is moved by that much instead of its own distance.
//!
//! A MIDI groove track gives its notes' starts; an audio one the hits found in its recordings,
//! read in the background whenever its regions or the tempo change. Following MIDI tracks are
//! moved as they play; following audio tracks get Flex markers (see `groove_follow`).
use crate::model::{Project, TrackKind};
use crate::UiState;
use prowave_engine::NoteEvent;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// How far from a sixteenth a hit or note may be and still belong to it, in beats.
const NEAR: f64 = 0.1;
/// The most sixteenths a groove has (a bar of 32 quarter notes).
pub const MAX_SLOTS: usize = 128;

/// A groove: how far (beats) from each sixteenth of a bar the hits sit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Template {
    pub slots: Vec<f64>,
    /// The velocity and length (beats) at each sixteenth, when the groove was taken from
    /// notes; 0 where it has none, empty for a groove taken from audio.
    pub vels: Vec<f64>,
    pub lens: Vec<f64>,
}

impl Template {
    /// The distance from the grid the groove has at the sixteenth `grid` (beats).
    fn offset(&self, grid: f64) -> f64 {
        self.slot(grid).map_or(0.0, |i| self.slots[i])
    }

    /// Which of the groove's sixteenths `grid` (beats) falls on.
    pub fn slot(&self, grid: f64) -> Option<usize> {
        let n = self.slots.len() as i64;
        (n > 0).then(|| ((grid * 4.0).round() as i64).rem_euclid(n) as usize)
    }

    /// Where the groove puts something played at `beat`: its nearest sixteenth, moved as the
    /// groove moves that one.
    pub fn quantize(&self, beat: f64) -> f64 {
        let grid = (beat * 4.0).round() / 4.0;
        (grid + self.offset(grid)).max(0.0)
    }

    /// A number that changes with the groove.
    pub fn fingerprint(&self) -> u64 {
        self.slots
            .iter()
            .fold(0xcbf2_9ce4_8422_2325u64, |h, x| {
                (h ^ x.to_bits()).wrapping_mul(0x0000_0100_0000_01b3)
            })
            .max(1)
    }
}

/// A groove saved in the project (Logic: Make Groove Template).
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub name: String,
    pub template: Template,
}

/// Makes `t` the groove track (or no track, with `None`).
pub fn set_groove_track(p: &mut Project, t: Option<usize>) {
    for (i, track) in p.tracks.iter_mut().enumerate() {
        track.params.groove = Some(i) == t;
        if Some(i) == t {
            track.params.follow_groove = false;
        }
    }
    p.groove_onsets = Arc::new(Vec::new());
    p.groove_key = 0;
    p.song_rev += 1;
}

/// The groove track's index.
pub fn groove_track(p: &Project) -> Option<usize> {
    p.tracks.iter().position(|t| t.params.groove)
}

/// Where the groove track plays its hits, in beats from the song's start.
fn groove_hits(p: &Project) -> Vec<f64> {
    let Some(i) = groove_track(p) else {
        return Vec::new();
    };
    let t = &p.tracks[i];
    if t.kind == TrackKind::Audio {
        return p.groove_onsets.to_vec();
    }
    t.regions
        .iter()
        .filter(|r| !r.params.mute)
        .flat_map(|r| {
            let origin = p.region_start_beats(r);
            r.notes.iter().map(move |n| origin + f64::from(n.start))
        })
        .collect()
}

/// The groove of the groove track, if there is one with hits.
pub fn template(p: &Project) -> Option<Template> {
    template_of(&groove_hits(p), p.bar_len(0))
}

/// The average distance of `hits` (beats from a bar line) from each sixteenth of a bar of
/// `bar` quarter notes. A sixteenth with no hits near it takes the average of the same
/// sixteenth of the other beats, else it keeps the grid.
pub fn template_of(hits: &[f64], bar: f64) -> Option<Template> {
    let n = if bar.is_finite() {
        ((bar * 4.0).round() as usize).clamp(4, MAX_SLOTS)
    } else {
        16
    };
    let mut sum = vec![0.0f64; n];
    let mut count = vec![0usize; n];
    let (mut beat_sum, mut beat_count) = ([0.0f64; 4], [0usize; 4]);
    for x in hits.iter().filter(|x| x.is_finite()) {
        let grid = (x * 4.0).round() / 4.0;
        let d = x - grid;
        if d.abs() <= NEAR {
            let k = (grid * 4.0).round() as i64;
            let slot = k.rem_euclid(n as i64) as usize;
            sum[slot] += d;
            count[slot] += 1;
            beat_sum[k.rem_euclid(4) as usize] += d;
            beat_count[k.rem_euclid(4) as usize] += 1;
        }
    }
    if count.iter().all(|c| *c == 0) {
        return None;
    }
    let slots = (0..n)
        .map(|i| {
            if count[i] > 0 {
                sum[i] / count[i] as f64
            } else {
                beat_sum[i % 4] / beat_count[i % 4].max(1) as f64
            }
        })
        .collect();
    Some(Template {
        slots,
        ..Default::default()
    })
}

/// Moves notes near a sixteenth to the groove's place for it.
pub fn apply(notes: &mut [NoteEvent], groove: &Template) {
    for n in notes {
        let grid = (n.start_beat * 4.0).round() / 4.0;
        let d = n.start_beat - grid;
        if d.abs() > NEAR {
            continue;
        }
        let shift = groove.offset(grid) - d;
        // Never before the song's start, and a note keeps its length.
        let shift = shift.max(-n.start_beat);
        n.start_beat += shift;
        n.end_beat += shift;
    }
}

/// Reading the audio groove track's recordings for their hits.
#[derive(Default)]
pub struct GrooveState {
    job: Option<(u64, HitsJob)>,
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
pub fn poll(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if let Some((key, rx)) = &s.groove.job {
        match rx.try_recv() {
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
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
                art: 0,
                chan: 0,
            })
            .collect();
        p.tracks[1].regions[0].notes = (0..8)
            .map(|k| Note {
                start: k as f32 * 0.5,
                len: 0.25,
                pitch: 60,
                vel: 100,
                art: 0,
                chan: 0,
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

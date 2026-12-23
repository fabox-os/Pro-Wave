//! Ending a MIDI recording.
use super::*;

pub(super) fn close(note: &mut Note, now: f64) {
    note.len = ((now as f32) - note.start).max(MIN_LEN);
}

pub fn finish(rec: &mut Recorder, p: &mut Project) -> Outcome {
    let Some((t, r)) = rec.target.take() else {
        return Outcome::Nothing;
    };
    if rec.onto.is_some() {
        return finish_onto(rec, p, t, r);
    }
    let open = std::mem::take(&mut rec.open);
    let mut cycle_len = rec.cycle_len.take();
    let earlier = std::mem::take(&mut rec.takes);
    p.recording = false;
    let mut now = (p.position_beats - rec.start_beat).max(0.0);
    if let Some(len) = cycle_len {
        now = now.min(len);
    }
    if !is_recording_region(p, t, r) {
        return Outcome::Finished(None);
    }
    // Takes made with New Take without a cycle are as long as the longest one, in whole bars.
    if cycle_len.is_none() && !earlier.is_empty() {
        let region = &p.tracks[t].regions[r];
        let longest = earlier
            .iter()
            .flat_map(|take| &take.notes)
            .chain(&region.notes)
            .map(|n| f64::from(n.start + n.len))
            .fold(now, f64::max);
        let bars = bars_between(p, rec.start_beat, longest).ceil().max(1.0);
        let start_bar = p.beats_to_bar(rec.start_beat);
        cycle_len = Some(p.bar_to_beats(start_bar + f64::from(bars)) - rec.start_beat);
    }
    let bars_between_len = cycle_len.map_or(0.0, |len| bars_between(p, rec.start_beat, len));
    let region = &mut p.tracks[t].regions[r];
    for i in open.into_values() {
        close(&mut region.notes[i], now);
    }
    if let Some(len) = cycle_len {
        // Every pass is a take; the passes where nothing was played are dropped.
        let mut takes = earlier;
        takes.push(Take {
            notes: std::mem::take(&mut region.notes),
            controls: std::mem::take(&mut region.controls),
            audio: None,
        });
        takes.retain(|t| !t.notes.is_empty());
        region.len_bars = bars_between_len;
        region.name = region.name.trim_start_matches('*').to_string();
        match takes.len() {
            0 => {
                p.tracks[t].regions.remove(r);
                return Outcome::Finished(None);
            }
            1 => {
                let take = takes.remove(0);
                region.notes = take.notes;
                region.controls = take.controls;
            }
            _ => {
                let folder = TakeFolder::new(takes, len as f32);
                folder.apply(&mut region.notes, &mut region.controls);
                region.folder = Some(folder);
            }
        }
        p.song_rev += 1;
        return Outcome::Finished(Some((t, r)));
    }
    if region.notes.is_empty() {
        p.tracks[t].regions.remove(r);
        return Outcome::Finished(None);
    }
    // The region ends on a bar line, covering everything that was played.
    let end = region
        .notes
        .iter()
        .map(|n| (n.start + n.len) as f64)
        .chain(region.controls.iter().map(|c| c.start as f64))
        .fold(now, f64::max);
    let end_bars = bars_between(p, rec.start_beat, end);
    let region = &mut p.tracks[t].regions[r];
    region.len_bars = end_bars.ceil().max(1.0);
    region.name = region.name.trim_start_matches('*').to_string();
    p.song_rev += 1;
    Outcome::Finished(Some((t, r)))
}

/// Ends a New Take recording: what was played is added to the region as its newest take.
pub(super) fn finish_onto(rec: &mut Recorder, p: &mut Project, t: usize, r: usize) -> Outcome {
    let open = std::mem::take(&mut rec.open);
    rec.cycle_len = None;
    let earlier = std::mem::take(&mut rec.takes);
    p.recording = false;
    let now = (p.position_beats - rec.start_beat).max(0.0);
    let Some((onto_t, onto_r, _)) = rec.onto else {
        return Outcome::Finished(None);
    };
    rec.forget_onto(p);
    if !is_recording_region(p, t, r) {
        return Outcome::Finished(None);
    }
    let mut recorded = p.tracks[t].regions.remove(r);
    for i in open.into_values() {
        close(&mut recorded.notes[i], now);
    }
    let Some(len) = p
        .tracks
        .get(onto_t)
        .and_then(|t| t.regions.get(onto_r))
        .map(|region| p.region_len_beats(region) as f32)
    else {
        return Outcome::Finished(None);
    };
    let mut takes = earlier;
    takes.push(Take {
        notes: recorded.notes,
        controls: recorded.controls,
        audio: None,
    });
    for take in &mut takes {
        take.notes.retain(|n| n.start < len);
        for n in &mut take.notes {
            n.len = n.len.min(len - n.start);
        }
        take.controls.retain(|c| c.start < len);
    }
    takes.retain(|take| !take.notes.is_empty());
    if takes.is_empty() {
        return Outcome::Finished(Some((onto_t, onto_r)));
    }
    let region = &mut p.tracks[onto_t].regions[onto_r];
    let mut folder = region.folder.take().unwrap_or_else(|| {
        let first = Take {
            notes: region.notes.clone(),
            controls: region.controls.clone(),
            audio: None,
        };
        TakeFolder::new(vec![first], len)
    });
    folder.takes.extend(takes);
    let newest = folder.takes.len() - 1;
    folder.swipe(newest, 0.0, folder.len);
    folder.apply(&mut region.notes, &mut region.controls);
    region.folder = Some(folder);
    region.generated = None;
    p.song_rev += 1;
    Outcome::Finished(Some((onto_t, onto_r)))
}

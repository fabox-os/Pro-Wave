//! What several command modules need: the selected regions and changing a region's ends.
use crate::model::{Project, Region};
use crate::UiState;

/// Two positions closer than this (in quarter notes) are the same.
pub(super) const EPS: f64 = 1e-6;

/// The selected regions that exist.
pub(super) fn selection(p: &Project, s: &UiState) -> Vec<(usize, usize)> {
    s.tracks
        .selection()
        .into_iter()
        .filter(|&(t, r)| p.tracks.get(t).is_some_and(|t| r < t.regions.len()))
        .collect()
}

/// Every region of the song.
pub(super) fn every_region(p: &Project) -> Vec<(usize, usize)> {
    p.tracks
        .iter()
        .enumerate()
        .flat_map(|(t, track)| (0..track.regions.len()).map(move |r| (t, r)))
        .collect()
}

pub(super) fn span(p: &Project, (t, r): (usize, usize)) -> (f64, f64) {
    let region = &p.tracks[t].regions[r];
    (p.region_start_beats(region), p.region_end_beats(region))
}

/// Selects exactly `picked`, and the first one's track.
pub(super) fn select(p: &mut Project, s: &mut UiState, picked: &[(usize, usize)]) {
    s.tracks.clear_selection();
    if let Some(&(t, _)) = picked.first() {
        p.selected_track = t;
        s.tracks.select_many(picked);
    }
}

/// Changes every selected region and has the engine rebuild the song if anything changed.
pub(super) fn each_region(
    p: &mut Project,
    s: &UiState,
    mut change: impl FnMut(&mut Region) -> bool,
) {
    let mut changed = false;
    for (t, r) in selection(p, s) {
        changed |= change(&mut p.tracks[t].regions[r]);
    }
    if changed {
        p.song_rev += 1;
    }
}

/// Makes the region start and end at these beats (quarter notes), as dragging its ends does:
/// audio shows more or less of its recording, notes stay where they are in the song.
pub(super) fn set_span(p: &mut Project, (t, r): (usize, usize), start: f64, end: f64) {
    let (old_start, old_end) = span(p, (t, r));
    let start = start.max(0.0);
    let same = (start - old_start).abs() < EPS && (end - old_end).abs() < EPS;
    if same || end <= start + 1e-3 {
        return;
    }
    let region = &p.tracks[t].regions[r];
    if region.folder.is_none() {
        if let Some(audio) = &region.audio {
            let rate = f64::from(audio.file.sample_rate.max(1));
            let (from, len) = audio.part();
            let (from, to) = (from as f64 / rate, (from + len) as f64 / rate);
            let map = p.tempo_map();
            let from = from + map.seconds_at(start) - map.seconds_at(old_start);
            let to = to + map.seconds_at(end) - map.seconds_at(old_end);
            crate::audio_editor_wave::trim(p, (t, r), from, to);
            return;
        }
    }
    if start > old_start + EPS {
        if let Some(right) = crate::region_edit::split_region(p, t, r, start) {
            let right = p.tracks[t].regions.remove(right);
            p.tracks[t].regions[r] = right;
        }
    } else if start < old_start - EPS {
        let by = (old_start - start) as f32;
        let bar = p.beats_to_bar(start) as f32 + 1.0;
        let end_bar = p.beats_to_bar(old_end) as f32 + 1.0;
        let region = &mut p.tracks[t].regions[r];
        region.notes.iter_mut().for_each(|n| n.start += by);
        region.controls.iter_mut().for_each(|c| c.start += by);
        region.start_bar = bar;
        region.len_bars = end_bar - bar;
    }
    let (start, now_end) = span(p, (t, r));
    if end < now_end - EPS {
        if end > start + EPS {
            if let Some(right) = crate::region_edit::split_region(p, t, r, end) {
                p.tracks[t].regions.remove(right);
            }
        }
    } else if end > now_end + EPS {
        let end_bar = p.beats_to_bar(end) as f32 + 1.0;
        let region = &mut p.tracks[t].regions[r];
        region.len_bars = end_bar - region.start_bar;
    }
    p.song_rev += 1;
}

/// The bars (from 0) of the cycle locators, at least one.
pub(super) fn locator_bars(p: &Project) -> (u32, u32) {
    let from = p.beats_to_bar(p.cycle_start).round().max(0.0) as u32;
    let to = p.beats_to_bar(p.cycle_end).round().max(0.0) as u32;
    (from, to.max(from + 1))
}

/// The longest recording whose transients a key command reads while the user waits.
const MAX_ANALYSED_FRAMES: u64 = 48_000 * 60 * 10;

/// The transients of audio region `(t, r)` between its ends, in quarter notes of the song.
pub(super) fn transient_beats(p: &Project, s: &mut UiState, at: (usize, usize)) -> Vec<f64> {
    let (start, end) = span(p, at);
    let mut found = recording_transients(p, s, at);
    found.retain(|&beat| beat > start + 1e-4 && beat < end - 1e-4);
    found
}

/// The transients of the whole recording of audio region `(t, r)`, placed in the song: those
/// outside the region are where its ends can be moved to.
pub(super) fn recording_transients(
    p: &Project,
    s: &mut UiState,
    (t, r): (usize, usize),
) -> Vec<f64> {
    let Some(audio) = p.tracks[t].regions[r].audio.as_ref() else {
        return Vec::new();
    };
    let flex = audio.flex.as_ref();
    let source = match flex.and_then(|f| f.transients.clone()) {
        Some(edited) => edited,
        None => {
            let path = crate::flex_edit::recording_path(audio).to_path_buf();
            let strength = s
                .key_commands
                .memory
                .strength
                .entry(path)
                .or_insert_with_key(|path| {
                    prowave_engine::AudioFile::open(path)
                        .ok()
                        .filter(|f| f.frames <= MAX_ANALYSED_FRAMES)
                        .and_then(|f| f.analyze().ok())
                        .map(|a| a.strength)
                        .unwrap_or_default()
                });
            prowave_engine::transients(strength, flex.map_or(0.5, |f| f.sensitivity))
        }
    };
    let map = p.tempo_map();
    let origin = map.seconds_at(crate::flex_edit::file_origin(p, t, r));
    source
        .into_iter()
        .map(|at| map.beat_at(origin + flex.map_or(at, |f| f.place_of(at))))
        .collect()
}

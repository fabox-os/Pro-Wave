//! What the Smart Tempo Editor's key commands do with its beats and its picture.
use crate::i18n::tr;
use crate::model::Project;
use crate::smart_tempo::audio_of;
use crate::UiState;
use prowave_engine::STRENGTH_RATE;

/// A beat this near the playhead is the one there, in seconds.
const NEAR: f64 = 0.1;
/// How much of the file the picture shows before it was ever drawn, in seconds.
const UNDRAWN: f64 = 4.0;
const MOST_BEATS: usize = 20_000;

/// The region in the editor, as the commands need it.
#[derive(Clone, Copy)]
pub(crate) struct Shown {
    /// The playhead, in seconds into the file.
    pub playhead: f64,
    /// The length of the file, in seconds.
    pub secs: f64,
    /// Beats in a bar.
    pub num: usize,
}

/// What the editor shows, or a note to open it.
pub(crate) fn shown(p: &Project, s: &mut UiState) -> Option<Shown> {
    let num = usize::from(p.sig.0.max(1));
    let e = &s.tracks.tempo_editor;
    if e.multitrack && !e.multi.strength.is_empty() {
        let secs = e.multi.strength.len() as f64 / STRENGTH_RATE;
        let playhead = p.tempo_map().seconds_at(p.position_beats).clamp(0.0, secs);
        s.tracks.tempo_editor.window = true;
        return Some(Shown {
            playhead,
            secs,
            num,
        });
    }
    let found = s
        .tracks
        .tempo_editor
        .target
        .as_ref()
        .and_then(|&(t, r, _)| {
            let a = audio_of(p, t, r)?;
            let start = p.region_start_beats(&p.tracks[t].regions[r]);
            let into = p.tempo_map().seconds_at(p.position_beats) - p.tempo_map().seconds_at(start);
            let secs = a.file.duration_secs();
            let skipped = a.part().0 as f64 / f64::from(a.file.sample_rate.max(1));
            Some(Shown {
                playhead: (into + skipped).clamp(0.0, secs),
                secs,
                num: usize::from(p.sig.0.max(1)),
            })
        });
    match found {
        Some(_) => s.tracks.tempo_editor.window = true,
        None => s.status = Some(tr("Open a region in the Smart Tempo Editor first").into()),
    }
    found
}

/// The beat within `reach` seconds of `at`.
fn near(beats: &[f64], at: f64, reach: f64) -> Option<usize> {
    let gap = |i: &usize| (beats[*i] - at).abs();
    (0..beats.len())
        .filter(|i| gap(i) <= reach)
        .min_by(|a, b| gap(a).total_cmp(&gap(b)))
}

/// Tap Tempo: a beat at the playhead.
pub(crate) fn tap(s: &mut UiState, at: Shown) {
    s.tracks.tempo_editor.beats_mut().add(at.playhead);
}

/// Tap Downbeat: a beat at the playhead, unless one is there, and the first of a bar.
pub(crate) fn tap_downbeat(s: &mut UiState, at: Shown) {
    let found = s.tracks.tempo_editor.beats_mut();
    found.bake();
    let i = near(&found.beats, at.playhead, NEAR).or_else(|| found.add(at.playhead));
    if let Some(i) = i {
        found.set_downbeat(i, at.num);
    }
}

/// Set Downbeat to Playhead: the nearest beat moves to the playhead and starts a bar.
pub(crate) fn downbeat_here(s: &mut UiState, at: Shown) {
    let found = s.tracks.tempo_editor.beats_mut();
    found.bake();
    let beat = found.tempo().map_or(0.5, |bpm| 60.0 / bpm);
    match near(&found.beats, at.playhead, beat / 2.0) {
        Some(i) => {
            found.move_to(i, at.playhead);
            found.set_downbeat(i, at.num);
        }
        None => tap_downbeat(s, at),
    }
}

pub(crate) fn scroll(s: &mut UiState, at: Shown, forward: bool) {
    let view = &mut s.tracks.tempo_editor.view;
    let visible = if view.visible > 0.0 {
        view.visible
    } else {
        UNDRAWN
    };
    let by = if forward { visible } else { -visible } / 2.0;
    view.left = (view.left + by).clamp(0.0, at.secs);
}

pub(crate) fn center(s: &mut UiState, at: Shown) {
    let view = &mut s.tracks.tempo_editor.view;
    let visible = if view.visible > 0.0 {
        view.visible
    } else {
        UNDRAWN
    };
    view.left = (at.playhead - visible / 2.0).max(0.0);
}

pub(crate) fn select(s: &mut UiState, from: f64, to: f64) {
    s.tracks.tempo_editor.view.selection = (to > from).then_some((from, to));
}

/// The beats in the selection (all of them when nothing is selected), as `first..end`.
fn chosen(beats: &[f64], selection: Option<(f64, f64)>) -> (usize, usize) {
    let (from, to) = selection.unwrap_or((0.0, f64::MAX));
    let first = beats.partition_point(|b| *b < from);
    let end = beats.partition_point(|b| *b <= to);
    (first, end.max(first))
}

/// Set Average Tempo: the beats of the selection stand evenly apart.
pub(crate) fn average(s: &mut UiState) {
    let e = &mut s.tracks.tempo_editor;
    let selection = e.view.selection;
    let found = e.beats_mut();
    found.bake();
    let (first, end) = chosen(&found.beats, selection);
    if end - first < 3 {
        return;
    }
    let beats = &mut found.beats[first..end];
    let start = beats[0];
    let step = (beats[beats.len() - 1] - start) / (beats.len() - 1) as f64;
    for (i, b) in beats.iter_mut().enumerate() {
        *b = start + step * i as f64;
    }
}

/// Extends the tempo at the start of the selection back to the beginning of the file, or the
/// tempo at its end on to the end of the file.
pub(crate) fn extend(s: &mut UiState, at: Shown, to_end: bool) {
    let e = &mut s.tracks.tempo_editor;
    let selection = e.view.selection;
    let found = e.beats_mut();
    found.bake();
    let beats = &mut found.beats;
    let (first, end) = chosen(beats, selection);
    if end - first < 2 {
        return;
    }
    if to_end {
        let step = beats[end - 1] - beats[end - 2];
        let mut t = beats[end - 1] + step;
        beats.truncate(end);
        while step > 0.0 && t < at.secs && beats.len() < MOST_BEATS {
            beats.push(t);
            t += step;
        }
    } else {
        let step = beats[first + 1] - beats[first];
        let mut t = beats[first] - step;
        let mut before = Vec::new();
        while step > 0.0 && t >= 0.0 && before.len() < MOST_BEATS {
            before.push(t);
            t -= step;
        }
        before.reverse();
        let added = before.len();
        beats.splice(..first, before);
        // The bars stay where they were.
        let moved = added as isize - first as isize;
        let num = at.num.max(1) as isize;
        found.downbeat = (found.downbeat as isize + moved).rem_euclid(num) as usize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::smart_tempo_beats::Beats;

    fn state(beats: &[f64]) -> UiState {
        let mut s = UiState::new();
        s.tracks.tempo_editor.found = Beats::new(beats.to_vec());
        s
    }

    const AT: Shown = Shown {
        playhead: 2.2,
        secs: 4.0,
        num: 4,
    };

    #[test]
    fn beats_are_tapped_and_the_downbeat_set_at_the_playhead() {
        let mut s = state(&[0.5, 1.0, 1.5, 2.0, 2.5]);
        tap(&mut s, AT);
        assert_eq!(s.tracks.tempo_editor.found.beats[4], 2.2);
        downbeat_here(&mut s, AT);
        assert_eq!(s.tracks.tempo_editor.found.downbeat, 0);
        let mut s = state(&[0.5, 1.0, 1.5, 2.0, 2.5]);
        downbeat_here(&mut s, AT);
        let found = &s.tracks.tempo_editor.found;
        assert_eq!((found.beats[3], found.downbeat), (2.2, 3));
    }

    #[test]
    fn the_tempo_of_a_selection_is_averaged_and_extended() {
        let mut s = state(&[1.0, 1.4, 2.0, 2.5, 3.2]);
        select(&mut s, 0.9, 2.6);
        average(&mut s);
        let beats = s.tracks.tempo_editor.found.beats.clone();
        assert!((beats[1] - 1.5).abs() < 1e-9 && (beats[3] - 2.5).abs() < 1e-9);
        extend(&mut s, AT, false);
        let beats = s.tracks.tempo_editor.found.beats.clone();
        assert!(
            (beats[0]).abs() < 1e-9 && (beats[1] - 0.5).abs() < 1e-9,
            "{beats:?}"
        );
        extend(&mut s, AT, true);
        let beats = s.tracks.tempo_editor.found.beats.clone();
        assert!((beats[beats.len() - 1] - 3.5).abs() < 1e-9, "{beats:?}");
    }

    #[test]
    fn the_picture_scrolls_and_centres() {
        let mut s = state(&[]);
        scroll(&mut s, AT, true);
        assert_eq!(s.tracks.tempo_editor.view.left, 2.0);
        scroll(&mut s, AT, false);
        assert_eq!(s.tracks.tempo_editor.view.left, 0.0);
        center(&mut s, AT);
        assert!((s.tracks.tempo_editor.view.left - 0.2).abs() < 1e-9);
    }
}

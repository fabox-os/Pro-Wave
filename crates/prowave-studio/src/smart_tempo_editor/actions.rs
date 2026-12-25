//! The Smart Tempo Editor's buttons, its multitrack analysis and what its window follows.
use super::Editor;
use crate::editor_pane::{self, Pane};
use crate::flex_edit;
use crate::i18n::{tr, trf};
pub use crate::model::Project;
use crate::model::TrackKind;
use crate::smart_tempo::{self, audio_of, fit_tempo};
use crate::smart_tempo_beats::Beats;
use crate::waker::Waker;
use crate::ViewState;
use prowave_engine::STRENGTH_RATE;
use std::sync::mpsc::TryRecvError;

/// What a button of the editor asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    AdaptProject,
    FollowProject,
    AnalyseTracks,
}

/// Does what a button asked of the editor on region `(t, r)`.
pub fn apply(p: &mut Project, s: &mut ViewState, (t, r): (usize, usize), action: Action) {
    match action {
        Action::AdaptProject => {
            let editor = &s.tracks.tempo_editor;
            let beats: Vec<f64> = if editor.multitrack {
                editor.multi.beats.edited()
            } else {
                let region = &p.tracks[t].regions[r];
                let s0 = p.tempo_map().seconds_at(p.region_start_beats(region));
                editor.edited_beats().iter().map(|b| s0 + b).collect()
            };
            s.status = Some(match fit_tempo(p, &beats) {
                Some(bpm) => trf("Smart Tempo: the project tempo is now {} BPM", &[&bpm]),
                None => tr("Smart Tempo: no steady tempo found").to_string(),
            });
            // The region moved in bars; it is the same region.
            if let Some(a) = audio_of(p, t, r) {
                s.tracks.tempo_editor.target = Some((t, r, a.file.path.clone()));
            }
        }
        Action::FollowProject => {
            let beats = s.tracks.tempo_editor.edited_beats();
            flex_edit::follow_beats(p, t, r, &beats);
            s.status = Some(tr("Flex: markers set").into());
            s.tracks.tempo_editor = Editor::default();
        }
        Action::AnalyseTracks => analyse_tracks(p, s),
    }
}

/// Starts hearing the chosen tracks together.
pub fn analyse_tracks(p: &Project, s: &mut ViewState) {
    let multi = &mut s.tracks.tempo_editor.multi;
    if multi.job.is_some() {
        return;
    }
    let excluded = multi.excluded.clone();
    match smart_tempo::spawn_together(p, |t| !excluded.contains(&t)) {
        Some(job) => multi.job = Some(job),
        None => s.status = Some(tr("Smart Tempo: the project has no audio regions").into()),
    }
}

/// Takes what the multitrack analysis found, once it is there.
pub fn poll_tracks(waker: &Waker, s: &mut ViewState) {
    let multi = &mut s.tracks.tempo_editor.multi;
    let Some(job) = &multi.job else { return };
    match job.try_recv() {
        Err(TryRecvError::Empty) => {
            waker.wake_after(std::time::Duration::from_millis(100));
        }
        Err(TryRecvError::Disconnected) => multi.job = None,
        Ok(found) => {
            multi.job = None;
            match found {
                Ok(found) => {
                    multi.beats = Beats::new(found.beats);
                    multi.strength = found.strength;
                }
                Err(e) => s.status = Some(trf("Smart Tempo: {}", &[&e])),
            }
        }
    }
}

/// The audio tracks the multitrack analysis can hear, with their names.
pub fn audio_tracks(p: &Project) -> impl Iterator<Item = (usize, &str)> {
    p.tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == TrackKind::Audio && t.regions.iter().any(|r| r.audio.is_some()))
        .map(|(i, t)| (i, t.name.as_str()))
}

/// A track's tick in the multitrack list.
pub fn include(s: &mut ViewState, track: usize, on: bool) {
    let excluded = &mut s.tracks.tempo_editor.multi.excluded;
    excluded.retain(|x| *x != track);
    if !on {
        excluded.push(track);
    }
}

/// Analyse All Audio Regions: the multitrack view, with every track.
pub fn analyse_all(s: &mut ViewState) -> Action {
    s.tracks.tempo_editor.multitrack = true;
    s.tracks.tempo_editor.multi.excluded.clear();
    Action::AnalyseTracks
}

/// The words over the picture: the tempo, its spread and how sure the analysis is.
pub fn summary(beats: &Beats, confidence: Option<f64>) -> Vec<String> {
    let Some(bpm) = beats.tempo() else {
        return vec![tr("No beats found").to_string()];
    };
    let mut out = vec![trf("Tempo: {} BPM", &[&format!("{bpm:.2}")])];
    let curve = beats.curve();
    let low = curve.iter().map(|x| x.1).fold(f64::MAX, f64::min);
    let high = curve.iter().map(|x| x.1).fold(0.0, f64::max);
    if high - low > 2.0 {
        out.push(trf(
            "Varies from {} to {} BPM",
            &[&format!("{low:.0}"), &format!("{high:.0}")],
        ));
    }
    if let Some(c) = confidence {
        out.push(trf("(sure: {}%)", &[&((c * 100.0).round() as i64)]));
    }
    out
}

/// One button of the row that corrects the beats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Twice,
    Half,
    DownbeatBack,
    DownbeatOn,
}

pub fn tool(beats: &mut Beats, tool: Tool) {
    match tool {
        Tool::Twice => beats.double(),
        Tool::Half => beats.halve(),
        Tool::DownbeatBack => beats.downbeat = beats.downbeat.saturating_sub(1),
        Tool::DownbeatOn => {
            if beats.edited().len() > 2 {
                beats.downbeat += 1;
            }
        }
    }
}

/// How long the loudness curve of the tracks heard together is, in seconds.
pub fn strength_secs(strength: &[f32]) -> f64 {
    (strength.len() as f64 / STRENGTH_RATE).max(1e-3)
}

/// The picture of the tracks heard together: `picture(x)` for `x`, the fraction of the way
/// through, is the low and high of that column.
pub fn strength_picture(strength: &[f32]) -> impl Fn(f32) -> Option<(f32, f32)> + '_ {
    let peak = strength.iter().copied().fold(1e-9f32, f32::max);
    // Each column shows the strongest hit near it, so none is skipped.
    let span = (strength.len() / 600).max(1);
    move |x: f32| {
        let from = (x * strength.len() as f32) as usize;
        let near = strength.get(from..(from + span).min(strength.len()))?;
        let v = near.iter().copied().fold(0.0f32, f32::max);
        let v = (v / peak).clamp(0.0, 1.0);
        Some((-v, v))
    }
}

/// What the editor's window does each frame: closes when the region went away, and reads the
/// new file when the region plays another (a Flex edit was made). Returns the region to show.
pub fn window(p: &Project, s: &mut ViewState) -> Option<(usize, usize)> {
    let (t, r, path) = s.tracks.tempo_editor.target.clone()?;
    if !s.tracks.tempo_editor.window {
        return None;
    }
    let Some(a) = audio_of(p, t, r) else {
        s.tracks.tempo_editor = Editor::default();
        return None;
    };
    if a.file.path != path {
        smart_tempo::load(p, s, t, r);
        return None;
    }
    Some((t, r))
}

/// The window's close button: the docked editor keeps what was read.
pub fn close_window(s: &mut ViewState) {
    s.tracks.tempo_editor.window = false;
    if !editor_pane::docked(s, Pane::SmartTempo) {
        s.tracks.tempo_editor = Editor::default();
    }
}

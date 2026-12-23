//! The Smart Tempo Editor: the beats found in a region (or in several tracks heard together)
//! over the waveform, with the tempo curve under it. A click adds a beat, a drag moves one, a
//! right-click deletes one and a double-click makes one the downbeat; ×2 ÷2 fix a tempo read
//! as twice or half. The project (or the region) is then made to follow the beats.
use crate::egui_edge::ContextWaker;
use crate::i18n::{tr, trf};
use crate::model::{Project, TrackKind};
use crate::smart_tempo::{self, audio_of, fit_tempo};
use crate::smart_tempo_beats::Beats;
use crate::smart_tempo_canvas::{canvas, CanvasView};
use crate::waker::Waker;
use crate::UiState;
use egui::{vec2, Ui};
use prowave_engine::{Analysis, STRENGTH_RATE};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

pub(crate) mod ops;

/// The multitrack analysis: tracks heard together.
#[derive(Default)]
pub struct Multi {
    /// Tracks left out.
    excluded: Vec<usize>,
    job: Option<Receiver<Result<Analysis, String>>>,
    /// The loudness curve of the tracks together, from the start of the song.
    strength: Vec<f32>,
    /// Beats in seconds from the start of the song.
    pub(crate) beats: Beats,
}

/// The Smart Tempo Editor.
#[derive(Default)]
pub struct Editor {
    /// The region shown, and the file it was analysed from.
    pub(crate) target: Option<(usize, usize, PathBuf)>,
    /// The beats found, in seconds into the file.
    pub(crate) found: Beats,
    pub(crate) confidence: f64,
    /// Whether the analysis is still running.
    pub(crate) waiting: bool,
    /// Shown in its own window (Window > Smart Tempo, or a region's menu).
    pub(crate) window: bool,
    /// Whether the editor shows the multitrack analysis.
    pub(crate) multitrack: bool,
    pub(crate) multi: Multi,
    /// Points per second; 0 fits everything.
    pub(crate) zoom: f32,
    /// Where the picture is scrolled and what is selected in it.
    pub(crate) view: CanvasView,
}

impl Editor {
    /// The beats on show: the region's, or those of the tracks heard together.
    pub(crate) fn beats_mut(&mut self) -> &mut Beats {
        if self.multitrack {
            &mut self.multi.beats
        } else {
            &mut self.found
        }
    }

    /// Whether the editor shows region `region` of track `track`, playing the file at `path`.
    pub fn shows(&self, track: usize, region: usize, path: &std::path::Path) -> bool {
        self.target
            .as_ref()
            .is_some_and(|(t, r, f)| (*t, *r) == (track, region) && f == path)
    }

    /// The beats of the region as edited.
    pub fn edited_beats(&self) -> Vec<f64> {
        self.found.edited()
    }
}

/// What a button of the editor asks for.
enum Action {
    AdaptProject,
    FollowProject,
    AnalyseTracks,
}

/// The Smart Tempo Editor window, when it is open.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some((t, r, path)) = s.tracks.tempo_editor.target.clone() else {
        return;
    };
    if !s.tracks.tempo_editor.window {
        return;
    }
    // The region went away: the editor closes. It plays another file now (a Flex edit was
    // made): the editor reads that one.
    let Some(a) = audio_of(p, t, r) else {
        s.tracks.tempo_editor = Editor::default();
        return;
    };
    if a.file.path != path {
        smart_tempo::load(p, s, t, r);
        return;
    }
    let mut open = true;
    egui::Window::new(tr("Smart Tempo Editor"))
        .id(egui::Id::unique("smart_tempo_editor"))
        .open(&mut open)
        .default_pos(egui::pos2(320.0, 96.0))
        .default_size(vec2(680.0, 340.0))
        .collapsible(false)
        .show(ctx, |ui| contents(ui, p, s, t, r));
    if !open {
        s.tracks.tempo_editor.window = false;
        // The docked editor keeps what was read.
        if !crate::editor_pane::docked(s, crate::editor_pane::Pane::SmartTempo) {
            s.tracks.tempo_editor = Editor::default();
        }
    }
}

/// The editor of region `r` of track `t`, which must be the one loaded, in the window or the
/// docked pane.
pub fn contents(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    if audio_of(p, t, r).is_none() {
        return;
    }
    ui.horizontal(|ui| {
        let multi = &mut s.tracks.tempo_editor.multitrack;
        if ui.selectable_label(!*multi, tr("Region")).clicked() {
            *multi = false;
        }
        if ui.selectable_label(*multi, tr("Multitrack")).clicked() {
            *multi = true;
        }
        ui.separator();
        ui.label(tr("Zoom"));
        ui.add(
            egui::Slider::new(&mut s.tracks.tempo_editor.zoom, 0.0..=1000.0)
                .logarithmic(true)
                .show_value(false),
        );
    });
    let action = if s.tracks.tempo_editor.multitrack {
        multitrack_view(ui, p, s)
    } else {
        region_view(ui, p, s, t, r)
    };
    match action {
        Some(Action::AdaptProject) => {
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
        Some(Action::FollowProject) => {
            let beats = s.tracks.tempo_editor.edited_beats();
            crate::flex_edit::follow_beats(p, t, r, &beats);
            s.status = Some(tr("Flex: markers set").into());
            s.tracks.tempo_editor = Editor::default();
        }
        Some(Action::AnalyseTracks) => analyse_tracks(p, s),
        None => {}
    }
}

fn summary(ui: &mut Ui, beats: &Beats, confidence: Option<f64>) {
    let Some(bpm) = beats.tempo() else {
        ui.label(tr("No beats found"));
        return;
    };
    ui.label(trf("Tempo: {} BPM", &[&format!("{bpm:.2}")]));
    let curve = beats.curve();
    let low = curve.iter().map(|x| x.1).fold(f64::MAX, f64::min);
    let high = curve.iter().map(|x| x.1).fold(0.0, f64::max);
    if high - low > 2.0 {
        ui.label(trf(
            "Varies from {} to {} BPM",
            &[&format!("{low:.0}"), &format!("{high:.0}")],
        ));
    }
    if let Some(c) = confidence {
        ui.label(trf("(sure: {}%)", &[&((c * 100.0).round() as i64)]));
    }
}

fn beat_tools(ui: &mut Ui, beats: &mut Beats, ready: bool) {
    ui.horizontal(|ui| {
        ui.add_enabled_ui(ready, |ui| {
            if ui
                .button("×2")
                .on_hover_text(tr("Twice the tempo"))
                .clicked()
            {
                beats.double();
            }
            if ui
                .button("÷2")
                .on_hover_text(tr("Half the tempo"))
                .clicked()
            {
                beats.halve();
            }
            ui.separator();
            ui.label(tr("Downbeat:"));
            if ui.button("◀").clicked() {
                beats.downbeat = beats.downbeat.saturating_sub(1);
            }
            if ui.button("▶").clicked() && beats.edited().len() > 2 {
                beats.downbeat += 1;
            }
        });
        ui.separator();
        ui.weak(tr(
            "Click adds a beat, drag moves it, right-click deletes it, double-click sets the downbeat.",
        ));
    });
}

fn region_view(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    t: usize,
    r: usize,
) -> Option<Action> {
    let a = audio_of(p, t, r)?;
    let secs = a.file.duration_secs().max(1e-3);
    let peaks = a.peaks.get().cloned().unwrap_or_default();
    let name = p.tracks[t].regions[r].name.clone();
    let num = usize::from(p.sig.0.max(1));
    let mut action = None;
    let e = &mut s.tracks.tempo_editor;
    ui.horizontal(|ui| {
        ui.strong(&name);
        ui.separator();
        if e.waiting {
            ui.spinner();
            ui.label(tr("Analysing…"));
        } else {
            summary(ui, &e.found, Some(e.confidence));
        }
    });
    let ready = !e.waiting && e.found.beats.len() >= 2;
    beat_tools(ui, &mut e.found, ready);
    let picture = |x: f32| -> Option<(f32, f32)> {
        // `x` is the fraction of the way through the file.
        peaks.get((x * peaks.len() as f32) as usize).copied()
    };
    canvas(ui, &mut e.found, &mut e.view, e.zoom, secs, num, &picture);
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        let ready = ready && e.found.edited().len() >= 2;
        ui.add_enabled_ui(ready, |ui| {
            if ui
                .button(tr("Adapt Project Tempo"))
                .on_hover_text(tr("The project follows the beats of this region"))
                .clicked()
            {
                action = Some(Action::AdaptProject);
            }
            if ui
                .button(tr("Region Follows Project Tempo"))
                .on_hover_text(tr(
                    "Flex Time moves the beats of this region onto the project's",
                ))
                .clicked()
            {
                action = Some(Action::FollowProject);
            }
        });
        if ui
            .button(tr("Analyse All Audio Regions"))
            .on_hover_text(tr("Multitrack: the tempo of all the audio heard together"))
            .clicked()
        {
            e.multitrack = true;
            e.multi.excluded.clear();
            action = Some(Action::AnalyseTracks);
        }
    });
    action
}

/// Starts hearing the chosen tracks together.
pub(crate) fn analyse_tracks(p: &Project, s: &mut UiState) {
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

fn poll_tracks(waker: &Waker, s: &mut UiState) {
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

fn multitrack_view(ui: &mut Ui, p: &mut Project, s: &mut UiState) -> Option<Action> {
    poll_tracks(&ui.ctx().waker(), s);
    let num = usize::from(p.sig.0.max(1));
    let mut action = None;
    let e = &mut s.tracks.tempo_editor;
    ui.horizontal_wrapped(|ui| {
        for (t, track) in p.tracks.iter().enumerate() {
            if track.kind != TrackKind::Audio || track.regions.iter().all(|r| r.audio.is_none()) {
                continue;
            }
            let mut on = !e.multi.excluded.contains(&t);
            if ui.checkbox(&mut on, &track.name).changed() {
                if on {
                    e.multi.excluded.retain(|x| *x != t);
                } else {
                    e.multi.excluded.push(t);
                }
            }
        }
    });
    ui.horizontal(|ui| {
        if ui.button(tr("Analyse Selected Tracks")).clicked() {
            action = Some(Action::AnalyseTracks);
        }
        if e.multi.job.is_some() {
            ui.spinner();
            ui.label(tr("Analysing…"));
        } else if !e.multi.beats.beats.is_empty() {
            summary(ui, &e.multi.beats, None);
        }
    });
    let ready = e.multi.job.is_none() && e.multi.beats.beats.len() >= 2;
    beat_tools(ui, &mut e.multi.beats, ready);
    let secs = (e.multi.strength.len() as f64 / STRENGTH_RATE).max(1e-3);
    let peak = e.multi.strength.iter().copied().fold(1e-9f32, f32::max);
    let strength = &e.multi.strength;
    // Each column shows the strongest hit near it, so none is skipped.
    let span = (strength.len() / 600).max(1);
    let picture = |x: f32| -> Option<(f32, f32)> {
        let from = (x * strength.len() as f32) as usize;
        let near = strength.get(from..(from + span).min(strength.len()))?;
        let v = near.iter().copied().fold(0.0f32, f32::max);
        let v = (v / peak).clamp(0.0, 1.0);
        Some((-v, v))
    };
    canvas(
        ui,
        &mut e.multi.beats,
        &mut e.view,
        e.zoom,
        secs,
        num,
        &picture,
    );
    ui.add_space(6.0);
    ui.add_enabled_ui(ready, |ui| {
        if ui
            .button(tr("Adapt Project Tempo"))
            .on_hover_text(tr("Multitrack: the tempo of all the audio heard together"))
            .clicked()
        {
            action = Some(Action::AdaptProject);
        }
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tracks_chosen_are_heard_together() {
        let dir = tempfile::tempdir().unwrap();
        let waker = Waker::default();
        let mut p = Project::empty();
        let mut s = UiState::new();
        for (name, times) in [("a.wav", 0.5), ("b.wav", 0.25)] {
            let wav = dir.path().join(name);
            let times: Vec<f64> = (1..20).map(|k| k as f64 * times).collect();
            crate::flex_edit::tests::write_clicks(&wav, &times, 10.0);
            crate::import::import_audio(&mut p, &wav, &waker).unwrap();
        }
        let first = p.tracks.len() - 2;
        s.tracks.tempo_editor.multitrack = true;
        s.tracks.tempo_editor.multi.excluded = vec![first + 1];
        analyse_tracks(&p, &mut s);
        let began = std::time::Instant::now();
        while s.tracks.tempo_editor.multi.job.is_some() {
            poll_tracks(&waker, &mut s);
            assert!(began.elapsed().as_secs() < 60);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let beats = &s.tracks.tempo_editor.multi.beats;
        let bpm = beats.tempo().unwrap_or(0.0);
        assert!((bpm - 120.0).abs() < 2.0, "only the first track: {bpm}");
        // Nothing chosen: said so.
        s.tracks.tempo_editor.multi.excluded = vec![first, first + 1];
        analyse_tracks(&p, &mut s);
        assert_eq!(
            s.status.as_deref(),
            Some("Smart Tempo: the project has no audio regions")
        );
    }
}

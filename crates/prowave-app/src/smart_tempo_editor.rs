//! The interface of [`prowave_studio::smart_tempo_editor`].
use crate::egui_edge::ContextWaker;
use crate::i18n::tr;
use crate::model::Project;
use crate::smart_tempo::audio_of;
use crate::smart_tempo_beats::Beats;
use crate::smart_tempo_canvas::canvas;
use crate::UiState;
use egui::{vec2, Ui};
use prowave_studio::smart_tempo_editor::actions::{self, Action, Tool};

/// The Smart Tempo Editor window, when it is open.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some((t, r)) = actions::window(p, s) else {
        return;
    };
    let mut open = true;
    egui::Window::new(tr("Smart Tempo Editor"))
        .id(egui::Id::unique("smart_tempo_editor"))
        .open(&mut open)
        .default_pos(egui::pos2(320.0, 96.0))
        .default_size(vec2(680.0, 340.0))
        .collapsible(false)
        .show(ctx, |ui| contents(ui, p, s, t, r));
    if !open {
        actions::close_window(s);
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
    if let Some(action) = action {
        actions::apply(p, s, (t, r), action);
    }
}

fn summary(ui: &mut Ui, beats: &Beats, confidence: Option<f64>) {
    for words in actions::summary(beats, confidence) {
        ui.label(words);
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
                actions::tool(beats, Tool::Twice);
            }
            if ui
                .button("÷2")
                .on_hover_text(tr("Half the tempo"))
                .clicked()
            {
                actions::tool(beats, Tool::Half);
            }
            ui.separator();
            ui.label(tr("Downbeat:"));
            if ui.button("◀").clicked() {
                actions::tool(beats, Tool::DownbeatBack);
            }
            if ui.button("▶").clicked() {
                actions::tool(beats, Tool::DownbeatOn);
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
    let mut all = false;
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
            all = true;
        }
    });
    if all {
        action = Some(actions::analyse_all(s));
    }
    action
}

fn multitrack_view(ui: &mut Ui, p: &mut Project, s: &mut UiState) -> Option<Action> {
    actions::poll_tracks(&ui.ctx().waker(), s);
    let num = usize::from(p.sig.0.max(1));
    let mut action = None;
    let mut ticked = None;
    ui.horizontal_wrapped(|ui| {
        for (t, name) in actions::audio_tracks(p) {
            let mut on = !s.tracks.tempo_editor.multi.excluded.contains(&t);
            if ui.checkbox(&mut on, name).changed() {
                ticked = Some((t, on));
            }
        }
    });
    if let Some((t, on)) = ticked {
        actions::include(s, t, on);
    }
    let e = &mut s.tracks.tempo_editor;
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
    let secs = actions::strength_secs(&e.multi.strength);
    let picture = actions::strength_picture(&e.multi.strength);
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
    use crate::waker::Waker;
    use actions::{analyse_tracks, poll_tracks};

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

//! View > Show Smart Tempo (the Smart Tempo Editor docked, following the selected audio region)
//! and Window > Smart Tempo (the same editor in its window). The editor is
//! [`crate::smart_tempo`]'s.
use crate::editor_pane::{self, Pane};
use crate::i18n::tr;
use crate::menu_features::Feature;
use crate::model::{Project, Region};
use crate::UiState;
use egui::Ui;

const LABELS: &[&str] = &["Show Smart Tempo", "Smart Tempo"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: &["Show Smart Tempo"],
    enabled: |label, p, s| label != "Smart Tempo" || target(p, s).is_some(),
    checked: |_, _, s| editor_pane::docked(s, Pane::SmartTempo),
    apply: |label, p, s| {
        if label == "Smart Tempo" {
            if let Some((t, r)) = target(p, s) {
                crate::smart_tempo::open_editor(p, s, t, r);
            }
        } else {
            editor_pane::toggle(s, Pane::SmartTempo);
        }
    },
    ..Feature::NONE
};

fn is_audio(r: &Region) -> bool {
    r.audio.is_some()
}

/// The audio region the editor is opened on.
fn target(p: &Project, s: &UiState) -> Option<(usize, usize)> {
    editor_pane::region_for(p, s, is_audio)
}

pub(crate) fn draw(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let Some((t, r)) = target(p, s) else {
        editor_pane::empty(ui, tr("Select an audio region to see its beats."), None);
        return;
    };
    let Some(audio) = p.tracks[t].regions[r].audio.as_ref() else {
        return;
    };
    // The analysis reads the whole recording, which a piece of a split does not play.
    if audio.plays_part() {
        editor_pane::empty(
            ui,
            tr("This region plays only part of its recording, which this command cannot handle yet"),
            None,
        );
        return;
    }
    if !s.tracks.tempo_editor.shows(t, r, &audio.file.path) {
        crate::smart_tempo::load(p, s, t, r);
    }
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(8)
                .show(ui, |ui| crate::smart_tempo::contents(ui, p, s, t, r));
        });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;
    use crate::waker::Waker;
    use crate::Bottom;

    fn audio_project(dir: &std::path::Path) -> (Project, UiState, usize) {
        let path = dir.join("clicks.wav");
        // Two seconds of clicks at 120 BPM.
        let mut samples = vec![0.0f32; 48_000 * 2 * 4];
        for beat in 0..8 {
            let at = beat * 24_000 * 2;
            for i in 0..400 {
                samples[at + i] = 0.8 * if i % 2 == 0 { 1.0 } else { -1.0 };
            }
        }
        prowave_engine::write_wav(&path, &samples, 48_000).unwrap();
        let mut p = Project::demo();
        let t = p.add_track(TrackKind::Audio);
        let waker = Waker::default();
        p.selected_track = t;
        crate::import::import_audio(&mut p, &path, &waker).unwrap();
        let t = p.tracks.iter().position(|t| {
            t.regions
                .iter()
                .any(|r| r.audio.as_ref().is_some_and(|a| a.file.path == path))
        });
        (p, UiState::new(), t.unwrap())
    }

    #[test]
    fn the_entries_follow_the_audio_region() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s, t) = audio_project(dir.path());
        assert!(!crate::menus::enabled("Smart Tempo", &Project::demo(), &s));
        s.tracks.select_only(t, 0);
        assert!(crate::menus::enabled("Smart Tempo", &p, &s));
        crate::menus::apply("Show Smart Tempo", &mut p, &mut s);
        assert!(s.bottom == Bottom::Pane(Pane::SmartTempo));
        assert!(crate::menus::checked("Show Smart Tempo", &p, &s));
        let mut h = crate::ui_test::Harness::new(900.0, 320.0);
        h.settle(|ui| editor_pane::dock(ui, &mut p, &mut s, Pane::SmartTempo));
        let path = p.tracks[t].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .file
            .path
            .clone();
        assert!(
            s.tracks.tempo_editor.shows(t, 0, &path),
            "the pane loaded it"
        );
        crate::menus::apply("Smart Tempo", &mut p, &mut s);
        assert!(s.tracks.tempo_editor.shows(t, 0, &path));
        // The window draws what the pane loaded.
        h.settle(|ui| crate::smart_tempo::show(ui.ctx(), &mut p, &mut s));
    }
}

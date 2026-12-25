//! The interface of [`prowave_studio::stem_splitter`].
pub(crate) use prowave_studio::stem_splitter::*;

use crate::egui_edge::ContextWaker;
use crate::i18n::tr;
use crate::model::Project;
#[cfg(test)]
use crate::model::TrackKind;
#[cfg(test)]
use crate::waker::Waker;
use crate::UiState;
use prowave_engine::stems::Stem;
#[cfg(test)]
use prowave_engine::write_wav;
#[cfg(test)]
use std::path::Path;
use std::sync::atomic::Ordering;

fn window(ui: &mut egui::Ui, w: &mut StemSplitter) {
    let Some(source) = &w.target else { return };
    ui.strong(&source.name);
    ui.label(tr(
        "Classic signal processing, not a trained model: centred instruments land in Vocals and kick drums can bleed into Bass.",
    ));
    ui.horizontal(|ui| {
        for (stem, keep) in Stem::ALL.into_iter().zip(&mut w.keep) {
            ui.checkbox(keep, stem_name(stem));
        }
    });
    if let Some(job) = &w.job {
        let done = job.done.load(Ordering::Relaxed) as f32 / 1000.0;
        ui.add(egui::ProgressBar::new(done).show_percentage());
        if ui.button(tr("Cancel")).clicked() {
            w.job = None;
        }
        ui.ctx().request_repaint();
    } else if ui
        .add_enabled(w.keep.contains(&true), egui::Button::new(tr("Split")))
        .clicked()
    {
        split_chosen(w);
    }
    if let Some(e) = &w.error {
        ui.colored_label(egui::Color32::LIGHT_RED, e);
    }
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.stems.is_open() {
        return;
    }
    collect(p, s, &ctx.waker());
    let mut open = s.stems.is_open();
    if !open {
        return;
    }
    egui::Window::new(tr("Stem Splitter"))
        .id(egui::Id::unique("stem_splitter_window"))
        .open(&mut open)
        .resizable(false)
        .default_width(380.0)
        .default_pos([440.0, 110.0])
        .show(ctx, |ui| window(ui, &mut s.stems));
    if !open {
        close(&mut s.stems);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// A project with one audio region of two seconds, selected.
    fn project(dir: &Path) -> (Project, UiState) {
        let wav = dir.join("song.wav");
        let samples: Vec<f32> = (0..96_000)
            .flat_map(|i| {
                let t = i as f32 / 48_000.0;
                let x = 0.3 * (std::f32::consts::TAU * 80.0 * t).sin();
                [x, x]
            })
            .collect();
        write_wav(&wav, &samples, 48_000).unwrap();
        let mut p = Project::empty();
        p.tracks.clear();
        crate::import::import_audio(&mut p, &wav, &Waker::default()).unwrap();
        let mut s = UiState::new();
        s.tracks.select_only(0, 0);
        (p, s)
    }

    #[test]
    fn it_is_greyed_without_an_audio_region_and_opens_on_one() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = project(dir.path());
        assert!(enabled("Stem Splitter…", &p, &s));
        apply("Stem Splitter…", &mut p, &mut s);
        assert!(s.stems.is_open());
        let mut h = crate::ui_test::Harness::new(800.0, 600.0);
        h.settle(|ui| show(ui.ctx(), &mut p, &mut s));
        assert!(s.stems.is_open());

        let (demo, none) = (Project::demo(), UiState::new());
        assert!(!enabled("Stem Splitter…", &demo, &none));
    }

    #[test]
    fn nothing_is_added_when_the_split_region_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = project(dir.path());
        apply("Stem Splitter…", &mut p, &mut s);
        let source = s.stems.target.clone().unwrap();
        p.tracks[0].regions.clear();
        let files = vec![(Stem::Bass, source.path.clone())];
        assert!(place(&mut p, &source, &files, &Waker::default()).is_err());
        assert_eq!(p.tracks.len(), 1);
    }

    #[test]
    fn a_split_adds_a_folder_of_stems_and_mutes_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = project(dir.path());
        apply("Stem Splitter…", &mut p, &mut s);
        let source = s.stems.target.clone().unwrap();
        let keep = [true, true, true, false];
        s.stems.job = Some(start(source, keep, dir.path().join("stems")).unwrap());
        let waker = Waker::default();
        let until = Instant::now() + Duration::from_secs(120);
        while s.stems.job.is_some() && Instant::now() < until {
            collect(&mut p, &mut s, &waker);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(s.stems.error, None);
        assert!(!s.stems.is_open(), "done: the window closes");
        assert!(p.tracks[0].regions[0].params.mute);
        let names: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["song", "song stems", "Vocals", "Drums", "Bass"]);
        assert_eq!(p.tracks[1].kind, TrackKind::Folder);
        let source_frames = p.tracks[0].regions[0].audio.as_ref().unwrap().file.frames;
        for t in &p.tracks[2..] {
            let region = &t.regions[0];
            assert_eq!(region.audio.as_ref().unwrap().file.frames, source_frames);
            assert_eq!(region.start_bar, p.tracks[0].regions[0].start_bar);
            assert!(t.indent > p.tracks[1].indent);
        }
    }
}

//! The interface of [`prowave_studio::aaf_export`].
pub(crate) use prowave_studio::aaf_export::*;

#[cfg(test)]
use crate::export_job::Progress;
use crate::i18n::tr;
use crate::model::Project;
#[cfg(test)]
use crate::model::{Region, TrackKind};
use crate::UiState;
use prowave_export::Resolution;
#[cfg(test)]
use std::path::Path;

/// An AAF file of `p` in `dir`, for `export_samples_tests`.
#[cfg(test)]
pub(crate) fn samples(p: &Project, dir: &Path) -> Result<(), String> {
    export(
        p,
        Options::default(),
        &dir.join("song.aaf"),
        &Progress::default(),
    )?;
    Ok(())
}

fn progress(ctx: &egui::Context, s: &mut UiState) {
    poll(s);
    if let Some(job) = s.file_menu.aaf.job.as_ref() {
        crate::export_job::window(job, ctx, tr("Exporting AAF"));
    }
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    progress(ctx, s);
    let Some(mut o) = s.file_menu.aaf.dialog else {
        return;
    };
    let (mut go, mut cancel) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("export-aaf")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(tr("Project as AAF File"));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(tr("Sample Rate"));
            for rate in RATES {
                ui.radio_value(&mut o.rate, rate, format!("{rate} Hz"));
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Resolution"));
            ui.radio_value(&mut o.resolution, Resolution::Int16, tr("16-bit"));
            ui.radio_value(&mut o.resolution, Resolution::Int24, tr("24-bit"));
        });
        ui.checkbox(&mut o.mix, tr("Include volume and pan"));
        ui.add_space(6.0);
        ui.label(egui::RichText::new(note()).weak());
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            go = ui.button(tr("Export…")).clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
    });
    s.file_menu.aaf.dialog = Some(o);
    if cancel || modal.should_close() {
        s.file_menu.aaf.dialog = None;
    } else if go {
        if let Some(path) = crate::file_commands::pick_spec(destination(p)) {
            s.file_menu.aaf.dialog = None;
            start(p, s, o, path.with_extension("aaf"));
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::AudioRegion;

    /// A project with an audio track holding two regions of a mono file that overlap, and a
    /// second one with a stereo file. Returns the folder that holds the files.
    fn audio_project() -> (Project, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let mono = dir.path().join("mono.wav");
        prowave_engine::write_wav(&mono, &[0.25; 2 * 48_000], 48_000).unwrap();
        let mut p = Project::empty();
        p.tracks.clear();
        let track = p.add_track(TrackKind::Audio);
        let file = prowave_engine::AudioFile::open(&mono).unwrap();
        for start_bar in [1.0, 1.25] {
            let audio = AudioRegion::whole(file.clone(), Default::default());
            let mut r = Region::from_audio("take", start_bar, 0.5, audio);
            r.params.gain_db = -6.0;
            p.tracks[track].regions.push(r);
        }
        (p, dir)
    }

    #[test]
    fn overlapping_regions_get_their_own_row_and_the_file_is_written() {
        let (p, dir) = audio_project();
        let found = clips(&p, 48_000);
        assert_eq!(found.iter().map(|c| c.lane).collect::<Vec<_>>(), [0, 1]);
        // Half a bar at 120 bpm is a second.
        assert_eq!((found[0].start, found[0].end), (0, 48_000));
        assert_eq!(found[1].start, 24_000);
        let mut p = p;
        let mut s = UiState::new();
        crate::menus::apply("Project as AAF File…", &mut p, &mut s);
        assert!(s.file_menu.aaf.is_open());
        let mut h = crate::ui_test::Harness::new(900.0, 700.0);
        h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
        let path = dir.path().join("song.aaf");
        start(&p, &mut s, Options::default(), path.clone());
        let outcome = s.file_menu.aaf.job.take().unwrap().wait();
        assert!(outcome.unwrap().is_some());
        let bytes = std::fs::read(&path).unwrap();
        // Two clips of a second of 24-bit mono, and the description.
        assert!(bytes.len() > 2 * 48_000 * 3);
        assert_eq!(&bytes[..4], &[0xD0, 0xCF, 0x11, 0xE0]);
    }

    #[test]
    fn a_project_without_audio_cannot_be_exported() {
        let p = Project::demo();
        assert!(clips(&p, 48_000).is_empty());
        let s = UiState::new();
        assert!(!(FEATURE.enabled)(LABELS[0], &p, &s));
    }
}

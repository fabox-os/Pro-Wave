//! The interface of [`prowave_studio::export_tracks`].
pub(crate) use prowave_studio::export_tracks::*;

#[cfg(test)]
use crate::bounce_output::FileKind;
use crate::i18n::{tr, trf};
use crate::model::Project;
#[cfg(test)]
use crate::model::TrackKind;
use crate::render_queue::{self, End, Job, RenderQueue};
use crate::UiState;
use std::path::Path;

/// One job per track, into `folder`; no file there is overwritten.
fn jobs(p: &Project, options: Options, folder: &Path) -> Vec<Job> {
    let end_beat = render_queue::song_end(p);
    let extension = options.output.kind.extension();
    let mut taken = Vec::new();
    tracks(p)
        .into_iter()
        .map(|i| {
            let stem = format!(
                "{:02} {}",
                i + 1,
                render_queue::file_stem(&p.tracks[i].name)
            );
            let path = render_queue::free_file(folder, &stem, extension, &taken);
            taken.push(path.clone());
            Job {
                project: alone(p, i, options),
                start_beat: 0.0,
                end_beat,
                tail: false,
                output: options.output,
                path,
            }
        })
        .collect()
}

fn start(p: &Project, s: &mut UiState, options: Options, folder: &Path) {
    let rate = render_queue::sample_rate(s);
    s.file_menu.export.queue = Some(RenderQueue::new(jobs(p, options, folder), rate));
}

fn poll(ctx: &egui::Context, s: &mut UiState) {
    let Some(queue) = s.file_menu.export.queue.as_mut() else {
        return;
    };
    let end = queue.poll();
    let cancel = end.is_none() && crate::render_queue::window(queue, ctx, tr("Exporting tracks"));
    if cancel {
        s.file_menu.export.queue = None;
        s.status = Some(tr("Export cancelled.").into());
        return;
    }
    if let Some(end) = end {
        s.file_menu.export.queue = None;
        s.status = Some(match end {
            End::Done(files) => trf("exported {} tracks", &[&files.len()]),
            End::Cancelled => tr("Export cancelled.").into(),
            End::Failed(e) => trf("Export failed: {}", &[&e]),
        });
    }
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    poll(ctx, s);
    let Some(mut options) = s.file_menu.export.dialog else {
        return;
    };
    let (mut go, mut cancel) = (false, false);
    let count = tracks(p).len();
    let modal = egui::Modal::new(egui::Id::unique("export-tracks")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(tr("All Tracks as Audio Files"));
        ui.label(trf("{} tracks will be exported.", &[&count]));
        ui.add_space(6.0);
        egui::Grid::new("export-options")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                crate::output_ui::rows(ui, &mut options.output, false);
            });
        ui.checkbox(&mut options.bypass_effects, tr("Bypass effect plug-ins"));
        ui.checkbox(&mut options.automation, tr("Include volume/pan automation"));
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let ready = crate::bounce_encode::blocked(&options.output).is_none();
            go = ui
                .add_enabled(ready, egui::Button::new(tr("Choose Folder…")))
                .clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
    });
    s.file_menu.export.dialog = Some(options);
    if cancel || modal.should_close() {
        s.file_menu.export.dialog = None;
    } else if go {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title(tr("Export All Tracks"))
            .pick_folder()
        {
            s.file_menu.export.dialog = None;
            start(p, s, options, &folder);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;

    pub(crate) use prowave_studio::export_tracks::test_support::two_tracks;

    fn peak(path: &Path) -> f32 {
        let file = prowave_engine::AudioFile::open(path).unwrap();
        file.read_stereo()
            .unwrap()
            .iter()
            .fold(0.0, |m, s| m.max(s.abs()))
    }

    #[test]
    fn every_track_with_regions_gets_its_own_file_of_the_same_length() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = two_tracks();
        let silent = p.add_track(TrackKind::Aux);
        assert_eq!(tracks(&p), [0, 1], "{silent} has no regions");
        let mut s = UiState::new();
        crate::menus::apply("All Tracks as Audio Files…", &mut p, &mut s);
        assert!(s.file_menu.export.is_open());
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));

        start(&p, &mut s, Options::default(), dir.path());
        assert!(!crate::menus::enabled("All Tracks as Audio Files…", &p, &s));
        let queue = s.file_menu.export.queue.take().unwrap();
        let End::Done(files) = render_queue::run(queue) else {
            panic!("the export failed");
        };
        assert_eq!(
            files,
            [
                dir.path().join(format!("01 {}.wav", p.tracks[0].name)),
                dir.path().join("02 Lead_2.wav"),
            ]
        );
        let lengths: Vec<u64> = files
            .iter()
            .map(|f| prowave_engine::AudioFile::open(f).unwrap().frames)
            .collect();
        assert_eq!(lengths[0], lengths[1]);
        assert!(files.iter().all(|f| peak(f) > 0.001), "both are heard");
        assert!(p.tracks.iter().all(|t| !t.solo), "the project is untouched");
    }

    #[test]
    fn flac_is_written_as_flac_and_files_are_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let p = two_tracks();
        let mut options = Options::default();
        options.output.kind = FileKind::Flac;
        let first = jobs(&p, options, dir.path());
        std::fs::write(&first[1].path, b"mine").unwrap();
        let second = jobs(&p, options, dir.path());
        assert_ne!(first[1].path, second[1].path);
        let queue = RenderQueue::new(second, 48_000);
        let End::Done(files) = render_queue::run(queue) else {
            panic!("the export failed");
        };
        assert_eq!(&std::fs::read(&files[0]).unwrap()[..4], b"fLaC");
        assert_eq!(std::fs::read(&first[1].path).unwrap(), b"mine");
    }

    #[test]
    fn the_options_shape_the_copy_that_is_rendered() {
        let mut p = two_tracks();
        p.master_vol = 0.5;
        p.tracks[0]
            .auto
            .volume
            .push(crate::model::AutoPoint::new(0.0, -6.0));
        p.tracks[0].inserts.push(crate::model::Insert::new(
            prowave_engine::FxKind::Compressor,
        ));
        let options = Options {
            bypass_effects: true,
            automation: false,
            ..Options::default()
        };
        let copy = alone(&p, 0, options);
        assert!(copy.tracks[0].solo && !copy.tracks[1].solo);
        assert_eq!(copy.master_vol, 1.0);
        assert!(copy.tracks[0].auto.volume.is_empty());
        assert!(copy.tracks[0].inserts.iter().all(|i| i.bypass));
    }
}

//! File > Export > All Tracks as Audio Files… (also in the Mix menu): one audio file per track,
//! each the track alone with its channel strip and sends, all from the start of the song to the
//! end of its last region so they line up in another program. The master channel strip is left
//! out, as in Logic. Muted tracks are not exported.
use crate::bounce_output::{FileKind, Output};
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::{Project, TrackKind};
use crate::render_queue::{self, End, Job, RenderQueue};
use crate::UiState;
use prowave_export::{Dither, Normalize, Resolution};
use std::path::Path;

const LABELS: &[&str] = &["All Tracks as Audio Files…"];

#[derive(Default)]
pub(crate) struct State {
    dialog: Option<Options>,
    queue: Option<RenderQueue>,
}

impl State {
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.dialog.is_some() || self.queue.is_some()
    }

    pub(crate) fn running(&self) -> bool {
        self.queue.is_some()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Options {
    /// The file type, resolution, dither and Normalize of every file.
    pub output: Output,
    pub bypass_effects: bool,
    pub automation: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            output: Output {
                kind: FileKind::Wave,
                resolution: Resolution::Int24,
                dither: Dither::Tpdf,
                normalize: Normalize::Off,
                split: false,
                bit_rate: 256,
                lossless: false,
            },
            bypass_effects: false,
            automation: true,
        }
    }
}

/// The tracks that have something to export.
pub(crate) fn tracks(p: &Project) -> Vec<usize> {
    let strip_only = |kind| {
        matches!(
            kind,
            TrackKind::Vca
                | TrackKind::Folder
                | TrackKind::Aux
                | TrackKind::Bus
                | TrackKind::Output
                | TrackKind::ExternalMidi
        )
    };
    p.tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| !strip_only(t.kind) && !t.mute && !t.regions.is_empty())
        .map(|(i, _)| i)
        .collect()
}

/// The copy of the project that plays track `track` alone, as the options ask.
pub(crate) fn alone(p: &Project, track: usize, options: Options) -> Project {
    let mut copy = p.clone();
    crate::bounce::solo_only(&mut copy.tracks, track);
    copy.master_inserts.clear();
    copy.master_vol = 1.0;
    for t in &mut copy.tracks {
        if options.bypass_effects {
            for insert in &mut t.inserts {
                insert.bypass = true;
            }
        }
        if !options.automation {
            t.auto.volume.clear();
            t.auto.pan.clear();
        }
    }
    copy
}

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
    let cancel = end.is_none() && crate::render_queue::window(&queue, ctx, tr("Exporting tracks"));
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

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled: |_, p, s| !s.bouncing && !s.file_menu.rendering() && !tracks(p).is_empty(),
    apply: |_, _, s| s.file_menu.export.dialog = Some(Options::default()),
    window: Some(WindowId::ExportTracks),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;
    use crate::model::{Note, Region, RegionParams};

    /// Two instrument tracks with a note each, on an empty song.
    pub(crate) fn two_tracks() -> Project {
        let mut p = Project::empty();
        let region = |pitch| Region {
            name: "r".into(),
            start_bar: 1.0,
            len_bars: 1.0,
            notes: vec![Note {
                start: 0.0,
                len: 1.0,
                pitch,
                vel: 100,
                ..Default::default()
            }],
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: RegionParams::default(),
            auto: Default::default(),
            generated: None,
            aria: None,
            extra: Default::default(),
        };
        p.tracks[0].regions = vec![region(60)];
        let t = p.add_track(TrackKind::Instrument);
        p.tracks[t].regions = vec![region(72)];
        p.tracks[t].name = "Lead/2".into();
        p
    }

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

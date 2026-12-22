//! File > Export > Project as ADM BWF…: an ADM Broadcast Wave file (ITU-R BS.2076) of the song.
//! Pro Wave mixes in stereo, so the file holds either a stereo bed (the mix) or one stationary
//! object for each side of each track; see `prowave_export::adm` for what it is not.
use crate::bounce;
use crate::export_job::{ExportJob, Progress};
use crate::export_tracks;
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::model::Project;
use crate::render_queue;
use crate::UiState;
use prowave_export::adm::{self, Item, Programme, Samples};
use prowave_export::{pcm, Dither, Resolution};
use std::path::{Path, PathBuf};

const LABELS: &[&str] = &["Project as ADM BWF…"];

#[derive(Default)]
pub(crate) struct State {
    dialog: Option<Options>,
    job: Option<ExportJob>,
}

impl State {
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.dialog.is_some() || self.job.is_some()
    }

    pub(crate) fn running(&self) -> bool {
        self.job.is_some()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Content {
    /// The mix as a stereo bed.
    Bed,
    /// Two objects for each track, left and right.
    Objects,
}

#[derive(Clone, Copy)]
pub(crate) struct Options {
    content: Content,
    rate: u32,
    resolution: Resolution,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            content: Content::Bed,
            rate: 48_000,
            resolution: Resolution::Int24,
        }
    }
}

/// The end of the bar after the last region, as Share does it: what rings on is in the file.
fn end_beat(p: &Project) -> f64 {
    let end = render_queue::song_end(p);
    p.bar_to_beats((p.beats_to_bar(end) - 1e-6).ceil() + 1.0)
}

/// Folder for the object channels while the file is put together; removed with it.
struct Scratch(PathBuf);

impl Scratch {
    fn new(beside: &Path) -> std::io::Result<Self> {
        let mut name = beside.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{}.channels", std::process::id()));
        let dir = beside.with_file_name(name);
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Renders and writes; runs on the export's thread.
fn export(
    p: &Project,
    options: Options,
    tracks: &[usize],
    path: &Path,
    progress: &Progress,
) -> Result<Option<usize>, String> {
    let end = end_beat(p);
    let tempo = p.tempo_map();
    let frames = (tempo.seconds_at(end) * f64::from(options.rate)).round() as u64;
    // Frames of the renders before the current one, for the progress bar.
    let mut before = 0;
    let mut mix = |project: Project| -> Result<Option<Vec<f32>>, String> {
        let rendered = std::sync::atomic::AtomicU64::new(0);
        let cancel = &progress.cancel;
        let mix = std::thread::scope(|scope| {
            let render = scope.spawn(|| {
                bounce::offline_mix(project, 0.0, end, options.rate, &rendered, cancel)
            });
            while !render.is_finished() {
                let done = rendered.load(std::sync::atomic::Ordering::Relaxed);
                progress
                    .rendered
                    .store(before + done, std::sync::atomic::Ordering::Relaxed);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            render
                .join()
                .unwrap_or_else(|_| Err("the render stopped unexpectedly".into()))
        });
        before += frames;
        mix
    };

    let mut items = Vec::new();
    let scratch;
    match options.content {
        Content::Bed => {
            let Some(stereo) = mix(p.clone())? else {
                return Ok(None);
            };
            items.push(Item::Bed {
                name: p.name.clone(),
                left: Samples::Memory(pcm::channel(&stereo, 2, 0)),
                right: Samples::Memory(pcm::channel(&stereo, 2, 1)),
            });
        }
        Content::Objects => {
            scratch = Scratch::new(path).map_err(|e| e.to_string())?;
            for &track in tracks {
                let alone = export_tracks::alone(p, track, export_tracks::Options::default());
                let Some(stereo) = mix(alone)? else {
                    return Ok(None);
                };
                let name = &p.tracks[track].name;
                for (side, (letter, azimuth)) in
                    [("L", 30.0), ("R", -30.0)].into_iter().enumerate()
                {
                    let file = scratch.0.join(format!("{track}.{letter}.f32"));
                    let bytes: Vec<u8> = pcm::channel(&stereo, 2, side)
                        .iter()
                        .flat_map(|s| s.to_le_bytes())
                        .collect();
                    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
                    items.push(Item::Object {
                        name: format!("{name} {letter}"),
                        azimuth,
                        samples: Samples::File(file),
                    });
                }
            }
        }
    }
    let channels = match options.content {
        Content::Bed => 2,
        Content::Objects => items.len(),
    };
    let programme = Programme {
        title: p.name.clone(),
        sample_rate: options.rate,
        frames,
        items,
    };
    adm::write(path, &programme, options.resolution, Dither::Tpdf).map_err(|e| e.to_string())?;
    Ok(Some(channels))
}

/// A bed file and an objects file of `p` in `dir`, for `export_samples_tests`.
#[cfg(test)]
pub(crate) fn samples(p: &Project, dir: &Path) -> Result<(), String> {
    for (name, content) in [("adm_bed.wav", Content::Bed), ("adm_objects.wav", Content::Objects)] {
        let options = Options {
            content,
            ..Options::default()
        };
        let tracks = export_tracks::tracks(p);
        export(p, options, &tracks, &dir.join(name), &Progress::default())?;
    }
    Ok(())
}

fn start(p: &Project, s: &mut UiState, options: Options, path: PathBuf) {
    let tracks = export_tracks::tracks(p);
    let renders = match options.content {
        Content::Bed => 1,
        Content::Objects => tracks.len() as u64,
    };
    let seconds = p.tempo_map().seconds_at(end_beat(p));
    let total = (seconds * f64::from(options.rate)) as u64 * renders;
    let project = p.clone();
    let job = ExportJob::spawn(total, move |progress| {
        export(&project, options, &tracks, &path, progress).map(|done| {
            done.map(|channels| {
                trf(
                    "exported ADM BWF with {} channels to {}",
                    &[&channels, &path.display()],
                )
            })
        })
    });
    match job {
        Ok(job) => s.file_menu.adm.job = Some(job),
        Err(e) => s.status = Some(trf("Export failed: {}", &[&e])),
    }
}

fn poll(ctx: &egui::Context, s: &mut UiState) {
    let Some(job) = s.file_menu.adm.job.as_mut() else {
        return;
    };
    match job.poll() {
        None => job.window(ctx, tr("Exporting ADM BWF")),
        Some(outcome) => {
            s.file_menu.adm.job = None;
            s.status = Some(match outcome {
                Ok(Some(message)) => message,
                Ok(None) => tr("Export cancelled.").into(),
                Err(e) => trf("Export failed: {}", &[&e]),
            });
        }
    }
}

fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    poll(ctx, s);
    let Some(mut o) = s.file_menu.adm.dialog else {
        return;
    };
    let tracks = export_tracks::tracks(p).len();
    let fits = tracks * 2 <= adm::MAX_CHANNELS;
    let (mut go, mut cancel) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("export-adm")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(tr("Project as ADM BWF"));
        ui.add_space(6.0);
        ui.radio_value(&mut o.content, Content::Bed, tr("Stereo bed (the mix)"));
        ui.add_enabled_ui(fits && tracks > 0, |ui| {
            ui.radio_value(
                &mut o.content,
                Content::Objects,
                trf("One object per side of each track ({} objects)", &[&(tracks * 2)]),
            );
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(tr("Sample Rate"));
            ui.radio_value(&mut o.rate, 48_000, "48000 Hz");
            ui.radio_value(&mut o.rate, 96_000, "96000 Hz");
        });
        ui.horizontal(|ui| {
            ui.label(tr("Resolution"));
            ui.radio_value(&mut o.resolution, Resolution::Int16, tr("16-bit"));
            ui.radio_value(&mut o.resolution, Resolution::Int24, tr("24-bit"));
        });
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(tr(
                "Pro Wave mixes in stereo: the file has no surround or height channels and no moving objects, and it is not a Dolby Atmos master file. Objects are rendered without the master channel strip.",
            ))
            .weak(),
        );
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            go = ui.button(tr("Export…")).clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
    });
    s.file_menu.adm.dialog = Some(o);
    if cancel || modal.should_close() {
        s.file_menu.adm.dialog = None;
    } else if go {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("ADM BWF", &["wav"])
            .set_file_name(format!("{}.wav", render_queue::file_stem(&p.name)))
            .save_file()
        {
            s.file_menu.adm.dialog = None;
            start(p, s, o, path.with_extension("wav"));
        }
    }
}

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled: |_, p, s| !s.bouncing && !s.file_menu.rendering() && render_queue::song_end(p) > 0.0,
    apply: |_, _, s| s.file_menu.adm.dialog = Some(Options::default()),
    show,
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::export_tracks::tests::two_tracks;

    #[test]
    fn a_bed_and_objects_are_written_with_their_channels() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = two_tracks();
        let mut s = UiState::new();
        crate::menus::apply("Project as ADM BWF…", &mut p, &mut s);
        assert!(s.file_menu.adm.is_open());
        let mut h = crate::ui_test::Harness::new(900.0, 700.0);
        h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
        s.file_menu.adm.dialog = None;

        for (content, channels) in [(Content::Bed, 2u16), (Content::Objects, 4)] {
            let path = dir.path().join(format!("{content:?}.wav"));
            let options = Options {
                content,
                ..Options::default()
            };
            start(&p, &mut s, options, path.clone());
            let outcome = s.file_menu.adm.job.take().unwrap().wait();
            assert!(outcome.unwrap().is_some());
            let bytes = std::fs::read(&path).unwrap();
            assert_eq!(&bytes[..4], b"RIFF");
            assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), channels);
            // Two bars at 120 bpm: 4 s of 24-bit samples, and the metadata.
            let audio = 4 * 48_000 * usize::from(channels) * 3;
            assert!(bytes.len() > audio && bytes.len() < audio + 8_000);
            assert!(bytes.windows(4).any(|w| w == b"axml"));
        }
        // The scratch files are gone.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}

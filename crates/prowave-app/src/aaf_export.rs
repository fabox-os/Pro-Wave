//! File > Export > Project as AAF File…: the audio tracks as clips on a timeline, with the audio
//! inside the file, for another program to open as a session (Logic exports audio tracks only,
//! too). Each region becomes a clip with what the region itself does to its sound (gain, fades,
//! loops) printed into it. Volume and pan go into the file as settings of its tracks; sends and
//! plug-ins are left to the other program.
use crate::aaf_mix::{track_mix, Side};
use crate::bounce;
use crate::export_job::{ExportJob, Progress};
use crate::export_tracks;
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::{Project, Region, TrackKind};
use crate::render_queue;
use crate::UiState;
use prowave_export::{aaf, pcm, Resolution};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const LABELS: &[&str] = &["Project as AAF File…"];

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

#[derive(Clone, Copy)]
pub(crate) struct Options {
    rate: u32,
    resolution: Resolution,
    /// State the tracks' volume and pan in the file.
    mix: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            rate: 48_000,
            resolution: Resolution::Int24,
            mix: true,
        }
    }
}

/// One region to print, and where its clip goes.
struct Clip {
    track: usize,
    region: usize,
    /// Which of the track's rows it is on: regions that overlap need more than one.
    lane: usize,
    start: u64,
    end: u64,
}

/// The audio regions that are heard, in the order they start on each track.
fn clips(p: &Project, rate: u32) -> Vec<Clip> {
    let tempo = p.tempo_map();
    let frame = |beat: f64| (tempo.seconds_at(beat) * f64::from(rate)).round().max(0.0) as u64;
    let mut out = Vec::new();
    for track in export_tracks::tracks(p) {
        let t = &p.tracks[track];
        if t.kind != TrackKind::Audio {
            continue;
        }
        let mut regions: Vec<(u64, u64, usize)> = t
            .regions
            .iter()
            .enumerate()
            .filter(|(i, r)| r.audio.is_some() && crate::spotlight::heard(p, track, *i, r))
            .map(|(i, r)| {
                let start = frame(p.region_start_beats(r));
                (start, frame(p.region_loop_end_beats(r)), i)
            })
            .filter(|(start, end, _)| end > start)
            .collect();
        regions.sort_unstable();
        // Where each lane's last clip ends.
        let mut lanes: Vec<u64> = Vec::new();
        for (start, end, region) in regions {
            let lane = lanes
                .iter()
                .position(|&e| e <= start)
                .unwrap_or(lanes.len());
            if lane == lanes.len() {
                lanes.push(end);
            } else {
                lanes[lane] = end;
            }
            out.push(Clip {
                track,
                region,
                lane,
                start,
                end,
            });
        }
    }
    out
}

/// A project that plays `region` of `track` and nothing else does anything to its sound.
/// With `mix` in the file, the region's own volume and pan automation is left out too.
fn alone(p: &Project, track: usize, region: &Region, mix: bool) -> Project {
    let mut copy = p.clone();
    let mut t = p.tracks[track].clone();
    t.regions = vec![region.clone()];
    if mix {
        t.regions
            .iter_mut()
            .for_each(|r| r.auto = Default::default());
    }
    t.inserts.clear();
    t.sends.clear();
    t.auto = Default::default();
    t.volume_db = 0.0;
    t.pan = 0.0;
    t.mute = false;
    t.solo = false;
    t.monitor = false;
    t.output = 0;
    t.group = None;
    t.vca = None;
    t.indent = 0;
    copy.tracks = vec![t];
    copy.master_inserts.clear();
    copy.master_vol = 1.0;
    copy.spotlight = None;
    copy
}

/// The media of a region has two channels or more.
fn stereo(r: &Region) -> bool {
    r.audio.as_ref().is_some_and(|a| a.file.channels > 1)
}

/// Renders and writes; runs on the export's thread. `Ok(None)`: cancelled.
fn export(
    p: &Project,
    options: Options,
    path: &Path,
    progress: &Progress,
) -> Result<Option<usize>, String> {
    let fail = |e: std::io::Error| e.to_string();
    let clips = clips(p, options.rate);
    let mut writer =
        aaf::Writer::create(path, &p.name, options.rate, options.resolution).map_err(fail)?;
    // The file's tracks: per track and lane, one, or a left and a right one.
    let mut rows: Vec<(usize, usize, Vec<usize>)> = Vec::new();
    for clip in &clips {
        if rows.iter().any(|r| (r.0, r.1) == (clip.track, clip.lane)) {
            continue;
        }
        let t = &p.tracks[clip.track];
        let mut name = t.name.clone();
        if clip.lane > 0 {
            name = format!("{name} {}", clip.lane + 1);
        }
        let sides: &[&str] = if t.regions.iter().any(stereo) {
            &[".L", ".R"]
        } else {
            &[""]
        };
        let ids = sides
            .iter()
            .map(|side| writer.add_track(&format!("{name}{side}")).map_err(fail))
            .collect::<Result<Vec<_>, _>>()?;
        if options.mix {
            let total = clips.iter().map(|c| c.end).max().unwrap_or(0);
            let sides: &[Side] = if ids.len() == 2 {
                &[Side::Left, Side::Right]
            } else {
                &[Side::Mono]
            };
            for (&id, &side) in ids.iter().zip(sides) {
                let mix = track_mix(p, clip.track, side, options.rate, total);
                writer.set_mix(id, mix).map_err(fail)?;
            }
        }
        rows.push((clip.track, clip.lane, ids));
    }

    let mut before = 0;
    for clip in &clips {
        let region = &p.tracks[clip.track].regions[clip.region];
        let copy = alone(p, clip.track, region, options.mix);
        let (start, end) = (
            p.region_start_beats(region),
            p.region_loop_end_beats(region),
        );
        let rendered = AtomicU64::new(0);
        let mix = bounce::offline_mix(copy, start, end, options.rate, &rendered, &progress.cancel)?;
        let Some(mut mix) = mix else {
            return Ok(None);
        };
        let frames = clip.end - clip.start;
        before += frames;
        progress.rendered.store(before, Ordering::Relaxed);
        mix.resize(frames as usize * 2, 0.0);
        let ids = rows
            .iter()
            .find(|r| (r.0, r.1) == (clip.track, clip.lane))
            .map(|r| r.2.as_slice())
            .unwrap_or_default();
        for (side, &id) in ids.iter().enumerate() {
            // A mono file plays the same on both sides at the centre.
            let samples = pcm::channel(&mix, 2, side);
            let name = match (ids.len(), side) {
                (1, _) => region.name.clone(),
                (_, 0) => format!("{}.L", region.name),
                _ => format!("{}.R", region.name),
            };
            writer
                .add_clip(id, &name, clip.start, &samples)
                .map_err(fail)?;
        }
    }
    writer.finish().map_err(fail)?;
    Ok(Some(clips.len()))
}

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

fn start(p: &Project, s: &mut UiState, options: Options, path: PathBuf) {
    let total = clips(p, options.rate).iter().map(|c| c.end - c.start).sum();
    let project = p.clone();
    let job = ExportJob::spawn(total, move |progress| {
        export(&project, options, &path, progress).map(|done| {
            done.map(|clips| trf("exported {} regions to {}", &[&clips, &path.display()]))
        })
    });
    match job {
        Ok(job) => s.file_menu.aaf.job = Some(job),
        Err(e) => s.status = Some(trf("Export failed: {}", &[&e])),
    }
}

fn poll(ctx: &egui::Context, s: &mut UiState) {
    let Some(job) = s.file_menu.aaf.job.as_mut() else {
        return;
    };
    match job.poll() {
        None => crate::export_job::window(&job, ctx, tr("Exporting AAF")),
        Some(outcome) => {
            s.file_menu.aaf.job = None;
            s.status = Some(match outcome {
                Ok(Some(message)) => message,
                Ok(None) => tr("Export cancelled.").into(),
                Err(e) => trf("Export failed: {}", &[&e]),
            });
        }
    }
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    poll(ctx, s);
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
            for rate in [44_100, 48_000, 96_000] {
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
        ui.label(
            egui::RichText::new(tr(
                "Audio tracks only. Each region becomes a clip with its own gain, fades and loops printed into it; plug-ins and sends are not included. A stereo track becomes two mono tracks, .L and .R.",
            ))
            .weak(),
        );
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
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("AAF", &["aaf"])
            .set_file_name(format!("{}.aaf", render_queue::file_stem(&p.name)))
            .save_file()
        {
            s.file_menu.aaf.dialog = None;
            start(p, s, o, path.with_extension("aaf"));
        }
    }
}

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled: |_, p, s| {
        !s.bouncing
            && !s.file_menu.rendering()
            && p.tracks.iter().any(|t| {
                t.kind == TrackKind::Audio && !t.mute && t.regions.iter().any(|r| r.audio.is_some())
            })
    },
    apply: |_, _, s| s.file_menu.aaf.dialog = Some(Options::default()),
    window: Some(WindowId::AafExport),
    ..Feature::NONE
};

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

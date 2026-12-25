//! File > Export > Project as AAF File…: the audio tracks as clips on a timeline, with the audio
//! inside the file, for another program to open as a session (Logic exports audio tracks only,
//! too). Each region becomes a clip with what the region itself does to its sound (gain, fades,
//! loops) printed into it. Volume and pan go into the file as settings of its tracks; sends and
//! plug-ins are left to the other program.
use crate::aaf_mix::{track_mix, Side};
use crate::export_job::{ExportJob, Progress};
use crate::file_dialog::{FileDialogSpec, Picker};
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::TrackKind;
use crate::model::{Project, Region};
use crate::{bounce, export_tracks, render_queue, ViewState};
use prowave_export::{aaf, pcm, Resolution};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const LABELS: &[&str] = &["Project as AAF File…"];

#[derive(Default)]
pub struct State {
    pub dialog: Option<Options>,
    pub job: Option<ExportJob>,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.dialog.is_some() || self.job.is_some()
    }

    pub fn running(&self) -> bool {
        self.job.is_some()
    }
}

#[derive(Clone, Copy)]
pub struct Options {
    pub rate: u32,
    pub resolution: Resolution,
    /// State the tracks' volume and pan in the file.
    pub mix: bool,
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
pub struct Clip {
    pub track: usize,
    pub region: usize,
    /// Which of the track's rows it is on: regions that overlap need more than one.
    pub lane: usize,
    pub start: u64,
    pub end: u64,
}

/// The audio regions that are heard, in the order they start on each track.
pub fn clips(p: &Project, rate: u32) -> Vec<Clip> {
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
pub fn export(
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

/// Starts writing the file on a thread.
pub fn start(p: &Project, s: &mut ViewState, options: Options, path: PathBuf) {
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

/// Says how the export ended, once it has.
pub fn poll(s: &mut ViewState) {
    let Some(outcome) = s.file_menu.aaf.job.as_mut().and_then(ExportJob::poll) else {
        return;
    };
    s.file_menu.aaf.job = None;
    s.status = Some(match outcome {
        Ok(Some(message)) => message,
        Ok(None) => tr("Export cancelled.").into(),
        Err(e) => trf("Export failed: {}", &[&e]),
    });
}

/// The sample rates offered.
pub const RATES: [u32; 3] = [44_100, 48_000, 96_000];

/// What the window says the file holds.
pub fn note() -> &'static str {
    tr("Audio tracks only. Each region becomes a clip with its own gain, fades and loops printed into it; plug-ins and sends are not included. A stereo track becomes two mono tracks, .L and .R.")
}

/// The Save dialog that asks where the file goes.
pub fn destination(p: &Project) -> FileDialogSpec {
    FileDialogSpec::new(Picker::SaveFile)
        .filter("AAF", &["aaf"])
        .name(format!("{}.aaf", render_queue::file_stem(&p.name)))
}

pub const FEATURE: Feature = Feature {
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

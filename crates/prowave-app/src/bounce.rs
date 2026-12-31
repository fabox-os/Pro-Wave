//! File > Bounce > Project or Section…, Export > Track as Audio File…, Bounce In Place (Regions in
//! Place…) and Bounce and Join: writes what the engine plays into a WAV file.
//!
//! By default a bounce is **offline**, like Logic's Offline bounce: a copy of the project is played
//! through an engine that has no sound card (`prowave_engine::Engine::offline`), as fast as the
//! processor allows, on a background thread. The project and its transport are not touched while
//! it runs, and the file is the same mix the real-time path writes. A four-minute song takes a few
//! seconds, not four minutes.
//!
//! `PROWAVE_BOUNCE_REALTIME=1` brings back the real-time bounce: the live engine plays the song at
//! playing speed and hands its finished master frames over (`Command::SetCapture`) to a collector
//! thread, which writes them. It is the only path that needs the sound card.
//!
//! A bounce of a track or a region is only worth placing if that track or region is still the one
//! that was bounced when it ends. The bounce keeps a copy of what it read, and checks it against
//! the project at the end: a region or track that was edited, moved, deleted or reordered meanwhile
//! is not replaced (or exported) with audio it does not match.

use crate::bounce_finish::TruePeakLimiter;
use prowave_engine::{
    write_flac, write_flac_dithered, write_pcm_wav, write_wav, CaptureSink, Command, Engine,
    PcmDepth,
};
use rtrb::{Consumer, RingBuffer};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::engine_sync::EngineSync;
use crate::i18n::tr;
use crate::model::{Control, Note, Project, Region, RegionParams, Track};

/// The engine's ring holds about 1.4 s at 48 kHz. A collector thread empties it every couple
/// of milliseconds, so the ring only fills if that thread is starved for that long; if it
/// does, the engine counts the frames it lost and the bounce is refused.
const RING_FRAMES: usize = 65_536;

/// How long the collector sleeps when the ring is empty.
const COLLECT_EVERY: Duration = Duration::from_millis(2);

/// Frames an offline bounce renders per call to the engine.
const RENDER_BLOCK: usize = 512;
/// How long an offline bounce waits for the engine to take every change before it gives up.
const SETTLE_LIMIT: Duration = Duration::from_secs(120);
/// How long to wait between two checks while the engine takes its changes.
const SETTLE_STEP: Duration = Duration::from_millis(1);
/// The sample rate of an offline bounce when there is no audio device to take one from.
pub const OFFLINE_RATE: u32 = 48_000;

/// The parts of a region that a bounce of it depends on.
#[derive(Clone)]
pub struct RegionContent {
    name: String,
    start_bar: f32,
    len_bars: f32,
    notes: Vec<Note>,
    controls: Vec<Control>,
    params: RegionParams,
    /// The audio region's part of its file (start frame, length), if it is one.
    audio: Option<(u64, Option<u64>)>,
}

impl RegionContent {
    pub fn of(r: &Region) -> Self {
        Self {
            name: r.name.clone(),
            start_bar: r.start_bar,
            len_bars: r.len_bars,
            notes: r.notes.clone(),
            controls: r.controls.clone(),
            params: r.params,
            audio: r.audio.as_ref().map(|a| (a.start_frame, a.len_frames)),
        }
    }

    /// Whether `r` still has this content.
    pub fn matches(&self, r: &Region) -> bool {
        self.name == r.name
            && self.start_bar == r.start_bar
            && self.len_bars == r.len_bars
            && self.notes == r.notes
            && self.controls == r.controls
            && self.params == r.params
            && self.audio == r.audio.as_ref().map(|a| (a.start_frame, a.len_frames))
    }
}

/// What a bounce reads from the project, to check at its end.
#[derive(Clone)]
pub enum Target {
    /// The whole mix: whatever is heard while it runs is in the file.
    Project,
    /// One track: its name and every region on it.
    Track {
        index: usize,
        name: String,
        regions: Vec<RegionContent>,
    },
    /// Some regions of one track, each with its index and what it held.
    Regions {
        track: usize,
        track_name: String,
        regions: Vec<(usize, RegionContent)>,
    },
}

impl Target {
    fn track(project: &Project, index: usize) -> Result<Self, String> {
        let t = project.tracks.get(index).ok_or("no such track")?;
        Ok(Self::Track {
            index,
            name: t.name.clone(),
            regions: t.regions.iter().map(RegionContent::of).collect(),
        })
    }

    fn regions(project: &Project, track: usize, regions: &[usize]) -> Result<Self, String> {
        let t = project.tracks.get(track).ok_or("no such track")?;
        let held = regions
            .iter()
            .map(|&r| {
                t.regions
                    .get(r)
                    .map(|reg| (r, RegionContent::of(reg)))
                    .ok_or("no such region")
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self::Regions {
            track,
            track_name: t.name.clone(),
            regions: held,
        })
    }

    /// Whether the project still holds what this bounce was made from.
    pub fn still_there(&self, project: &Project) -> bool {
        match self {
            Self::Project => true,
            Self::Track {
                index,
                name,
                regions,
            } => project.tracks.get(*index).is_some_and(|t| {
                t.name == *name
                    && t.regions.len() == regions.len()
                    && t.regions.iter().zip(regions).all(|(r, c)| c.matches(r))
            }),
            Self::Regions {
                track,
                track_name,
                regions,
            } => project.tracks.get(*track).is_some_and(|t| {
                t.name == *track_name
                    && regions
                        .iter()
                        .all(|(i, content)| t.regions.get(*i).is_some_and(|r| content.matches(r)))
            }),
        }
    }
}

/// Exported WAV sample format. The existing 32-bit IEEE float path remains the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WavDepth {
    #[default]
    Float32,
    Pcm16,
    Pcm24,
}
impl WavDepth {
    fn pcm(self) -> Option<PcmDepth> {
        match self {
            Self::Float32 => None,
            Self::Pcm16 => Some(PcmDepth::Pcm16),
            Self::Pcm24 => Some(PcmDepth::Pcm24),
        }
    }
}

/// File > Bounce finishing controls. Dither applies only to final integer PCM exports.
/// Bounces in place are never changed by them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Finishing {
    /// Raise or lower the whole mix to a -1 dBFS sample peak before limiting.
    pub normalize: bool,
    /// Target integrated loudness at -14 LUFS, preserving true-peak headroom.
    pub normalize_loudness: bool,
    /// Hold the peaks, between the samples too, under [`CEILING_DB`].
    pub limit: bool,
    /// A mono file for the left channel and one for the right, both WAV.
    pub split: bool,
    /// WAV only: choose final integer PCM depth; float is never dithered.
    pub wav_depth: WavDepth,
    /// TPDF dither for integer PCM WAV and the existing 24-bit FLAC output.
    pub dither: bool,
}
impl Finishing {
    pub(crate) fn for_target(self, target: &Target) -> Self {
        match target {
            Target::Project => self,
            Target::Track { .. } => Self {
                wav_depth: self.wav_depth,
                dither: self.dither,
                // Preserve the existing track-export mix (no master normalization/limiter/split).
                ..Self::default()
            },
            Target::Regions { .. } => Self::default(),
        }
    }
}

/// The true-peak ceiling of Limit Peaks.
const CEILING_DB: f32 = -1.0;

/// The left and right files of a split bounce to `path`.
pub fn split_paths(path: &Path) -> [PathBuf; 2] {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Bounce");
    ["L", "R"].map(|side| path.with_file_name(format!("{stem}.{side}.wav")))
}

/// A mono 32-bit float WAV, written beside its name first so a reader never sees half a file.
fn write_mono(path: &Path, samples: &[f32], rate: u32) -> std::io::Result<()> {
    let data = u32::try_from(samples.len() * 4)
        .ok()
        .filter(|n| *n <= u32::MAX - 36)
        .ok_or_else(|| std::io::Error::other("too long for a WAV file"))?;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&rate.saturating_mul(4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        let v = if s.is_finite() { *s } else { 0.0 };
        b.extend_from_slice(&v.to_le_bytes());
    }
    let tmp = path.with_extension("wav.part");
    std::fs::write(&tmp, &b)?;
    std::fs::rename(&tmp, path)
}

/// Runs the limiter over the whole of `samples`, keeping their number: it is run on past the
/// end by as much as it delays the sound.
fn limit(samples: &mut [f32], rate: u32) {
    let mut limiter = TruePeakLimiter::new(CEILING_DB, rate);
    let delay = TruePeakLimiter::latency();
    let frames = samples.len() / 2;
    for i in 0..frames + delay {
        let input = if i < frames {
            [samples[i * 2], samples[i * 2 + 1]]
        } else {
            [0.0; 2]
        };
        let out = limiter.process(input);
        if let Some(at) = i.checked_sub(delay) {
            samples[at * 2] = out[0];
            samples[at * 2 + 1] = out[1];
        }
    }
}

/// Peak-normalise an exported mix using one common stereo gain (no compression).
/// Silence is unchanged and non-finite samples are contained.
fn normalize_peak(samples: &mut [f32]) {
    let mut peak = 0.0f32;
    for x in samples.iter_mut() {
        if !x.is_finite() {
            *x = 0.0;
        }
        peak = peak.max(x.abs());
    }
    if peak <= f32::MIN_POSITIVE {
        return;
    }
    let gain = 10.0f64.powf(f64::from(CEILING_DB) / 20.0) / f64::from(peak);
    for x in samples {
        *x = (f64::from(*x) * gain) as f32;
    }
}

/// Offline loudness adjustment using the same BS.1770 meter as Tidegauge.
/// A stereo-linked gain targets -14 LUFS, limited by available true-peak
/// headroom. No compression is implied; quiet or highly dynamic material can
/// remain below target. Silence and non-finite samples are contained.
fn normalize_loudness(samples: &mut [f32], rate: u32) {
    let mut meter = prowave_engine::tidegauge::Tidegauge::new(rate);
    for frame in samples.as_chunks_mut::<2>().0 {
        for x in frame.iter_mut() {
            if !x.is_finite() {
                *x = 0.0;
            }
        }
        meter.push(frame[0], frame[1]);
    }
    let reading = meter.reading();
    let Some(integrated) = reading.integrated.filter(|v| v.is_finite()) else {
        return;
    };
    let peak = reading.true_peak.max(reading.peak[0]).max(reading.peak[1]);
    let gain_db = (-14.0 - integrated).min(CEILING_DB - peak).min(24.0);
    if gain_db.is_finite() {
        let gain = 10.0f64.powf(f64::from(gain_db) / 20.0);
        for x in samples {
            *x = (f64::from(*x) * gain) as f32;
        }
    }
}

/// Writes the bounce of `samples` (interleaved stereo) to `path` with `finishing`, and returns
/// the file to name (the left one of a split bounce).
fn write_bounce(
    path: &Path,
    mut samples: Vec<f32>,
    rate: u32,
    finishing: Finishing,
) -> std::io::Result<PathBuf> {
    if finishing.normalize_loudness {
        normalize_loudness(&mut samples, rate);
    } else if finishing.normalize {
        normalize_peak(&mut samples);
    }
    if finishing.limit {
        limit(&mut samples, rate);
    }
    if finishing.split {
        let [left, right] = split_paths(path);
        for (side, file) in [&left, &right].into_iter().enumerate() {
            if let Some(depth) = finishing.wav_depth.pcm() {
                write_pcm_wav(file, &samples, rate, depth, finishing.dither, Some(side))?;
            } else {
                let channel: Vec<f32> = samples.iter().skip(side).step_by(2).copied().collect();
                write_mono(file, &channel, rate)?;
            }
        }
        return Ok(left);
    }
    if is_flac(path) {
        if finishing.dither {
            write_flac_dithered(path, &samples, rate)?;
        } else {
            write_flac(path, &samples, rate)?;
        }
    } else if let Some(depth) = finishing.wav_depth.pcm() {
        write_pcm_wav(path, &samples, rate, depth, finishing.dither, None)?;
    } else {
        write_wav(path, &samples, rate)?;
    }
    Ok(path.to_path_buf())
}

/// A finished bounce: the file, and whether its region can take its place (`placeable` is
/// false when the region changed during the bounce; the file is kept either way).
pub struct Finished {
    pub path: PathBuf,
    pub placeable: bool,
}

/// A bounce in progress: offline (the default) or real-time (`PROWAVE_BOUNCE_REALTIME=1`).
pub enum Bounce {
    RealTime(RealTime),
    Offline(Offline),
    Batch(Batch),
}

/// Whether `PROWAVE_BOUNCE_REALTIME=1` asks for the real-time bounce.
fn realtime_requested() -> bool {
    std::env::var_os("PROWAVE_BOUNCE_REALTIME").is_some_and(|v| v == "1")
}

impl Bounce {
    /// File > Export > All Tracks as Audio Files. Always offline: no solo/transport changes in
    /// the editor, and all WAVs start at the same project beat and have the same frame count.
    pub(crate) fn start_all_tracks(
        sample_rate: u32,
        project: &Project,
        folder: PathBuf,
        finishing: Finishing,
    ) -> Result<Self, String> {
        Batch::begin(sample_rate, project, folder, finishing).map(Self::Batch)
    }

    /// Bounces `start_beat` to `end_beat` (the whole mix) into `path`.
    pub fn start(
        engine: Option<&mut Engine>,
        project: &mut Project,
        start_beat: f64,
        end_beat: f64,
        path: PathBuf,
    ) -> Result<Self, String> {
        Self::begin(
            engine,
            project,
            start_beat,
            end_beat,
            path,
            Target::Project,
            None,
        )
    }

    /// Bounces one track: the other tracks are soloed off for the bounce, so only this track —
    /// with its effects, sends and their returns — reaches the master.
    pub fn start_track(
        engine: Option<&mut Engine>,
        project: &mut Project,
        track: usize,
        start_beat: f64,
        end_beat: f64,
        path: PathBuf,
    ) -> Result<Self, String> {
        let target = Target::track(project, track)?;
        Self::begin(
            engine,
            project,
            start_beat,
            end_beat,
            path,
            target,
            Some(track),
        )
    }

    /// Bounces `regions` of `track` over their span, soloing the track. The regions are only
    /// replaced when they are still the ones bounced (see [`Finished::placeable`]).
    pub fn start_regions(
        engine: Option<&mut Engine>,
        project: &mut Project,
        track: usize,
        regions: &[usize],
        start_beat: f64,
        end_beat: f64,
        path: PathBuf,
    ) -> Result<Self, String> {
        let target = Target::regions(project, track, regions)?;
        Self::begin(
            engine,
            project,
            start_beat,
            end_beat,
            path,
            target,
            Some(track),
        )
    }

    /// The offline bounce needs no device: `engine` only gives its sample rate when there is one.
    /// The real-time bounce needs the engine.
    fn begin(
        engine: Option<&mut Engine>,
        project: &mut Project,
        start_beat: f64,
        end_beat: f64,
        path: PathBuf,
        target: Target,
        solo: Option<usize>,
    ) -> Result<Self, String> {
        if realtime_requested() {
            let engine =
                engine.ok_or_else(|| tr("cannot bounce: there is no audio output").to_string())?;
            return RealTime::begin(engine, project, start_beat, end_beat, path, target, solo)
                .map(Self::RealTime);
        }
        let sample_rate = engine.map_or(OFFLINE_RATE, |e| e.sample_rate());
        Offline::begin(
            sample_rate,
            project,
            start_beat,
            end_beat,
            path,
            target,
            solo,
        )
        .map(Self::Offline)
    }

    /// Sets the finishing options; the target decides what can apply to the exported file.
    pub fn set_finishing(&mut self, finishing: Finishing) {
        match self {
            Self::RealTime(running) => running.finishing = finishing,
            Self::Offline(running) => running.finishing = finishing,
            // Copied into the batch worker at begin, before the first track can render.
            Self::Batch(_) => {}
        }
    }

    /// Whether this is the real-time bounce (the song plays through the sound card).
    pub fn is_realtime(&self) -> bool {
        matches!(self, Self::RealTime(_))
    }

    /// Works the bounce on, once a frame. Returns whether it still runs.
    pub fn advance(&mut self, project: &Project) -> bool {
        match self {
            Self::RealTime(running) => running.poll(project),
            Self::Offline(running) => running.advance(project),
            Self::Batch(running) => running
                .worker
                .as_ref()
                .is_some_and(|worker| !worker.is_finished()),
        }
    }

    /// The share of the bounce done, 0 to 1.
    pub fn progress(&self, project: &Project) -> f32 {
        match self {
            Self::RealTime(running) => running.progress(project),
            Self::Offline(running) => running.progress(),
            Self::Batch(running) => running.progress(),
        }
    }

    /// The beat the bounce ends at.
    pub fn end_beat(&self) -> f64 {
        match self {
            Self::RealTime(running) => running.end_beat,
            Self::Offline(running) => running.end_beat,
            Self::Batch(running) => running.end_beat,
        }
    }

    /// Stops the bounce early. A real-time bounce stops the transport; an offline one stops
    /// rendering at its next block. Either way [`Bounce::finish`] reports it cancelled.
    pub fn cancel(&mut self, project: &mut Project) {
        match self {
            Self::RealTime(_) => project.playing = false,
            Self::Offline(running) => running.cancel.store(true, Ordering::Release),
            Self::Batch(running) => running.cancel.store(true, Ordering::Release),
        }
    }

    /// Ends a bounce that [`Bounce::advance`] reported finished. `Ok(None)`: it was cancelled.
    /// `reached_end` is for the real-time bounce (the transport got to the end beat).
    pub fn finish(
        self,
        engine: Option<&mut Engine>,
        project: &mut Project,
        reached_end: bool,
    ) -> Result<Option<Finished>, String> {
        match self {
            Self::RealTime(running) => {
                let engine = engine
                    .ok_or_else(|| tr("cannot bounce: there is no audio output").to_string())?;
                running.finish(engine, project, reached_end)
            }
            Self::Offline(running) => running.finish(),
            Self::Batch(running) => running.finish(),
        }
    }
}

/// Only region-bearing source tracks that actually produce audio inside Pro Wave. Aux returns
/// are included in each source's mix, not exported again as duplicate stems; external MIDI has
/// no offline audio source. Empty arrangement tracks likewise have no material to export.
pub(crate) fn batch_tracks(project: &Project) -> impl Iterator<Item = (usize, &Track)> {
    project
        .tracks
        .iter()
        .enumerate()
        .take(prowave_engine::MAX_TRACKS)
        .filter(|(_, track)| {
            matches!(
                track.kind,
                crate::model::TrackKind::Instrument
                    | crate::model::TrackKind::Audio
                    | crate::model::TrackKind::Drummer
            ) && !track.regions.is_empty()
        })
}

/// One worker for the whole stem set. The normal bounce progress/Escape cancellation UI also
/// drives this job. Successful completion reports a destination directory rather than one WAV.
pub struct Batch {
    worker: Option<JoinHandle<Result<Option<Finished>, String>>>,
    cancel: Arc<AtomicBool>,
    rendered: Arc<AtomicU64>,
    total: u64,
    end_beat: f64,
}

impl Batch {
    fn begin(
        sample_rate: u32,
        project: &Project,
        folder: PathBuf,
        finishing: Finishing,
    ) -> Result<Self, String> {
        let tracks: Vec<usize> = batch_tracks(project).map(|(i, _)| i).collect();
        let end_beat = project
            .tracks
            .iter()
            .flat_map(|t| t.regions.iter())
            .map(|r| project.region_end_beats(r))
            .fold(0.0, f64::max);
        let frames = frames_between(project, 0.0, end_beat, sample_rate);
        if tracks.is_empty() || frames == 0 {
            return Err("no internal audio tracks to export".into());
        }
        // A WAV's RIFF length must fit its 32-bit header; use the worst case 32-bit stereo.
        if frames > u64::from(u32::MAX - 36) / 8 {
            return Err("the project is too long for a WAV export".into());
        }
        let total = frames
            .checked_mul(tracks.len() as u64)
            .ok_or("the track export is too large")?;
        let mut copy = project.clone();
        copy.cycle = false;
        copy.metronome = false;
        copy.recording = false;
        copy.counting_in = false;
        copy.playing = false;
        copy.position_beats = 0.0;
        let plugins = crate::hosted_plugins::OfflinePlugins::capture(&mut copy);
        let cancel = Arc::new(AtomicBool::new(false));
        let rendered = Arc::new(AtomicU64::new(0));
        let worker = {
            let cancel = cancel.clone();
            let rendered = rendered.clone();
            thread::Builder::new()
                .name("prowave-track-export".into())
                .spawn(move || {
                    batch_render(
                        copy,
                        &plugins,
                        &tracks,
                        sample_rate,
                        frames,
                        &folder,
                        finishing,
                        &rendered,
                        &cancel,
                    )
                })
                .map_err(|e| format!("cannot start the track export: {e}"))?
        };
        Ok(Self {
            worker: Some(worker),
            cancel,
            rendered,
            total,
            end_beat,
        })
    }

    fn progress(&self) -> f32 {
        (self.rendered.load(Ordering::Relaxed) as f64 / self.total.max(1) as f64).clamp(0.0, 1.0)
            as f32
    }

    fn finish(mut self) -> Result<Option<Finished>, String> {
        let worker = self
            .worker
            .take()
            .ok_or_else(|| tr("the bounce has not finished").to_string())?;
        if !worker.is_finished() {
            return Err(tr("the bounce has not finished").to_string());
        }
        worker
            .join()
            .map_err(|_| "the track export stopped unexpectedly".to_string())?
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

/// The private render set is never published until every stem has been written successfully.
/// The final folder is freshly created by tempfile, and each filename is published with an
/// atomic no-clobber operation. If publication fails or is cancelled, remove only the files
/// created by this job (never somebody else's file, even inside its fresh destination folder).
struct PublishFolder {
    path: PathBuf,
    owned: Vec<PathBuf>,
    completed: bool,
}
impl Drop for PublishFolder {
    fn drop(&mut self) {
        if !self.completed {
            for path in &self.owned {
                let _ = std::fs::remove_file(path);
            }
            let _ = std::fs::remove_dir(&self.path);
        }
    }
}

fn publish_folder(
    source: &Path,
    destination: &Path,
    name: &str,
    files: &[String],
    cancel: &AtomicBool,
) -> std::io::Result<Option<PathBuf>> {
    if cancel.load(Ordering::Acquire) {
        return Ok(None);
    }
    let folder = tempfile::Builder::new()
        .prefix(&format!("{} - Tracks ", crate::file_name(name)))
        .tempdir_in(destination)?
        .keep();
    let mut output = PublishFolder {
        path: folder,
        owned: Vec::new(),
        completed: false,
    };
    for name in files {
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        let path = output.path.join(name);
        let temp = tempfile::TempPath::try_from_path(source.join(name))?;
        temp.persist_noclobber(&path).map_err(|e| e.error)?;
        output.owned.push(path);
    }
    if cancel.load(Ordering::Acquire) {
        return Ok(None);
    }
    output.completed = true;
    Ok(Some(output.path.clone()))
}

#[allow(clippy::too_many_arguments)]
fn batch_render(
    project: Project,
    plugins: &crate::hosted_plugins::OfflinePlugins,
    tracks: &[usize],
    rate: u32,
    frames: u64,
    folder: &Path,
    finishing: Finishing,
    progress: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<Option<Finished>, String> {
    if cancel.load(Ordering::Acquire) {
        return Ok(None);
    }
    let staging = tempfile::Builder::new()
        .prefix(".prowave-export-")
        .tempdir_in(folder)
        .map_err(|e| format!("{}: {e}", folder.display()))?;
    // Match the existing per-track WAV export options. Do not separately normalize stems or
    // split channels, since either would change their relative mix or alignment.
    let finishing = Finishing {
        wav_depth: finishing.wav_depth,
        dither: finishing.dither,
        ..Finishing::default()
    };
    let mut files = Vec::new();
    for (ordinal, &track) in tracks.iter().enumerate() {
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        let mut stem = project.clone();
        solo_only(&mut stem.tracks, track);
        for (i, t) in stem.tracks.iter_mut().enumerate() {
            if i != track && t.kind.has_regions() {
                // A source marked Solo Safe must not contaminate another stem; muted sources
                // and their instruments/inserts aren't needed at all. Aux routing is untouched.
                t.mute = true;
                t.solo_safe = false;
                t.regions.clear();
                t.inserts.clear();
                t.vst3_instrument = None;
                t.soundfont = None;
                t.sampler = None;
                t.drums = None;
                t.epiano = None;
            }
        }
        let name = format!(
            "{:03} {}.wav",
            track + 1,
            crate::file_name(&project.tracks[track].name)
        );
        let stem_frames = AtomicU64::new(0);
        let offset = ordinal as u64 * frames;
        let Some(samples) = plugins.with(|| {
            render_with_offset(stem, rate, frames, &stem_frames, progress, offset, cancel)
        })?
        else {
            return Ok(None);
        };
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        let path = staging.path().join(&name);
        write_bounce(&path, samples, rate, finishing)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        files.push(name);
    }
    let published = publish_folder(staging.path(), folder, &project.name, &files, cancel)
        .map_err(|e| format!("{}: {e}", folder.display()))?;
    Ok(published.map(|path| Finished {
        path,
        placeable: false,
    }))
}

/// An offline bounce. The project is copied when the bounce starts; a thread plays the copy through
/// an engine with no sound card and returns its frames, then a second thread writes them to `path`.
/// The project's own transport and solos are never touched.
pub struct Offline {
    cancel: Arc<AtomicBool>,
    /// Frames rendered so far, for the progress; the bounce is `total` frames long.
    rendered: Arc<AtomicU64>,
    total: u64,
    target: Target,
    pub end_beat: f64,
    path: PathBuf,
    sample_rate: u32,
    placeable: bool,
    stage: Stage,
    finishing: Finishing,
}

/// Where an offline bounce is: rendering its frames, writing them, or done.
enum Stage {
    Rendering(JoinHandle<Result<Option<Vec<f32>>, String>>),
    Writing(JoinHandle<std::io::Result<PathBuf>>),
    Done(Result<Option<Finished>, String>),
}

impl Offline {
    fn begin(
        sample_rate: u32,
        project: &Project,
        start_beat: f64,
        end_beat: f64,
        path: PathBuf,
        target: Target,
        solo: Option<usize>,
    ) -> Result<Self, String> {
        let mut copy = project.clone();
        // The copy plays once through from the start: no cycle, no metronome, no count-in.
        copy.cycle = false;
        copy.metronome = false;
        copy.recording = false;
        copy.counting_in = false;
        copy.playing = false;
        copy.position_beats = start_beat;
        if let Some(track) = solo {
            solo_only(&mut copy.tracks, track);
        }
        let plugins = crate::hosted_plugins::OfflinePlugins::capture(&mut copy);
        let total = frames_between(&copy, start_beat, end_beat, sample_rate);
        let cancel = Arc::new(AtomicBool::new(false));
        let rendered = Arc::new(AtomicU64::new(0));
        let thread = {
            let cancel = Arc::clone(&cancel);
            let rendered = Arc::clone(&rendered);
            thread::Builder::new()
                .name("prowave-offline-bounce".into())
                .spawn(move || {
                    plugins.with(|| render(copy, sample_rate, total, &rendered, &cancel))
                })
                .map_err(|e| format!("cannot start the bounce: {e}"))?
        };
        Ok(Self {
            finishing: Finishing::default(),
            cancel,
            rendered,
            total,
            target,
            end_beat,
            path,
            sample_rate,
            placeable: false,
            stage: Stage::Rendering(thread),
        })
    }

    /// Moves the bounce on: starts the file write when the frames are ready, and checks the
    /// target at that moment. Returns whether it still runs.
    fn advance(&mut self, project: &Project) -> bool {
        let stage = std::mem::replace(&mut self.stage, Stage::Done(Ok(None)));
        self.stage = match stage {
            Stage::Rendering(thread) if !thread.is_finished() => Stage::Rendering(thread),
            Stage::Rendering(thread) => match thread.join() {
                Ok(Ok(Some(samples))) => {
                    self.placeable = self.target.still_there(project);
                    if matches!(self.target, Target::Track { .. }) && !self.placeable {
                        Stage::Done(Err(
                            "the track changed during the bounce, so no file was written; bounce again"
                                .to_string(),
                        ))
                    } else {
                        let path = self.path.clone();
                        let rate = self.sample_rate;
                        let finishing = self.finishing_of_target();
                        match thread::Builder::new()
                            .name("prowave-bounce-write".into())
                            .spawn(move || write_bounce(&path, samples, rate, finishing))
                        {
                            Ok(writer) => Stage::Writing(writer),
                            Err(e) => Stage::Done(Err(format!("cannot write the bounce: {e}"))),
                        }
                    }
                }
                Ok(Ok(None)) => Stage::Done(Ok(None)),
                Ok(Err(e)) => Stage::Done(Err(e)),
                Err(_) => Stage::Done(Err("the bounce stopped unexpectedly".to_string())),
            },
            Stage::Writing(thread) if !thread.is_finished() => Stage::Writing(thread),
            Stage::Writing(thread) => Stage::Done(match thread.join() {
                Ok(Ok(path)) => Ok(Some(Finished {
                    path,
                    placeable: self.placeable,
                })),
                Ok(Err(e)) => Err(format!("{}: {e}", self.path.display())),
                Err(_) => Err("the bounce stopped unexpectedly".to_string()),
            }),
            done @ Stage::Done(_) => done,
        };
        matches!(self.stage, Stage::Rendering(_) | Stage::Writing(_))
    }

    /// The finishing that applies to what this bounce writes.
    fn finishing_of_target(&self) -> Finishing {
        self.finishing.for_target(&self.target)
    }

    fn progress(&self) -> f32 {
        match &self.stage {
            Stage::Rendering(_) if self.total > 0 => (self.rendered.load(Ordering::Relaxed) as f64
                / self.total as f64)
                .clamp(0.0, 1.0) as f32,
            Stage::Rendering(_) => 0.0,
            Stage::Writing(_) | Stage::Done(_) => 1.0,
        }
    }

    fn finish(mut self) -> Result<Option<Finished>, String> {
        match std::mem::replace(&mut self.stage, Stage::Done(Ok(None))) {
            Stage::Done(result) => result,
            _ => Err(tr("the bounce has not finished").to_string()),
        }
    }
}

impl Drop for Offline {
    /// A bounce dropped while it renders stops at its next block; its thread is not waited for.
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

/// How many frames the bounce from `start_beat` to `end_beat` is at `sample_rate`, by the tempo map
/// of `project`.
pub(crate) fn frames_between(
    project: &Project,
    start_beat: f64,
    end_beat: f64,
    sample_rate: u32,
) -> u64 {
    let tempo = project.tempo_map();
    let seconds = tempo.seconds_at(end_beat) - tempo.seconds_at(start_beat);
    (seconds * f64::from(sample_rate)).round().max(0.0) as u64
}

/// Renders `project` (a bounce's copy, its transport at the start) for `total` frames and returns
/// the interleaved stereo frames, or `None` when `cancel` was set. Runs on the bounce's own thread.
fn render(
    project: Project,
    sample_rate: u32,
    total: u64,
    rendered: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<Option<Vec<f32>>, String> {
    render_with_offset(project, sample_rate, total, rendered, rendered, 0, cancel)
}

pub(crate) fn render_with_offset(
    mut project: Project,
    sample_rate: u32,
    total: u64,
    rendered: &AtomicU64,
    aggregate: &AtomicU64,
    offset: u64,
    cancel: &AtomicBool,
) -> Result<Option<Vec<f32>>, String> {
    let engine = Engine::offline(sample_rate).map_err(|e| e.to_string())?;
    let mut sync = EngineSync::new(engine, &project);
    let mut block = vec![0f32; RENDER_BLOCK * 2];
    // Everything the engine needs is applied while the transport stands still.
    if !settle(&mut sync, &mut project, &mut block, cancel)? {
        return Ok(None);
    }
    let check = |sync: &EngineSync, project: &Project| {
        sync.offline_vst3_failure(project)
            .or_else(crate::hosted_plugins::offline_failure)
            .map_or(Ok(()), Err)
    };
    check(&sync, &project)?;
    project.playing = true;
    if !settle(&mut sync, &mut project, &mut block, cancel)? {
        return Ok(None);
    }
    check(&sync, &project)?;
    // Grown as the frames come: reserving the whole bounce up front would cost a long song
    // its full size before the first frame.
    let mut samples = Vec::new();
    let mut done = 0u64;
    while done < total {
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        let frames = RENDER_BLOCK.min((total - done) as usize);
        let out = &mut block[..frames * 2];
        sync.engine.render_offline(out).map_err(|e| e.to_string())?;
        // A child plugin may fail after being successfully attached. Abort the export before
        // publishing any audio containing a silently substituted native instrument/dry track.
        check(&sync, &project)?;
        samples
            .try_reserve(out.len())
            .map_err(|_| "not enough memory to render the bounce")?;
        samples.extend_from_slice(out);
        done += frames as u64;
        rendered.store(done, Ordering::Relaxed);
        aggregate.store(offset + done, Ordering::Relaxed);
    }
    check(&sync, &project)?;
    Ok(Some(samples))
}

/// Sends every change of `project` the engine has not taken yet. The engine takes its queue only
/// while it renders, so the blocks made meanwhile are thrown away (the transport is stopped, so no
/// time passes in them). `Ok(false)`: cancelled.
fn settle(
    sync: &mut EngineSync,
    project: &mut Project,
    block: &mut [f32],
    cancel: &AtomicBool,
) -> Result<bool, String> {
    let limit = Instant::now() + SETTLE_LIMIT;
    while !sync.settle(project) {
        if cancel.load(Ordering::Acquire) {
            return Ok(false);
        }
        if Instant::now() >= limit {
            return Err(
                tr("the engine did not take the project in time; no file was written").to_string(),
            );
        }
        sync.engine
            .render_offline(block)
            .map_err(|e| e.to_string())?;
        thread::sleep(SETTLE_STEP);
    }
    Ok(true)
}

/// The real-time bounce: the song plays through the sound card, and the engine hands over what
/// is heard (`Command::SetCapture`).
pub struct RealTime {
    finishing: Finishing,
    /// Gathers the engine's frames; returns them when stopped.
    collector: Option<JoinHandle<Vec<f32>>>,
    stop: Arc<AtomicBool>,
    /// Frames the engine's ring had no room for, shared with the engine.
    dropped: Arc<AtomicU64>,
    target: Target,
    pub start_beat: f64,
    pub end_beat: f64,
    /// The playhead's place, the cycle, the metronome and the solos before the bounce, put
    /// back when it ends.
    was_at: f64,
    was_cycle: bool,
    was_metronome: bool,
    /// Each track's name and solo state before a track bounce (empty for a project bounce).
    was_solos: Vec<(String, bool)>,
    path: PathBuf,
    sample_rate: u32,
}

impl RealTime {
    fn begin(
        engine: &mut Engine,
        project: &mut Project,
        start_beat: f64,
        end_beat: f64,
        path: PathBuf,
        target: Target,
        solo: Option<usize>,
    ) -> Result<Self, String> {
        let (frames, received) = RingBuffer::<[f32; 2]>::new(RING_FRAMES);
        let stop = Arc::new(AtomicBool::new(false));
        let dropped = Arc::new(AtomicU64::new(0));
        let collector = {
            let stop = stop.clone();
            thread::Builder::new()
                .name("prowave-bounce".into())
                .spawn(move || collect(received, &stop))
                .map_err(|e| format!("cannot start the bounce: {e}"))?
        };
        let sink = CaptureSink {
            frames,
            dropped: dropped.clone(),
        };
        if !engine.send(Command::SetCapture(Some(sink))) {
            stop.store(true, Ordering::Release);
            let _ = collector.join();
            return Err("the engine is busy; try the bounce again".to_string());
        }
        let was_solos = match solo {
            Some(track) => solo_only(&mut project.tracks, track),
            None => Vec::new(),
        };
        let bounce = Self {
            finishing: Finishing::default(),
            collector: Some(collector),
            stop,
            dropped,
            target,
            start_beat,
            end_beat,
            was_at: project.position_beats,
            was_cycle: project.cycle,
            was_metronome: project.metronome,
            was_solos,
            path,
            sample_rate: engine.sample_rate(),
        };
        // A bounce plays once through, from its start, without the metronome's clicks (they
        // are mixed before the master fader, so they would be in the file).
        bounce.take_transport(project);
        Ok(bounce)
    }

    /// Takes the transport for the bounce: no cycle, no metronome, playing from the start.
    fn take_transport(&self, project: &mut Project) {
        project.cycle = false;
        project.metronome = false;
        project.position_beats = self.start_beat;
        project.playing = true;
    }

    /// Puts the transport back the way it was before the bounce.
    fn restore_transport(&self, project: &mut Project) {
        project.playing = false;
        project.cycle = self.was_cycle;
        project.metronome = self.was_metronome;
        project.position_beats = self.was_at;
        restore_solos(&mut project.tracks, &self.was_solos);
    }

    /// Whether the bounce is still running: the transport plays and has not reached the end.
    pub fn poll(&self, project: &Project) -> bool {
        project.playing && project.position_beats < self.end_beat
    }

    /// The share of the section that has been played, 0 to 1.
    pub fn progress(&self, project: &Project) -> f32 {
        let span = self.end_beat - self.start_beat;
        if span <= 0.0 {
            return 1.0;
        }
        (((project.position_beats - self.start_beat) / span) as f32).clamp(0.0, 1.0)
    }

    /// Stops the bounce and puts the transport back. With `reached_end`, the frames gathered
    /// are written to the file; without it (the user stopped) nothing is written.
    ///
    /// Errors (no file is written): the engine did not take the stop command, the capture ring
    /// lost frames, or the track being bounced changed while it ran.
    fn finish(
        mut self,
        engine: &mut Engine,
        project: &mut Project,
        reached_end: bool,
    ) -> Result<Option<Finished>, String> {
        let stopped = engine.send(Command::SetCapture(None));
        self.restore_transport(project);
        self.stop.store(true, Ordering::Release);
        let samples = match self.collector.take().map(JoinHandle::join) {
            Some(Ok(samples)) => samples,
            Some(Err(_)) => return Err("the bounce stopped unexpectedly".to_string()),
            None => Vec::new(),
        };
        if !reached_end {
            return Ok(None);
        }
        if !stopped {
            return Err("the engine did not stop the bounce; no file was written".to_string());
        }
        let lost = self.dropped.load(Ordering::Relaxed);
        if lost > 0 {
            return Err(format!(
                "the bounce lost {lost} frames while the app was busy, so no file was written; bounce again"
            ));
        }
        let placeable = self.target.still_there(project);
        if matches!(self.target, Target::Track { .. }) && !placeable {
            return Err(
                "the track changed during the bounce, so no file was written; bounce again"
                    .to_string(),
            );
        }
        let finishing = self.finishing.for_target(&self.target);
        let written = write_bounce(&self.path, samples, self.sample_rate, finishing)
            .map_err(|e| format!("{}: {e}", self.path.display()))?;
        Ok(Some(Finished {
            path: written,
            placeable,
        }))
    }
}

impl Drop for RealTime {
    /// A bounce that is dropped without `finish` still stops its collector thread.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.collector.take() {
            let _ = handle.join();
        }
    }
}

/// Gathers the frames the engine writes until `stop` is set (every frame written before the
/// stop is read: the stop flag is read before each drain).
fn collect(mut received: Consumer<[f32; 2]>, stop: &AtomicBool) -> Vec<f32> {
    let mut samples = Vec::new();
    loop {
        let stopping = stop.load(Ordering::Acquire);
        while let Ok(frame) = received.pop() {
            samples.push(frame[0]);
            samples.push(frame[1]);
        }
        if stopping {
            return samples;
        }
        thread::sleep(COLLECT_EVERY);
    }
}

/// Solos `track` and mutes the solo of every other track. Returns each track's name and solo
/// state before, for [`restore_solos`].
pub fn solo_only(tracks: &mut [Track], track: usize) -> Vec<(String, bool)> {
    let before = tracks.iter().map(|t| (t.name.clone(), t.solo)).collect();
    for (i, t) in tracks.iter_mut().enumerate() {
        t.solo = i == track;
    }
    before
}

/// Puts back the solo states from [`solo_only`]. Each saved state goes to the track at the
/// same position if it still has the same name, otherwise to the first track with that name;
/// a track that was deleted meanwhile is skipped.
pub fn restore_solos(tracks: &mut [Track], saved: &[(String, bool)]) {
    for (position, (name, solo)) in saved.iter().enumerate() {
        let by_position = tracks.get(position).filter(|t| t.name == *name).is_some();
        let index = if by_position {
            Some(position)
        } else {
            tracks.iter().position(|t| t.name == *name)
        };
        if let Some(t) = index.and_then(|i| tracks.get_mut(i)) {
            t.solo = *solo;
        }
    }
}

/// Whether a bounce to `path` is a FLAC file (by its extension); anything else is a WAV file.
pub fn is_flac(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("flac"))
}

/// `dir/stem.wav`, or `dir/stem 2.wav`, `stem 3.wav`… whichever is free. A bounce never
/// overwrites a file an earlier bounce wrote, because undo can still point at it.
pub fn free_path(dir: &Path, stem: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.wav"));
    if !first.exists() {
        return first;
    }
    let mut n = 2u32;
    loop {
        let path = dir.join(format!("{stem} {n}.wav"));
        if !path.exists() {
            return path;
        }
        n += 1;
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::model::TrackKind;

    /// A bounce with no engine behind it: its state maths is what the tests check.
    fn bounced(start_beat: f64, end_beat: f64) -> RealTime {
        RealTime {
            finishing: Finishing::default(),
            collector: None,
            stop: Arc::new(AtomicBool::new(false)),
            dropped: Arc::new(AtomicU64::new(0)),
            target: Target::Project,
            start_beat,
            end_beat,
            was_at: 0.0,
            was_cycle: false,
            was_metronome: false,
            was_solos: Vec::new(),
            path: PathBuf::from("bounce.wav"),
            sample_rate: 48_000,
        }
    }

    pub(super) fn region(name: &str, start_bar: f32, notes: Vec<Note>) -> Region {
        Region {
            name: name.into(),
            start_bar,
            len_bars: 2.0,
            notes,
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: RegionParams::default(),
            generated: None,
            aria: None,
        }
    }

    pub(super) fn note(pitch: u8) -> Note {
        Note {
            start: 0.0,
            len: 1.0,
            pitch,
            vel: 100,
        }
    }

    /// A project with one instrument track holding `regions`.
    pub(super) fn project_with(regions: Vec<Region>) -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        p.tracks[0].regions = regions;
        p
    }

    /// A Hydrogen kit as a real one is written: camel-case tags, a layer for each velocity,
    /// samples next to the `drumkit.xml`.
    fn write_kit(dir: &std::path::Path, note_tags: bool) {
        // 16-bit stereo PCM, as most kits' samples are.
        let tone = |hz: f32| -> Vec<u8> {
            let mut data = Vec::new();
            for i in 0..44_100 {
                let v =
                    ((i as f32 * hz * std::f32::consts::TAU / 44_100.0).sin() * 24_000.0) as i16;
                data.extend_from_slice(&v.to_le_bytes());
            }
            let mut out = b"RIFF".to_vec();
            out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
            out.extend_from_slice(b"WAVEfmt ");
            out.extend_from_slice(&16u32.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&44_100u32.to_le_bytes());
            out.extend_from_slice(&(44_100u32 * 2).to_le_bytes());
            out.extend_from_slice(&2u16.to_le_bytes());
            out.extend_from_slice(&16u16.to_le_bytes());
            out.extend_from_slice(b"data");
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&data);
            out
        };
        std::fs::write(dir.join("Kick.wav"), tone(60.0)).unwrap();
        std::fs::write(dir.join("Snare.wav"), tone(200.0)).unwrap();
        let note = |n: u8| {
            if note_tags {
                format!("<midiOutChannel>-1</midiOutChannel><midiOutNote>{n}</midiOutNote>")
            } else {
                String::new()
            }
        };
        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<drumkit_info>\n<name>TestKit</name>\n\
             <author>x</author><info>x</info><license>x</license>\n<instrumentList>\n\
             <instrument><id>0</id><name>Kick</name><volume>1</volume><isMuted>false</isMuted>\
             {} <exclude>-1</exclude>\
             <layer><filename>Kick.wav</filename><min>0</min><max>1</max><gain>1</gain><pitch>0</pitch></layer>\
             </instrument>\n\
             <instrument><id>1</id><name>Snare</name><volume>1</volume><isMuted>false</isMuted>\
             {} <exclude>-1</exclude>\
             <layer><filename>Snare.wav</filename><min>0</min><max>1</max><gain>1</gain><pitch>0</pitch></layer>\
             </instrument>\n</instrumentList>\n</drumkit_info>\n",
            note(36),
            note(38)
        );
        std::fs::write(dir.join("drumkit.xml"), xml).unwrap();
    }

    /// The project of a user who chose the kit at `xml` for the instrument track, with `pitch`
    /// played once.
    fn kit_project(xml: &std::path::Path, pitch: u8) -> Project {
        let path = xml.to_string_lossy().into_owned();
        let bank = crate::soundfonts::load(&path).unwrap();
        let first = bank
            .presets()
            .first()
            .map(|pr| (pr.bank, pr.program))
            .unwrap();
        let mut p = project_with(vec![region("Kit", 1.0, vec![note(pitch)])]);
        p.tracks[0].soundfont = Some(crate::model::SoundFontUse {
            path,
            bank: first.0,
            program: first.1,
        });
        p
    }

    fn loudest(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    #[test]
    fn a_hydrogen_kit_plays_on_the_notes_of_its_instruments() {
        for note_tags in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            write_kit(dir.path(), note_tags);
            let xml = dir.path().join("drumkit.xml");
            let kick = loudest(&render_of(&kit_project(&xml, 36), 2.0));
            // A kit with no note tags numbers its instruments from C1: the snare is the next note.
            let snare_note = if note_tags { 38 } else { 37 };
            let snare = loudest(&render_of(&kit_project(&xml, snare_note), 2.0));
            let off_the_kit = loudest(&render_of(&kit_project(&xml, 72), 2.0));
            println!("note tags {note_tags}: kick {kick}, snare {snare}, note 72 {off_the_kit}");
            assert!(kick > 0.05, "the kick is heard (note tags {note_tags})");
            assert!(snare > 0.05, "the snare is heard (note tags {note_tags})");
            assert!(off_the_kit < 1e-3, "a note outside the kit is silent");
        }
    }

    #[test]
    fn a_downloaded_h2drumkit_archive_plays_too() {
        let dir = tempfile::tempdir().unwrap();
        let kit = dir.path().join("TestKit");
        std::fs::create_dir_all(&kit).unwrap();
        write_kit(&kit, true);
        let archive = dir.path().join("TestKit.h2drumkit");
        let gz = flate2::write::GzEncoder::new(
            std::fs::File::create(&archive).unwrap(),
            flate2::Compression::fast(),
        );
        let mut tar = tar::Builder::new(gz);
        tar.append_dir_all("TestKit", &kit).unwrap();
        tar.into_inner().unwrap().finish().unwrap();
        let xml = crate::hydrogen_archive::unpack(&archive, &dir.path().join("kits")).unwrap();
        let kick = loudest(&render_of(&kit_project(&xml, 36), 2.0));
        assert!(kick > 0.05, "the unpacked kit plays ({kick})");
    }

    #[test]
    fn a_bounce_runs_from_its_start_to_its_end_beat() {
        let running = bounced(4.0, 12.0);
        let mut project = Project::empty();
        project.playing = true;
        project.position_beats = 4.0;
        assert!(running.poll(&project), "just started");
        assert_eq!(running.progress(&project), 0.0);
        project.position_beats = 8.0;
        assert!(running.poll(&project));
        assert!((running.progress(&project) - 0.5).abs() < 1e-6);
        project.position_beats = 12.0;
        assert!(!running.poll(&project), "the end beat ends it");
        assert_eq!(running.progress(&project), 1.0);
    }

    #[test]
    fn stopping_the_transport_ends_a_bounce() {
        let running = bounced(0.0, 16.0);
        let mut project = Project::empty();
        project.position_beats = 3.0;
        project.playing = false;
        assert!(!running.poll(&project));
        assert!((running.progress(&project) - 3.0 / 16.0).abs() < 1e-6);
    }

    #[test]
    fn a_bounce_silences_the_metronome_and_gives_the_transport_back() {
        let mut running = bounced(4.0, 12.0);
        running.was_at = 30.0;
        running.was_cycle = true;
        running.was_metronome = true;
        let mut project = Project::empty();
        project.cycle = true;
        project.metronome = true;
        running.take_transport(&mut project);
        assert!(!project.cycle && !project.metronome, "the clicks stay out");
        assert!(project.playing);
        assert_eq!(project.position_beats, 4.0);
        running.restore_transport(&mut project);
        assert!(project.cycle && project.metronome);
        assert!(!project.playing);
        assert_eq!(project.position_beats, 30.0);
    }

    #[test]
    fn solo_only_solos_one_track_and_restore_gives_the_solos_back() {
        let mut project = Project::empty();
        project.tracks.clear();
        project.add_track(TrackKind::Instrument);
        project.add_track(TrackKind::Instrument);
        project.tracks[0].solo = false;
        project.tracks[1].solo = true;
        let saved = solo_only(&mut project.tracks, 0);
        assert!(project.tracks[0].solo && !project.tracks[1].solo);
        restore_solos(&mut project.tracks, &saved);
        assert!(!project.tracks[0].solo && project.tracks[1].solo);
    }

    #[test]
    fn restored_solos_follow_a_track_that_moved() {
        let mut project = Project::empty();
        project.tracks.clear();
        project.add_track(TrackKind::Instrument);
        project.add_track(TrackKind::Instrument);
        let names: Vec<String> = project.tracks.iter().map(|t| t.name.clone()).collect();
        project.tracks[1].solo = true;
        let saved = solo_only(&mut project.tracks, 0);
        // The second track is moved to the front while the bounce runs.
        project.tracks.swap(0, 1);
        restore_solos(&mut project.tracks, &saved);
        let solo_name = project
            .tracks
            .iter()
            .find(|t| t.solo)
            .map(|t| t.name.clone());
        assert_eq!(
            solo_name,
            Some(names[1].clone()),
            "the solo stays with its track"
        );
        assert_eq!(project.tracks.iter().filter(|t| t.solo).count(), 1);
    }

    #[test]
    fn a_region_that_was_not_changed_is_still_there() {
        let project = project_with(vec![region("Lead", 1.0, vec![note(60)])]);
        let target = Target::regions(&project, 0, &[0]).unwrap();
        assert!(target.still_there(&project));
    }

    #[test]
    fn a_region_moved_deleted_or_edited_is_not_still_there() {
        let mut project = project_with(vec![
            region("Lead", 1.0, vec![note(60)]),
            region("Bass", 3.0, vec![note(36)]),
        ]);
        let target = Target::regions(&project, 0, &[0]).unwrap();

        // An edited note.
        project.tracks[0].regions[0].notes[0].pitch = 61;
        assert!(!target.still_there(&project), "the notes changed");
        project.tracks[0].regions[0].notes[0].pitch = 60;
        assert!(target.still_there(&project), "changed back, same again");

        // A moved region.
        project.tracks[0].regions[0].start_bar = 2.0;
        assert!(!target.still_there(&project), "moved");
        project.tracks[0].regions[0].start_bar = 1.0;

        // The region at that index is another one (the first was deleted).
        project.tracks[0].regions.remove(0);
        assert!(
            !target.still_there(&project),
            "another region now sits there"
        );
    }

    #[test]
    fn a_track_renamed_or_reordered_is_not_still_there() {
        let mut project = project_with(vec![region("Lead", 1.0, vec![note(60)])]);
        project.add_track(TrackKind::Instrument);
        let target = Target::regions(&project, 0, &[0]).unwrap();
        project.tracks.swap(0, 1);
        assert!(!target.still_there(&project), "the track moved");
        project.tracks.swap(0, 1);
        project.tracks[0].name = "Renamed".into();
        assert!(!target.still_there(&project), "the track was renamed");
    }

    #[test]
    fn a_track_target_notices_a_region_added_or_removed() {
        let mut project = project_with(vec![region("Lead", 1.0, vec![note(60)])]);
        let target = Target::track(&project, 0).unwrap();
        assert!(target.still_there(&project));
        project.tracks[0]
            .regions
            .push(region("Extra", 5.0, vec![note(62)]));
        assert!(!target.still_there(&project));
    }

    #[test]
    fn a_track_target_that_no_longer_exists_is_not_still_there() {
        let mut project = project_with(vec![region("Lead", 1.0, vec![note(60)])]);
        let target = Target::track(&project, 0).unwrap();
        project.tracks.clear();
        assert!(!target.still_there(&project));
    }

    #[test]
    fn only_a_flac_extension_makes_a_flac_bounce() {
        assert!(is_flac(Path::new("mix.flac")));
        assert!(is_flac(Path::new("/a/b/MIX.FLAC")));
        assert!(!is_flac(Path::new("mix.wav")));
        assert!(!is_flac(Path::new("flac")));
        assert!(!is_flac(Path::new("mix.flac.wav")));
    }

    #[test]
    fn free_path_never_returns_an_existing_file() {
        let dir = std::env::temp_dir().join(format!("prowave-free-path-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = free_path(&dir, "Lead 1.000");
        assert_eq!(first, dir.join("Lead 1.000.wav"));
        std::fs::write(&first, b"x").unwrap();
        let second = free_path(&dir, "Lead 1.000");
        assert_eq!(second, dir.join("Lead 1.000 2.wav"));
        std::fs::write(&second, b"x").unwrap();
        assert_eq!(free_path(&dir, "Lead 1.000"), dir.join("Lead 1.000 3.wav"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_collector_keeps_every_frame_written_while_it_runs() {
        let (mut frames, received) = RingBuffer::<[f32; 2]>::new(64);
        let stop = Arc::new(AtomicBool::new(false));
        let collector = {
            let stop = stop.clone();
            thread::spawn(move || collect(received, &stop))
        };
        // Far more frames than the ring holds, so the collector must keep emptying it.
        for i in 0..20_000 {
            let frame = [i as f32, -(i as f32)];
            while frames.push(frame).is_err() {
                thread::yield_now();
            }
        }
        stop.store(true, Ordering::Release);
        let samples = collector.join().unwrap();
        assert_eq!(samples.len(), 20_000 * 2);
        assert_eq!(samples[2 * 19_999], 19_999.0);
        assert_eq!(samples[2 * 19_999 + 1], -19_999.0);
    }

    /// Renders `p` from beat 0 to `end_beat` offline, as a bounce does, and returns its frames.
    pub(super) fn render_of(p: &Project, end_beat: f64) -> Vec<f32> {
        let total = frames_between(p, 0.0, end_beat, OFFLINE_RATE);
        let copy = p.clone();
        let cancel = AtomicBool::new(false);
        let rendered = AtomicU64::new(0);
        render(copy, OFFLINE_RATE, total, &rendered, &cancel)
            .expect("the render works")
            .expect("it was not cancelled")
    }

    /// A project with one region of an A4 note at its start.
    fn one_note_project() -> Project {
        project_with(vec![region("Lead", 1.0, vec![note(69)])])
    }

    #[test]
    fn two_bars_at_the_default_tempo_are_four_seconds_of_frames() {
        let p = one_note_project();
        assert_eq!(
            frames_between(&p, 0.0, 8.0, 48_000),
            192_000,
            "8 beats at 120 BPM"
        );
        assert_eq!(frames_between(&p, 4.0, 4.0, 48_000), 0, "an empty span");
    }

    #[test]
    fn an_offline_render_plays_the_notes_and_repeats_bit_for_bit() {
        let p = one_note_project();
        let a = render_of(&p, 2.0);
        let b = render_of(&p, 2.0);
        assert_eq!(
            a.len(),
            frames_between(&p, 0.0, 2.0, OFFLINE_RATE) as usize * 2
        );
        assert!(a.iter().any(|s| s.abs() > 1e-3), "the note is heard");
        assert!(
            a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()),
            "two offline renders are identical"
        );
    }

    #[test]
    fn a_cancelled_offline_render_gives_no_frames() {
        let p = one_note_project();
        let total = frames_between(&p, 0.0, 2.0, OFFLINE_RATE);
        let cancel = AtomicBool::new(true);
        let rendered = AtomicU64::new(0);
        let out = render(p.clone(), OFFLINE_RATE, total, &rendered, &cancel);
        assert!(matches!(out, Ok(None)), "cancelled before any frame");
        assert_eq!(rendered.load(Ordering::Relaxed), 0);
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    fn vst3_export_fixture(dir: &Path) -> Option<crate::model::Vst3InstrumentUse> {
        let path = dir.join("export-fixture.vst3");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../prowave-plugin-host/tests/vst3_instrument_fixture.c");
        let built = std::process::Command::new("cc")
            .args(["-std=c11", "-shared", "-fPIC", "-O2", "-o"])
            .arg(&path)
            .arg(fixture)
            .status();
        if matches!(&built, Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
            eprintln!("VST3 export fixture compiler unavailable");
            return None;
        }
        assert!(built.unwrap().success());
        let info = prowave_plugin_host::ExperimentalVst3Instrument::scan(&path)
            .unwrap()
            .remove(0);
        Some(crate::model::Vst3InstrumentUse {
            format: "vst3".into(),
            path: std::fs::canonicalize(path)
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            class_id: info.id,
            name: info.name,
            state_hex: "040000000000803e".into(), // fixture state: 4-byte component, quarter gain
            parameters: Vec::new(),
            parameter_info: vec![("Gain".into(), 250_000)],
        })
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    fn vst3_export_track(
        p: &mut Project,
        name: &str,
        instrument: crate::model::Vst3InstrumentUse,
        pitch: u8,
        bars: f32,
    ) -> usize {
        let track = p.add_track(TrackKind::Instrument);
        let region = p.add_midi_region(track, 1.0, bars).unwrap();
        let t = &mut p.tracks[track];
        t.name = name.to_string();
        // The native ABI fixture refuses non-channel-four events and pitches other than 61.
        t.midi_channel = 4;
        t.vst3_instrument = Some(instrument);
        t.regions[region].notes.push(Note {
            start: 0.02,
            len: 0.1,
            pitch,
            vel: 100,
        });
        track
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    fn finish_fixture_export(
        mut running: Bounce,
        p: &mut Project,
    ) -> Result<Option<Finished>, String> {
        let deadline = Instant::now() + Duration::from_secs(30);
        while running.advance(p) {
            assert!(Instant::now() < deadline, "fixture export timed out");
            thread::sleep(Duration::from_millis(2));
        }
        running.finish(None, p, true)
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    #[test]
    fn approved_vst3_instances_export_independent_stems_and_their_combined_audio() {
        let dir = tempfile::tempdir().unwrap();
        let Some(reference) = vst3_export_fixture(dir.path()) else {
            return;
        };
        // Consent is a real fingerprinted entry in the test-only in-memory approval list;
        // the worker goes through the production approval/load/render path, not a bypass.
        let _approval = crate::vst3_track_ui::approve_bounce_fixture_for_test(&reference);
        let mut p = Project::empty();
        p.tracks.clear();
        p.tempo = 120.0;
        let first = vst3_export_track(&mut p, "Quarter", reference.clone(), 61, 0.25);
        let mut other = reference.clone();
        other.state_hex = "040000000000003f".into(); // half gain in saved state
        other.parameters = vec![(0, 750_000)]; // override it to three-quarter gain
        let second = vst3_export_track(&mut p, "Three quarters", other.clone(), 61, 0.25);
        p.tracks[second].solo_safe = true;
        p.position_beats = 0.2;
        p.cycle = true;
        p.metronome = true;
        let before = crate::file_commands::content(&p);
        let output = dir.path().join("stems");
        std::fs::create_dir(&output).unwrap();
        let running =
            Bounce::start_all_tracks(OFFLINE_RATE, &p, output, Finishing::default()).unwrap();
        let stems = finish_fixture_export(running, &mut p)
            .unwrap()
            .unwrap()
            .path;
        let mut files: Vec<_> = std::fs::read_dir(stems)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        files.sort();
        assert_eq!(files.len(), 2);
        let decode = |path: &Path| {
            prowave_engine::AudioFile::open(path)
                .unwrap()
                .read_stereo()
                .unwrap()
        };
        let a = decode(&files[0]);
        let b = decode(&files[1]);
        let peak = |audio: &[f32]| audio.iter().map(|x| x.abs()).fold(0.0f32, f32::max);
        assert_eq!(a.len(), b.len());
        assert!(
            a.as_chunks::<2>()
                .0
                .iter()
                .any(|s| s[0] > 0.03 && s[1] < -0.03),
            "must be actual VST3 output, not built-in synth"
        );
        assert!(b
            .as_chunks::<2>()
            .0
            .iter()
            .any(|s| s[0] > 0.03 && s[1] < -0.03));
        assert!(
            (peak(&b) / peak(&a) - 3.0).abs() < 0.03,
            "state and per-instance parameter override are independent: {} vs {}",
            peak(&a),
            peak(&b)
        );
        let mixed = dir.path().join("combined.wav");
        let running = Bounce::start(None, &mut p, 0.0, 1.0, mixed.clone()).unwrap();
        assert!(finish_fixture_export(running, &mut p).unwrap().is_some());
        let mix = decode(&mixed);
        assert_eq!(mix.len(), a.len());
        assert!(
            (peak(&mix) - peak(&a) - peak(&b)).abs() < 0.003,
            "both instances must sound together"
        );
        assert_eq!(p.tracks[first].vst3_instrument, Some(reference));
        assert_eq!(p.tracks[second].vst3_instrument, Some(other));
        assert_eq!(
            crate::file_commands::content(&p),
            before,
            "export cannot edit the project"
        );
        assert_eq!(p.position_beats, 0.2);
        assert!(p.cycle && p.metronome && !p.playing);
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    #[test]
    fn approved_vst3_live_and_persisted_timeline_controls_change_foreign_audio() {
        use crate::model::{Control, CHANNEL_PRESSURE, PITCH_BEND};
        let dir = tempfile::tempdir().unwrap();
        let Some(reference) = vst3_export_fixture(dir.path()) else {
            return;
        };
        let _approval = crate::vst3_track_ui::approve_bounce_fixture_for_test(&reference);
        let mut p = Project::empty();
        p.tracks.clear();
        p.tempo = 120.0;
        let index = vst3_export_track(&mut p, "Mapped instrument", reference, 61, 0.25);
        p.tracks[index].regions[0].notes[0].len = 0.55;
        // Play the actual approved native instrument via EngineSync and send live hardware
        // controller commands while the note stays held. No generic in-engine gain is tweaked.
        let mut sync = EngineSync::new(Engine::offline(OFFLINE_RATE).unwrap(), &p);
        let mut audio = [0.; 1024];
        let deadline = Instant::now() + Duration::from_secs(30);
        while !sync.settle(&mut p) {
            sync.engine.render_offline(&mut audio).unwrap();
            assert!(Instant::now() < deadline, "mapped VST3i did not load");
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(sync.offline_vst3_failure(&p), None);
        assert!(sync.engine.send(Command::NoteOn {
            track: index as u16,
            pitch: 61,
            vel: 100
        }));
        let steady = |sync: &mut EngineSync, audio: &mut [f32]| {
            sync.engine.render_offline(audio).unwrap();
            let end = audio.len() - 2;
            assert!(
                audio[end] > 0.015 && audio[end + 1] < -0.015,
                "must hear held foreign VST3 note"
            );
            audio[end]
        };
        let base = steady(&mut sync, &mut audio);
        let control = |sync: &mut EngineSync, audio: &mut [f32], number, value| {
            assert!(sync.engine.send(Command::LiveControl {
                track: index as u16,
                number,
                value
            }));
            steady(sync, audio)
        };
        let near = |actual: f32, expected: f32| {
            assert!(
                (actual - expected).abs() < 0.003,
                "actual {actual}, expected {expected}"
            )
        };
        // Fixture's IMidiMapping maps CC 7 and pitch bend to gain42, pressure to a hidden
        // multiplier43; read-only CC8 and nonexistent CC9 must do nothing.
        near(control(&mut sync, &mut audio, 7, 127), base * 4.0);
        near(
            control(&mut sync, &mut audio, PITCH_BEND, 8192),
            base * 4.0 * 8192.0 / 16383.0,
        );
        let pressured = base * 4.0 * 8192.0 / 16383.0 * 64.0 / 127.0;
        near(
            control(&mut sync, &mut audio, CHANNEL_PRESSURE, 64),
            pressured,
        );
        near(control(&mut sync, &mut audio, 8, 0), pressured);
        near(control(&mut sync, &mut audio, 9, 0), pressured);
        assert!(sync.engine.send(Command::NoteOffTrack {
            track: index as u16,
            pitch: 61
        }));
        sync.engine.render_offline(&mut audio).unwrap();
        assert!(audio[512..].iter().all(|sample| sample.abs() < 0.00001));
        drop(sync);

        // A saved MIDI region's controller points must survive native save/reopen and arrive
        // sample-timed at the actual VST3i in an offline WAV, not only in the Event List.
        let controls = vec![
            Control {
                start: 0.10,
                num: 7,
                val: 127,
            },
            Control {
                start: 0.20,
                num: PITCH_BEND,
                val: 8192,
            },
            Control {
                start: 0.30,
                num: CHANNEL_PRESSURE,
                val: 64,
            },
            Control {
                start: 0.36,
                num: 8,
                val: 0,
            },
            Control {
                start: 0.40,
                num: 9,
                val: 0,
            },
        ];
        p.tracks[index].regions[0].controls = controls.clone();
        let session = dir.path().join("mapped.prowave");
        crate::project_io::save_project(&p, &session).unwrap();
        let (mut reopened, _) =
            crate::project_io::open_project(&session, &egui::Context::default()).unwrap();
        assert_eq!(reopened.tracks[index].regions[0].controls, controls);
        let output = dir.path().join("mapped.wav");
        let running = Bounce::start(None, &mut reopened, 0.0, 1.0, output.clone()).unwrap();
        assert!(finish_fixture_export(running, &mut reopened)
            .unwrap()
            .is_some());
        let samples = prowave_engine::AudioFile::open(&output)
            .unwrap()
            .read_stereo()
            .unwrap();
        let at = |beat: f64| {
            let frame = (beat * f64::from(OFFLINE_RATE) / 2.0).round() as usize;
            let l = samples[frame * 2];
            let r = samples[frame * 2 + 1];
            assert!(
                l > 0.015 && r < -0.015,
                "fixture signal at beat {beat}: {l}, {r}"
            );
            l
        };
        let first = at(0.05);
        near(first, base);
        near(at(0.15), first * 4.0);
        near(at(0.25), first * 4.0 * 8192.0 / 16383.0);
        near(at(0.35), pressured);
        near(at(0.45), pressured);
        assert_eq!(reopened.tracks[index].regions[0].controls, controls);
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    #[test]
    fn approved_vst3_invalid_component_state_aborts_both_export_modes() {
        let dir = tempfile::tempdir().unwrap();
        let Some(reference) = vst3_export_fixture(dir.path()) else {
            return;
        };
        let _approval = crate::vst3_track_ui::approve_bounce_fixture_for_test(&reference);
        let mut invalid = reference.clone();
        invalid.name = "Refused state fixture".into();
        invalid.state_hex = "0400000000008040".into(); // component itself rejects 4.0 gain
        assert!(
            crate::vst3_track_ui::is_approved(&invalid),
            "fixture file is approved; the invalid state, not permission, must be refused"
        );
        assert!(prowave_project::Vst3InstrumentDoc::valid_state_hex(
            &invalid.state_hex
        ));
        let mut p = Project::empty();
        p.tracks.clear();
        let index = vst3_export_track(&mut p, "Bad state", invalid.clone(), 61, 0.25);
        let output = dir.path().join("output");
        std::fs::create_dir(&output).unwrap();
        let path = output.join("mix.wav");
        let running = Bounce::start(None, &mut p, 0.0, 1.0, path.clone()).unwrap();
        let error = finish_fixture_export(running, &mut p).err().unwrap();
        assert!(
            error.contains("Refused state fixture") && error.contains("failed to load"),
            "{error}"
        );
        assert!(!path.exists());
        let running =
            Bounce::start_all_tracks(OFFLINE_RATE, &p, output.clone(), Finishing::default())
                .unwrap();
        let error = finish_fixture_export(running, &mut p).err().unwrap();
        assert!(
            error.contains("Refused state fixture") && error.contains("failed to load"),
            "{error}"
        );
        assert_eq!(std::fs::read_dir(&output).unwrap().count(), 0);
        assert_eq!(p.tracks[index].vst3_instrument, Some(invalid));
        assert_eq!(p.tracks[index].regions[0].notes[0].pitch, 61);
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    #[test]
    fn approved_vst3_processing_failure_after_a_good_stem_leaves_no_partial_batch() {
        let dir = tempfile::tempdir().unwrap();
        let Some(reference) = vst3_export_fixture(dir.path()) else {
            return;
        };
        let _approval = crate::vst3_track_ui::approve_bounce_fixture_for_test(&reference);
        let mut p = Project::empty();
        p.tracks.clear();
        vst3_export_track(&mut p, "Good stem", reference.clone(), 61, 0.25);
        // A genuine processing refusal from the fixture, not missing code or unapproved state.
        vst3_export_track(&mut p, "Bad note stem", reference, 62, 0.25);
        let output = dir.path().join("output");
        std::fs::create_dir(&output).unwrap();
        let sentinel = output.join("preserve.wav");
        std::fs::write(&sentinel, b"existing user file").unwrap();
        let running =
            Bounce::start_all_tracks(OFFLINE_RATE, &p, output.clone(), Finishing::default())
                .unwrap();
        let error = finish_fixture_export(running, &mut p).err().unwrap();
        assert!(
            error.contains("Bad note stem") && error.contains("failed during rendering"),
            "{error}"
        );
        assert_eq!(
            std::fs::read_dir(&output).unwrap().count(),
            1,
            "first staged stem was not published"
        );
        assert_eq!(std::fs::read(sentinel).unwrap(), b"existing user file");
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    #[test]
    fn export_refuses_a_replaced_approved_vst3_binary_even_with_unchanged_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let Some(reference) = vst3_export_fixture(dir.path()) else {
            return;
        };
        let _approval = crate::vst3_track_ui::approve_bounce_fixture_for_test(&reference);
        assert!(crate::vst3_track_ui::is_approved(&reference));
        let path = Path::new(&reference.path);
        let original = std::fs::metadata(path).unwrap();
        // Same size and timestamp, different executable content. Simulate a replacement after
        // consent was granted, then exercise the actual export loader on the stale approval.
        let mut bytes = std::fs::read(path).unwrap();
        bytes[0] ^= 0x7f; // change the ELF signature, this binary must never be attempted
                          // Replace the file atomically, not the contents of an inode that the platform's ELF
                          // loader may still have mapped after scanning it.
        let replacement = dir.path().join("replacement-fixture.tmp");
        std::fs::write(&replacement, bytes).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&replacement)
            .unwrap()
            .set_times(std::fs::FileTimes::new().set_modified(original.modified().unwrap()))
            .unwrap();
        std::fs::rename(replacement, path).unwrap();
        let changed = std::fs::metadata(path).unwrap();
        assert_eq!(changed.len(), original.len());
        assert_eq!(changed.modified().unwrap(), original.modified().unwrap());
        assert!(!crate::vst3_track_ui::is_approved(&reference));
        let mut p = Project::empty();
        p.tracks.clear();
        vst3_export_track(&mut p, "Replaced library", reference, 61, 0.25);
        let output = dir.path().join("output");
        std::fs::create_dir(&output).unwrap();
        let running =
            Bounce::start_all_tracks(OFFLINE_RATE, &p, output.clone(), Finishing::default())
                .unwrap();
        let error = finish_fixture_export(running, &mut p).err().unwrap();
        assert!(
            error.contains("Replaced library") && error.contains("failed to load"),
            "{error}"
        );
        assert_eq!(std::fs::read_dir(output).unwrap().count(), 0);
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    #[test]
    fn cancel_during_approved_vst3_render_preserves_project_and_publishes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let Some(reference) = vst3_export_fixture(dir.path()) else {
            return;
        };
        let _approval = crate::vst3_track_ui::approve_bounce_fixture_for_test(&reference);
        let mut p = Project::empty();
        p.tracks.clear();
        let index = vst3_export_track(&mut p, "Long stem", reference.clone(), 61, 100.0);
        let output = dir.path().join("output");
        std::fs::create_dir(&output).unwrap();
        let mut running =
            Bounce::start_all_tracks(OFFLINE_RATE, &p, output.clone(), Finishing::default())
                .unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        while running.progress(&p) == 0.0 {
            assert!(
                running.advance(&p),
                "approved VST3 worker must start rendering"
            );
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(1));
        }
        running.cancel(&mut p);
        assert!(finish_fixture_export(running, &mut p).unwrap().is_none());
        assert_eq!(std::fs::read_dir(&output).unwrap().count(), 0);
        assert_eq!(p.tracks[index].vst3_instrument, Some(reference));
        assert!(!p.playing);
    }

    #[test]
    fn batch_with_an_unavailable_requested_vst3_instrument_refuses_to_publish() {
        let mut p = one_note_project();
        p.tracks[0].vst3_instrument = Some(crate::model::Vst3InstrumentUse {
            format: "vst3".into(),
            path: "/nowhere/prowave-export-unavailable.vst3".into(),
            class_id: "00000000000000000000000000000001".into(),
            name: "Unavailable instrument".into(),
            state_hex: String::new(),
            parameters: Vec::new(),
            parameter_info: Vec::new(),
        });
        let dir = tempfile::tempdir().unwrap();
        let mut running = Bounce::start_all_tracks(
            OFFLINE_RATE,
            &p,
            dir.path().to_path_buf(),
            Finishing::default(),
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        while running.advance(&p) {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        let error = running
            .finish(None, &mut p, true)
            .err()
            .expect("VST3i failure is explicit");
        assert!(
            error.contains("VST3 instrument") && error.contains("Unavailable instrument"),
            "{error}"
        );
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            0,
            "no native fallback WAVs published"
        );
    }

    #[test]
    fn cancelled_batch_does_not_publish_partial_files() {
        let project = one_note_project();
        let dir = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(true);
        let progress = AtomicU64::new(0);
        let mut copy = project.clone();
        let plugins = crate::hosted_plugins::OfflinePlugins::capture(&mut copy);
        assert!(batch_render(
            copy,
            &plugins,
            &[0],
            OFFLINE_RATE,
            48_000,
            dir.path(),
            Finishing::default(),
            &progress,
            &cancel
        )
        .unwrap()
        .is_none());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        let stage = tempfile::tempdir().unwrap();
        std::fs::write(stage.path().join("already-rendered.wav"), b"stage").unwrap();
        assert!(publish_folder(
            stage.path(),
            dir.path(),
            "Song",
            &["already-rendered.wav".into()],
            &cancel
        )
        .unwrap()
        .is_none());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn an_offline_bounce_writes_its_span_and_leaves_the_project_alone() {
        let mut p = one_note_project();
        p.position_beats = 0.5;
        p.cycle = true;
        p.metronome = true;
        let before = (p.playing, p.position_beats, p.cycle, p.metronome);
        let dir =
            std::env::temp_dir().join(format!("prowave-offline-bounce-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder for the test");
        let path = dir.join("bounce.wav");

        let mut running = Bounce::start(None, &mut p, 0.0, 2.0, path.clone()).expect("it starts");
        assert!(!running.is_realtime(), "offline by default");
        assert_eq!(
            (p.playing, p.position_beats, p.cycle, p.metronome),
            before,
            "the transport is not touched"
        );
        let mut polls = 0u32;
        while running.advance(&p) {
            polls += 1;
            assert!(polls < 10_000, "the bounce ends");
            std::thread::sleep(Duration::from_millis(2));
        }
        let done = running
            .finish(None, &mut p, true)
            .expect("it finishes")
            .expect("it was not cancelled");
        assert_eq!(done.path, path);
        assert!(done.placeable, "the whole project is what was bounced");
        let frames = frames_between(&p, 0.0, 2.0, OFFLINE_RATE);
        let len = std::fs::metadata(&path).expect("the file exists").len();
        assert_eq!(
            len,
            44 + frames * 8,
            "a 32-bit float stereo WAV of the span"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn offline_project_bounce_honors_pcm_depth_and_dither_menu_options() {
        let mut p = one_note_project();
        let dir = tempfile::tempdir().expect("folder");
        let path = dir.path().join("pcm.wav");
        let mut running = Bounce::start(None, &mut p, 0.0, 2.0, path.clone()).expect("starts");
        running.set_finishing(Finishing {
            wav_depth: WavDepth::Pcm16,
            dither: true,
            ..Finishing::default()
        });
        let mut polls = 0;
        while running.advance(&p) {
            polls += 1;
            assert!(polls < 10_000);
            std::thread::sleep(Duration::from_millis(2));
        }
        let done = running
            .finish(None, &mut p, true)
            .expect("finish")
            .expect("written");
        assert_eq!(done.path, path);
        let bytes = std::fs::read(path).expect("file");
        assert_eq!(&bytes[20..24], &[1, 0, 2, 0]);
        assert_eq!(&bytes[34..36], &[16, 0]);
        let frames = frames_between(&p, 0.0, 2.0, OFFLINE_RATE);
        assert_eq!(bytes.len() as u64, 44 + frames * 4);
    }

    #[test]
    fn an_offline_track_bounce_solos_nothing_in_the_project() {
        let mut p = one_note_project();
        p.add_track(TrackKind::Instrument);
        p.tracks[1].solo = true;
        let dir = std::env::temp_dir().join(format!("prowave-offline-solo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder for the test");
        let running =
            Bounce::start_track(None, &mut p, 0, 0.0, 2.0, dir.join("solo.wav")).expect("starts");
        let solos: Vec<bool> = p.tracks.iter().map(|t| t.solo).collect();
        assert_eq!(solos, [false, true], "the track is soloed only in the copy");
        drop(running);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// How much faster than real time an offline bounce of the demo song renders. Run with
    /// `cargo test --release -p prowave-app offline_speed -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn offline_speed() {
        let p = Project::demo();
        let end = p
            .tracks
            .iter()
            .flat_map(|t| t.regions.iter())
            .map(|r| p.region_end_beats(r))
            .fold(0.0, f64::max);
        let secs = p.tempo_map().seconds_at(end);
        let started = Instant::now();
        let frames = render_of(&p, end);
        let took = started.elapsed().as_secs_f64();
        println!(
            "offline: {secs:.1} s of song in {took:.2} s = {:.1}x real time ({} frames)",
            secs / took,
            frames.len() / 2
        );
    }
}

#[cfg(test)]
mod finishing_tests {
    use super::*;

    #[test]
    fn loudness_normalization_writes_target_and_preserves_peak_headroom() {
        let dir = tempfile::tempdir().expect("folder");
        let path = dir.path().join("loudness.wav");
        let rate = 48_000;
        let samples: Vec<f32> = (0..rate * 2)
            .flat_map(|i| {
                let x = (i as f32 * std::f32::consts::TAU * 997.0 / rate as f32).sin() * 0.03;
                [x, x]
            })
            .collect();
        write_bounce(
            &path,
            samples,
            rate,
            Finishing {
                normalize_loudness: true,
                ..Finishing::default()
            },
        )
        .expect("write");
        let decoded = prowave_engine::AudioFile::open(path)
            .expect("WAV")
            .read_stereo()
            .expect("decode");
        let mut meter = prowave_engine::tidegauge::Tidegauge::new(rate);
        for frame in decoded.as_chunks::<2>().0 {
            meter.push(frame[0], frame[1]);
        }
        let reading = meter.reading();
        assert!(
            (reading.integrated.expect("loudness") + 14.0).abs() < 0.3,
            "{reading:?}"
        );
        assert!(reading.true_peak <= CEILING_DB + 0.1);
    }

    #[test]
    fn loudness_normalization_does_not_amplify_silence_or_clip_transients() {
        let mut silence = vec![0.0; 48_000 * 2];
        silence[0] = f32::NAN;
        normalize_loudness(&mut silence, 48_000);
        assert!(silence.iter().all(|&x| x == 0.0));
        let mut dynamic = vec![0.01; 48_000 * 2];
        for (i, frame) in dynamic.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let x = 0.025 * (i as f32 * 0.13).sin();
            frame.copy_from_slice(&[x, x]);
        }
        dynamic[24_000] = 0.95;
        normalize_loudness(&mut dynamic, 48_000);
        assert!(dynamic
            .iter()
            .all(|x| x.is_finite() && x.abs() <= 10f32.powf(CEILING_DB / 20.0) + 1e-5));
    }

    #[test]
    fn peak_normalization_preserves_stereo_balance_and_silence() {
        let mut samples = [0.1, -0.2, 0.05, 0.0];
        normalize_peak(&mut samples);
        let target = 10f32.powf(CEILING_DB / 20.0);
        assert!((samples[1].abs() - target).abs() < 1e-6);
        assert!((samples[0].abs() / samples[1].abs() - 0.5).abs() < 1e-6);
        assert_eq!(samples[3], 0.0);
        let mut silent = [0.0, f32::NAN, f32::INFINITY, 0.0];
        normalize_peak(&mut silent);
        assert_eq!(silent, [0.0; 4]);
    }

    #[test]
    fn normalized_bounce_writes_the_requested_sample_peak() {
        let dir = tempfile::tempdir().expect("a temporary folder");
        let path = dir.path().join("Normalized.wav");
        write_bounce(
            &path,
            vec![0.1, -0.2, 0.05, 0.0],
            48000,
            Finishing {
                normalize: true,
                ..Finishing::default()
            },
        )
        .expect("written");
        let bytes = std::fs::read(path).expect("read");
        let peak = bytes[44..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b).abs())
            .fold(0.0f32, f32::max);
        assert!((peak - 10f32.powf(CEILING_DB / 20.0)).abs() < 1e-6);
    }

    #[test]
    fn dither_ignores_float_and_writes_real_integer_wav_and_flac() {
        let dir = tempfile::tempdir().expect("folder");
        let samples = vec![0.0; 8192 * 2];
        let normal = dir.path().join("float.wav");
        let float_on = dir.path().join("float-on.wav");
        write_bounce(&normal, samples.clone(), 48000, Finishing::default()).expect("float");
        write_bounce(
            &float_on,
            samples.clone(),
            48000,
            Finishing {
                dither: true,
                ..Finishing::default()
            },
        )
        .expect("float");
        assert_eq!(
            std::fs::read(normal).expect("read"),
            std::fs::read(float_on).expect("read")
        );
        for (depth, bits) in [(WavDepth::Pcm16, 16u16), (WavDepth::Pcm24, 24u16)] {
            let path = dir.path().join(format!("pcm-{bits}.wav"));
            let on = Finishing {
                wav_depth: depth,
                dither: true,
                ..Finishing::default()
            };
            write_bounce(&path, samples.clone(), 48000, on).expect("PCM");
            let bytes = std::fs::read(&path).expect("read");
            assert_eq!(&bytes[20..24], &[1, 0, 2, 0]);
            assert_eq!(&bytes[34..36], &bits.to_le_bytes());
            assert!(bytes[44..].iter().any(|b| *b != 0));
            let file = prowave_engine::AudioFile::open(&path).expect("decoded");
            assert_eq!(file.frames, 8192);
            let audio = file.read_stereo().expect("read");
            let lsb = 2.0f32.powi(1 - i32::from(bits));
            assert!(audio.iter().all(|v| v.abs() <= lsb * 1.01));
            assert!(
                audio
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .filter(|f| f[0] != f[1])
                    .count()
                    > 1000
            );
            let repeat = dir.path().join(format!("repeat-{bits}.wav"));
            write_bounce(&repeat, samples.clone(), 48000, on).expect("PCM");
            assert_eq!(bytes, std::fs::read(repeat).expect("read"));
        }
        let path = dir.path().join("silence.flac");
        write_bounce(
            &path,
            samples,
            48000,
            Finishing {
                dither: true,
                ..Finishing::default()
            },
        )
        .expect("FLAC");
        let audio = prowave_engine::AudioFile::open(path)
            .expect("FLAC")
            .read_stereo()
            .expect("decode");
        assert!(audio.iter().any(|v| *v != 0.0));
        assert!(audio.iter().all(|v| v.abs() <= 1.01 / 8388608.0));
    }

    #[test]
    fn pcm_split_matches_interleaved_dither_after_normalize_and_limit() {
        let dir = tempfile::tempdir().expect("folder");
        let samples: Vec<f32> = (0..4000)
            .flat_map(|i| {
                let x = (i as f32 * 0.05).sin();
                [x * 0.6, x * 0.6]
            })
            .collect();
        let path = dir.path().join("interleaved.wav");
        let opts = Finishing {
            normalize: true,
            limit: true,
            wav_depth: WavDepth::Pcm24,
            dither: true,
            ..Finishing::default()
        };
        write_bounce(&path, samples.clone(), 48000, opts).expect("stereo");
        let split = dir.path().join("split.wav");
        write_bounce(
            &split,
            samples,
            48000,
            Finishing {
                split: true,
                ..opts
            },
        )
        .expect("split");
        let stereo = std::fs::read(&path).expect("stereo");
        let [left, right] = split_paths(&split);
        let mono = [
            std::fs::read(left).expect("left"),
            std::fs::read(right).expect("right"),
        ];
        for (c, file) in mono.iter().enumerate() {
            assert_eq!(&file[20..24], &[1, 0, 1, 0]);
            assert_eq!(file.len(), 44 + 4000 * 3);
            for (i, sample) in file[44..].as_chunks::<3>().0.iter().enumerate() {
                assert_eq!(sample, &stereo[44 + i * 6 + c * 3..47 + i * 6 + c * 3]);
            }
        }
        assert_ne!(&mono[0][44..], &mono[1][44..], "independent noise");
        let decoded = prowave_engine::AudioFile::open(path)
            .expect("WAV")
            .read_stereo()
            .expect("decode");
        let peak = decoded.into_iter().map(f32::abs).fold(0.0, f32::max);
        assert!(peak <= 10f32.powf(CEILING_DB / 20.0) + 2.0 / 8388608.0);
    }

    #[test]
    fn finishing_only_quantizes_explicit_exports_not_regions_in_place() {
        let opts = Finishing {
            wav_depth: WavDepth::Pcm16,
            dither: true,
            limit: true,
            normalize: true,
            normalize_loudness: true,
            split: true,
        };
        let track = Target::Track {
            index: 0,
            name: "track".into(),
            regions: vec![],
        };
        let region = Target::Regions {
            track: 0,
            track_name: "track".into(),
            regions: vec![],
        };
        assert_eq!(opts.for_target(&Target::Project), opts);
        assert_eq!(
            opts.for_target(&track),
            Finishing {
                wav_depth: WavDepth::Pcm16,
                dither: true,
                ..Finishing::default()
            }
        );
        assert_eq!(opts.for_target(&region), Finishing::default());
    }

    #[test]
    fn a_split_bounce_writes_each_channel_to_its_own_file_under_the_ceiling() {
        let dir = tempfile::tempdir().expect("a temporary folder");
        let path = dir.path().join("Song.wav");
        let samples: Vec<f32> = (0..4_000)
            .flat_map(|i| {
                let x = (i as f32 * 0.05).sin();
                [1.5 * x, 0.25 * x]
            })
            .collect();
        let finishing = Finishing {
            limit: true,
            split: true,
            ..Finishing::default()
        };
        let named = write_bounce(&path, samples, 48_000, finishing).expect("written");
        let [left, right] = split_paths(&path);
        assert_eq!(named, left);
        assert!(!path.exists(), "only the two files");
        for file in [left, right] {
            let bytes = std::fs::read(file).expect("read");
            assert_eq!(bytes.len(), 44 + 4_000 * 4, "mono, the same length");
            let peak = bytes[44..]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| f32::from_le_bytes(*c).abs())
                .fold(0.0f32, f32::max);
            assert!(peak <= 10f32.powf(CEILING_DB / 20.0) + 1e-3, "{peak}");
        }
    }
}

/// The built-in C++ effects (`prowave-amps`) on a track, heard through a whole offline render.
#[cfg(test)]
mod built_in_effect_tests {
    use super::tests::{note, project_with, region, render_of};
    use crate::hosted_plugins::{self, Format};
    use crate::model::{Insert, Project};

    fn effect(id: &str) -> u32 {
        let info = prowave_plugin_host::bundled_effects()
            .into_iter()
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("{id}"));
        assert_eq!(info.format, Format::Bundled);
        hosted_plugins::add(&info, None)
    }

    fn song(insert: Option<u32>) -> Project {
        let mut p = project_with(vec![region("Lead", 1.0, vec![note(55)])]);
        if let Some(plugin) = insert {
            p.tracks[0].inserts.clear();
            p.tracks[0].inserts.push(Insert::new_hosted(plugin));
        }
        p
    }

    /// The difference between two renders, against the level of the first.
    fn changed(a: &[f32], b: &[f32]) -> f32 {
        let power = |x: f32| x * x;
        let level: f32 = a.iter().copied().map(power).sum();
        let diff: f32 = a.iter().zip(b).map(|(a, b)| power(a - b)).sum();
        diff / level.max(1e-12)
    }

    #[test]
    fn a_preamp_a_cabinet_and_a_nam_model_change_what_a_bounce_sounds_like() {
        let mut dry = song(None);
        dry.tracks[0].inserts.clear();
        let dry = render_of(&dry, 2.0);
        assert!(dry.iter().any(|x| x.abs() > 0.01), "the synth is heard");

        let nam = effect(prowave_plugin_host::NAM_ID);
        for (name, plugin) in [
            ("preamp", effect("gx:gxamp")),
            ("cabinet", effect("gx:cabinet")),
            ("delay", effect("gx:delay")),
            ("nam", nam),
        ] {
            if name == "nam" {
                let model = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../prowave-amps/tests/models/wavenet.nam");
                // Loaded once so that there is an instance to hand the file to.
                let _ = hosted_plugins::fx(plugin, false, 48_000.0);
                assert!(hosted_plugins::load_nam_model(plugin, &model));
                assert_eq!(hosted_plugins::nam_model(plugin), Some(model));
            }
            let wet = render_of(&song(Some(plugin)), 2.0);
            assert!(wet.iter().all(|x| x.is_finite()), "{name}");
            let loudest = wet.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            let change = changed(&dry, &wet);
            println!("{name}: peak {loudest:.3}, change {change:.3}");
            assert!(loudest > 1e-3, "{name} is silent");
            assert!(change > 0.01, "{name} changes nothing");
        }

        // A project reopened: the same model again from the saved state.
        let state = hosted_plugins::state(nam).expect("a state to save");
        let info = hosted_plugins::info(nam).expect("known");
        let again = hosted_plugins::add(&info, Some(state));
        let first = render_of(&song(Some(nam)), 2.0);
        let second = render_of(&song(Some(again)), 2.0);
        assert_eq!(
            hosted_plugins::nam_model(again),
            hosted_plugins::nam_model(nam)
        );
        assert!(
            changed(&first, &second) < 1e-3,
            "{}",
            changed(&first, &second)
        );
    }
}

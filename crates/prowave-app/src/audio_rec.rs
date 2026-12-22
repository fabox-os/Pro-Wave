//! Audio recording, as in Logic: while Record and Play are both on, every armed audio track
//! (R button) records its input into a new region; with none armed, the selected audio track
//! does. The region is red and grows with the song position, and takes the track's colour and
//! the waveform when the recording stops.
//!
//! The input is open only while a track wants it, so the microphone is not held for nothing.
//! The recordings are files in this session's media folder; saving the project copies them
//! into it.

use crate::i18n::{tr, trf};
use crate::model::{Project, Region, RegionParams, TrackKind};
use prowave_engine::{input_devices, AudioFile, Capture, InputInfo, InputSource};
use std::path::PathBuf;

/// How much of a level meter's value is left at the next frame.
const METER_FALL: f32 = 0.85;

/// How long an input that was just opened may stay silent (no callbacks at all, not quiet
/// sound) before it is given up on: a driver that never starts, the wrong device, or a
/// microphone the system has not allowed yet.
const STALL_AFTER: std::time::Duration = std::time::Duration::from_secs(2);

/// How many silent inputs are tried (the chosen one, then the system's default) before the
/// recorder says the system sends no audio.
const MAX_STALLS: u8 = 2;

/// What to do about an open input.
#[derive(Debug, PartialEq, Eq)]
enum Stall {
    /// It delivers, or it has not had the time yet.
    Fine,
    /// It delivered nothing: open the system's default input (or the same one again).
    Reopen,
    /// Tried enough: report it.
    GiveUp,
}

fn stall_action(frames_received: u64, open_for: std::time::Duration, stalls: u8) -> Stall {
    if frames_received > 0 || open_for < STALL_AFTER {
        Stall::Fine
    } else if stalls + 1 >= MAX_STALLS {
        Stall::GiveUp
    } else {
        Stall::Reopen
    }
}

/// The audio input device of this computer that Pro Wave records from (Logic: Settings >
/// Audio > Input Device). It belongs to the computer, not to a project. `default()` never
/// touches the disk (used by tests); [`InputChoice::load`] is the real, remembered one.
#[derive(Default)]
pub struct InputChoice {
    /// The list as of the last [`InputChoice::refresh`].
    pub devices: Vec<InputInfo>,
    /// The chosen device's id; `None` is the system's default input.
    pub device: Option<String>,
    changed: bool,
    file: Option<PathBuf>,
}

impl InputChoice {
    pub fn load() -> Self {
        let file = crate::recent_files::config_dir().map(|d| d.join("audio-input"));
        let device = file
            .as_deref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|text| text.trim().to_string())
            .filter(|id| !id.is_empty());
        Self {
            device,
            file,
            ..Self::default()
        }
    }

    /// Asks the system for the inputs (this can take a moment, so not on every frame).
    pub fn refresh(&mut self) {
        self.devices = input_devices();
    }

    /// Records from `device` from now on, and remembers it. Best effort: a choice that cannot
    /// be saved is not worth interrupting the user for.
    pub fn pick(&mut self, device: Option<String>) {
        if device == self.device {
            return;
        }
        self.device = device;
        self.changed = true;
        let Some(file) = &self.file else { return };
        let result = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(file, self.device.as_deref().unwrap_or_default()));
        if let Err(e) = result {
            tracing::warn!("could not save the audio input: {e}");
        }
    }

    /// How many inputs the chosen device has, for the track's Input menu.
    pub fn channels(&self) -> u16 {
        let chosen = self.devices.iter().find(|d| match &self.device {
            Some(id) => d.id == *id,
            None => d.is_default,
        });
        chosen
            .or(self.devices.first())
            .map_or(2, |d| d.channels)
            .min(prowave_engine::MAX_INPUT_CHANNELS as u16)
    }
}

/// The name of an input in the channel strip's Input slot. No Input has no name (the slot is
/// empty), and a bus is named as the send menus name one.
pub fn input_label(source: InputSource) -> String {
    match source {
        InputSource::Mono(c) => trf("Input {}", &[&(c + 1)]),
        InputSource::Stereo(c) => trf("Input {}", &[&format!("{}-{}", c + 1, c + 2)]),
        InputSource::None => String::new(),
        InputSource::Bus(bus) => trf("Bus {}", &[&bus]),
    }
}

/// What [`AudioRecorder::update`] did, for the app to react to.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    /// Recording ended: the last region that was kept, if any, and a warning, if any.
    Finished(Option<(usize, usize)>, Option<String>),
    /// The input cannot be used or the recording cannot start.
    Failed(String),
}

/// One track's recording in progress.
struct Take {
    track: usize,
    region: usize,
    id: u32,
    start: f64,
    path: PathBuf,
    /// The cycle's beats when it was on and the recording began before its end: each pass
    /// is then a take.
    cycle: Option<(f64, f64)>,
    /// Autopunch: only what is between these beats is kept, in place of what was there.
    punch: Option<(f64, f64)>,
}

/// The recording in progress, and the open input.
#[derive(Default)]
pub struct AudioRecorder {
    capture: Option<Capture>,
    /// When the open input was opened, to see whether it ever delivers audio.
    opened_at: Option<std::time::Instant>,
    /// Inputs that opened but delivered nothing since the user last changed something.
    stalls: u8,
    /// Opening the input failed: not tried again until something changes.
    failed: bool,
    takes: Vec<Take>,
    /// Numbers the files of this session.
    count: u32,
    /// The channels the open input was asked for.
    asked: u16,
    /// Level of each input channel, for the meters.
    levels: Vec<f32>,
    fresh: Vec<f32>,
    /// Whether the count-in has started in this session (to distinguish before/after).
    count_in: crate::count_in::CountIn,
}

/// The audio tracks that record: the armed ones, or else the selected one. A track whose input
/// is not a device channel (No Input, or a bus) has nothing to record and is left out.
pub fn targets(p: &Project) -> Vec<usize> {
    let armed: Vec<usize> = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == TrackKind::Audio && t.rec && t.input.is_device())
        .map(|(i, _)| i)
        .collect();
    if !armed.is_empty() {
        return armed;
    }
    let selected = p.tracks.get(p.selected_track);
    if selected.is_some_and(|t| t.kind == TrackKind::Audio && t.input.is_device()) {
        vec![p.selected_track]
    } else {
        Vec::new()
    }
}

/// The device channels the tracks' inputs reach up to.
fn channels_needed(p: &Project) -> u16 {
    p.tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Audio)
        .map(|t| t.input.needs())
        .max()
        .unwrap_or(0)
}

/// Whether Record means audio now, so that the MIDI recorder leaves it alone.
pub fn takes_over(p: &Project) -> bool {
    p.recording && !targets(p).is_empty()
}

/// Whether a track needs the device's input open now. A bus input is heard from the mix, so
/// it does not hold the device.
fn needs_input(p: &Project) -> bool {
    takes_over(p)
        || p.tracks
            .iter()
            .any(|t| t.kind == TrackKind::Audio && (t.rec || t.monitor) && t.input.is_device())
}

/// The file for a recording on track `name`.
fn file_name(name: &str, count: u32) -> String {
    let clean: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .take(40)
        .collect();
    let clean = clean.trim();
    let clean = if clean.is_empty() { "Audio" } else { clean };
    format!("{clean}-{count}.wav")
}

/// Whether region `r` of track `t` is one being recorded (its name starts with `*`, as for
/// MIDI recording). If not, the track or the region was deleted or moved.
fn is_open(p: &Project, t: usize, r: usize) -> bool {
    p.tracks
        .get(t)
        .and_then(|t| t.regions.get(r))
        .is_some_and(|region| region.name.starts_with('*'))
}

/// Turns the red region into the finished audio region: its length is the file's.
fn apply_take(
    p: &mut Project,
    t: usize,
    r: usize,
    start: f64,
    file: AudioFile,
    latency_frames: u64,
    ctx: &egui::Context,
) {
    // The take sounds late by the delay of the output and the input, so the region starts that
    // far into the file.
    let skip = latency_skip(&file, latency_frames);
    let kept = (file.frames - skip) as f64 / f64::from(file.sample_rate.max(1));
    let end = p.tempo_map().advance(start, kept);
    let len_bars = (p.beats_to_bar(end) - p.beats_to_bar(start)) as f32;
    let name = p.tracks[t].name.clone();
    let region = &mut p.tracks[t].regions[r];
    region.name = name;
    region.len_bars = len_bars;
    let mut audio = crate::import::audio_region(file, ctx);
    audio.start_frame = skip;
    region.audio = Some(audio);
    p.song_rev += 1;
}

/// Turns a recording made over more than one pass of the cycle into a take folder covering
/// the cycle (with Autopunch, the punched part of it), one take per pass; the region plays the
/// last. `false` when the cycle never came round (the region is left for [`apply_take`]).
fn cycle_takes(
    p: &mut Project,
    take: &Take,
    file: &AudioFile,
    latency_frames: u64,
) -> Result<bool, String> {
    let Some((from, to)) = take.cycle else {
        return Ok(false);
    };
    let (start, end) = match take.punch {
        Some((a, b)) if b.min(to) > a.max(from) => (a.max(from), b.min(to)),
        _ => (from, to),
    };
    let tempo = p.tempo_map();
    let secs = |beat: f64| tempo.seconds_at(beat);
    let times = crate::audio_takes::Times {
        from_cycle_start: secs(take.start) - secs(from),
        first_pass: secs(to) - secs(take.start),
        cycle: secs(to) - secs(from),
        window: (secs(start) - secs(from), secs(end) - secs(from)),
    };
    let skip = latency_skip(file, latency_frames);
    let dir = take.path.parent().unwrap_or(std::path::Path::new("."));
    let name = p.tracks[take.track].name.clone();
    let stem = take
        .path
        .file_stem()
        .map_or_else(|| name.clone(), |s| s.to_string_lossy().into_owned());
    let Some(files) = crate::audio_takes::split_passes(file, skip, times, dir, &stem)? else {
        return Ok(false);
    };
    if files.is_empty() {
        return Ok(false);
    }
    let start_bar = p.beats_to_bar(start) as f32;
    let len_bars = p.beats_to_bar(end) as f32 - start_bar;
    let region = &mut p.tracks[take.track].regions[take.region];
    region.name = name;
    region.start_bar = start_bar + 1.0;
    region.len_bars = len_bars;
    let mut folder = crate::audio_takes::folder(files, (end - start) as f32);
    region.audio = folder.takes.last().and_then(|t| t.audio.clone());
    // One pass reached the punch range: an ordinary region.
    if folder.takes.len() > 1 {
        folder.open = false;
        region.folder = Some(folder);
    }
    p.song_rev += 1;
    Ok(true)
}

/// The frames at the start of a recording that are the devices' delay. None are skipped when
/// the delay is longer than half the file: a short take, or a wrong delay, then costs some
/// alignment instead of the whole recording.
fn latency_skip(file: &AudioFile, latency_frames: u64) -> u64 {
    if file.frames > latency_frames * 2 {
        latency_frames
    } else {
        0
    }
}

/// Autopunch without a cycle: the region keeps what was recorded between punch in and out.
/// `false` when the recording stopped before punch in (nothing is left of it).
fn apply_punch(
    p: &mut Project,
    take: &Take,
    file: AudioFile,
    latency_frames: u64,
    (punch_in, punch_out): (f64, f64),
    ctx: &egui::Context,
) -> bool {
    let tempo = p.tempo_map();
    let rate = f64::from(file.sample_rate.max(1));
    let skip = latency_skip(&file, latency_frames);
    let from = punch_in.max(take.start);
    let lead = ((tempo.seconds_at(from) - tempo.seconds_at(take.start)).max(0.0) * rate).round();
    let first = skip + lead as u64;
    let recorded = file.frames.saturating_sub(first);
    let span = ((tempo.seconds_at(punch_out) - tempo.seconds_at(from)).max(0.0) * rate).round();
    let len = recorded.min(span as u64);
    if len == 0 {
        return false;
    }
    let end = tempo.advance(from, len as f64 / rate);
    let start_bar = p.beats_to_bar(from) as f32;
    let len_bars = p.beats_to_bar(end) as f32 - start_bar;
    let name = p.tracks[take.track].name.clone();
    let region = &mut p.tracks[take.track].regions[take.region];
    region.name = name;
    region.start_bar = start_bar + 1.0;
    region.len_bars = len_bars;
    let mut audio = crate::import::audio_region(file, ctx);
    audio.start_frame = first;
    audio.len_frames = Some(len);
    region.audio = Some(audio);
    p.song_rev += 1;
    true
}

impl AudioRecorder {
    pub fn active(&self) -> bool {
        !self.takes.is_empty()
    }

    /// Whether Record+Play is currently allowed to start or grow a take.
    fn wants_recording(&mut self, p: &Project) -> bool {
        let active = self.active();
        crate::count_in::wants_recording(p, &mut self.count_in, active)
    }

    /// The regions being recorded now (drawn red).
    pub fn regions(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.takes.iter().map(|t| (t.track, t.region))
    }

    /// While a track is armed or recording its meter shows its input, as in Logic.
    pub fn show_levels(&self, p: &Project, meters: &mut [(f32, f32)]) {
        if self.capture.is_none() {
            return;
        }
        let at = |c: u16| self.levels.get(usize::from(c)).copied().unwrap_or(0.0);
        for (i, t) in p.tracks.iter().enumerate() {
            let listens = t.rec || t.monitor || self.takes.iter().any(|k| k.track == i);
            if t.kind != TrackKind::Audio || !listens {
                continue;
            }
            if let Some(meter) = meters.get_mut(i) {
                *meter = match t.input {
                    InputSource::Mono(c) => (at(c), at(c)),
                    InputSource::Stereo(c) => (at(c), at(c + 1)),
                    // Nothing of the device to show: the meter keeps the track's own level.
                    InputSource::None | InputSource::Bus(_) => continue,
                };
            }
        }
    }

    /// The live input of a newly opened device, for the engine's monitoring.
    pub fn take_feed(&mut self) -> Option<Box<prowave_engine::InputFeed>> {
        self.capture.as_mut()?.take_monitor_feed()
    }

    /// The output engine was replaced: the open input's monitoring feed went to the old one, so
    /// the input is opened again and its feed goes to the new engine. Nothing is done while a
    /// take is being recorded.
    pub fn forget_input(&mut self) {
        if self.takes.is_empty() {
            self.capture = None;
            self.opened_at = None;
            self.failed = false;
            self.stalls = 0;
            self.levels.clear();
        }
    }

    /// Whether the input is open (the meters then need redrawing).
    pub fn listening(&self) -> bool {
        self.capture.is_some()
    }

    /// Call once per frame. `latency_us` is the delay of the output.
    pub fn update(
        &mut self,
        choice: &mut InputChoice,
        p: &mut Project,
        latency_us: u32,
        ctx: &egui::Context,
    ) -> Outcome {
        let changed = std::mem::take(&mut choice.changed);
        let wanted = needs_input(p);
        // A track now takes a channel past those the input was opened with.
        let needs = channels_needed(p);
        let more =
            needs > self.asked && self.capture.as_ref().is_some_and(|c| c.channels() < needs);
        if self.takes.is_empty() && (changed || !wanted || more) {
            self.capture = None;
            self.opened_at = None;
            self.failed = false;
            self.stalls = 0;
            self.levels.clear();
        }
        let mut error = None;
        if wanted && self.capture.is_none() && !self.failed {
            // After an input that delivered nothing, the system's default is tried.
            let device = if self.stalls > 0 {
                None
            } else {
                choice.device.as_deref()
            };
            self.asked = needs;
            match Capture::open_for(device, needs) {
                Ok(capture) => {
                    tracing::info!(
                        "audio input {} ({} channels at {} Hz)",
                        capture.device_name(),
                        capture.channels(),
                        capture.sample_rate()
                    );
                    self.capture = Some(capture);
                    self.opened_at = Some(std::time::Instant::now());
                }
                Err(e) => {
                    self.failed = true;
                    error = Some(trf("Cannot open the audio input: {}", &[&e]));
                }
            }
        }
        if self.takes.is_empty() {
            if let (Some(capture), Some(since)) = (&self.capture, self.opened_at) {
                match stall_action(capture.frames_received(), since.elapsed(), self.stalls) {
                    Stall::Fine => {}
                    Stall::Reopen => {
                        tracing::warn!(
                            "audio input {} delivered nothing in {} s; opening the default input",
                            capture.device_name(),
                            STALL_AFTER.as_secs()
                        );
                        self.stalls += 1;
                        self.capture = None;
                        self.opened_at = None;
                        self.levels.clear();
                    }
                    Stall::GiveUp => {
                        let name = capture.device_name().to_string();
                        self.failed = true;
                        self.capture = None;
                        self.opened_at = None;
                        self.levels.clear();
                        error = Some(trf(
                            "Cannot open the audio input: {}",
                            &[&format!(
                                "{name} sends no audio. Check the system's sound settings (the input device, its volume and the microphone permission)."
                            )],
                        ));
                    }
                }
            }
        }
        self.read_levels();
        let record = self.wants_recording(p);
        if self.takes.is_empty() {
            if self.failed && takes_over(p) {
                p.recording = false;
            } else if record && !targets(p).is_empty() {
                let outcome = self.start(p, latency_us);
                if outcome != Outcome::Nothing {
                    return outcome;
                }
            }
        } else if record {
            self.grow(p);
        } else {
            return self.finish(p, ctx);
        }
        error.map_or(Outcome::Nothing, Outcome::Failed)
    }

    fn read_levels(&mut self) {
        let Some(capture) = &self.capture else { return };
        capture.take_peaks(&mut self.fresh);
        self.levels.resize(self.fresh.len(), 0.0);
        for (level, peak) in self.levels.iter_mut().zip(&self.fresh) {
            *level = peak.max(*level * METER_FALL);
        }
    }

    fn start(&mut self, p: &mut Project, latency_us: u32) -> Outcome {
        let Some(capture) = self.capture.as_mut() else {
            p.recording = false;
            return Outcome::Failed(tr("Record: there is no audio input").into());
        };
        let dir = crate::project_io::recordings_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            p.recording = false;
            return Outcome::Failed(trf("Cannot record: {}", &[&e]));
        }
        let start = p.position_beats.max(0.0);
        let (start_bar, mut error) = (p.beats_to_bar(start) as f32 + 1.0, None);
        let cycle = (p.cycle && p.cycle_end > p.cycle_start && start < p.cycle_end)
            .then_some((p.cycle_start, p.cycle_end));
        let punch = crate::punch::range(p);
        for t in targets(p) {
            self.count += 1;
            let track = &mut p.tracks[t];
            let path = dir.join(file_name(&track.name, self.count));
            match capture.start(&path, track.input, latency_us) {
                Ok(id) => {
                    track.regions.push(Region {
                        name: format!("*{}", track.name),
                        start_bar,
                        len_bars: 0.01,
                        notes: Vec::new(),
                        controls: Vec::new(),
                        folder: None,
                        generated: None,
                        aria: None,
                        auto: Default::default(),
                        audio: None,
                        params: RegionParams::default(),
                    });
                    self.takes.push(Take {
                        track: t,
                        region: track.regions.len() - 1,
                        id,
                        start,
                        path,
                        cycle,
                        punch,
                    });
                }
                Err(e) => error = Some(trf("Cannot record: {}", &[&e])),
            }
        }
        if self.takes.is_empty() {
            p.recording = false;
        }
        error.map_or(Outcome::Nothing, Outcome::Failed)
    }

    fn grow(&mut self, p: &mut Project) {
        let takes = std::mem::take(&mut self.takes);
        for take in takes {
            if is_open(p, take.track, take.region) {
                let now = p.position_beats.max(take.start);
                let len = (p.beats_to_bar(now) - p.beats_to_bar(take.start)) as f32;
                let region = &mut p.tracks[take.track].regions[take.region];
                region.len_bars = region.len_bars.max(len);
                self.takes.push(take);
            } else if let Some(capture) = self.capture.as_mut() {
                // Its region is gone: nothing would play this file.
                let _ = capture.stop(take.id);
                let _ = std::fs::remove_file(&take.path);
            }
        }
    }

    fn finish(&mut self, p: &mut Project, ctx: &egui::Context) -> Outcome {
        p.recording = false;
        let (mut kept, mut warning) = (None, None);
        for take in std::mem::take(&mut self.takes) {
            let Some(capture) = self.capture.as_mut() else {
                break;
            };
            let done = capture.stop(take.id);
            let open = is_open(p, take.track, take.region);
            let file = match &done {
                Ok(d) if d.frames > 0 => AudioFile::open(&d.path).map_err(|e| e.to_string()),
                Ok(_) => {
                    // Name the input, and say whether it ever called back: that tells a
                    // device that is silent to the system from a recording that was too short.
                    let heard = self.capture.as_ref().map_or(0, Capture::frames_received);
                    let device = self.capture.as_ref().map_or("", Capture::device_name);
                    Err(format!(
                        "{} ({device}, {heard} frames)",
                        tr("no audio arrived from the input")
                    ))
                }
                Err(e) => Err(e.to_string()),
            };
            match (open, file) {
                (true, Ok(file)) => {
                    let latency = done.as_ref().map_or(0, |d| d.latency_frames);
                    let mut region = take.region;
                    let mut keep = true;
                    match cycle_takes(p, &take, &file, latency) {
                        // The takes have their own files now.
                        Ok(true) => {
                            let _ = std::fs::remove_file(&take.path);
                        }
                        other => {
                            if let Err(e) = other {
                                warning = Some(trf("Cannot record: {}", &[&e]));
                            }
                            match take.punch {
                                Some(punch) => {
                                    keep = apply_punch(p, &take, file, latency, punch, ctx);
                                }
                                None => {
                                    apply_take(
                                        p, take.track, region, take.start, file, latency, ctx,
                                    );
                                }
                            }
                        }
                    }
                    if keep {
                        if take.punch.is_some() {
                            region = crate::punch::replace(p, take.track, region);
                        }
                        kept = Some((take.track, region));
                    } else {
                        p.tracks[take.track].regions.remove(region);
                        let _ = std::fs::remove_file(&take.path);
                    }
                    if done.is_ok_and(|d| d.lost) {
                        warning = Some(tr("Part of the recording was lost").to_string());
                    }
                }
                (open, file) => {
                    if open {
                        p.tracks[take.track].regions.remove(take.region);
                    }
                    if let Err(e) = file {
                        warning = Some(trf("Cannot record: {}", &[&e]));
                    }
                    let _ = std::fs::remove_file(&take.path);
                }
            }
        }
        Outcome::Finished(kept, warning)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::Track;

    fn project(kinds: &[TrackKind]) -> Project {
        let mut p = Project::empty();
        p.tracks = kinds.iter().map(|k| Track::new("T", *k)).collect();
        p.selected_track = 0;
        p
    }

    #[test]
    fn armed_audio_tracks_record_and_else_the_selected_one() {
        let mut p = project(&[TrackKind::Audio, TrackKind::Instrument, TrackKind::Audio]);
        assert_eq!(targets(&p), vec![0], "nothing armed: the selected track");
        p.tracks[2].rec = true;
        p.tracks[1].rec = true;
        assert_eq!(targets(&p), vec![2], "armed tracks, audio only");
        p.tracks[0].rec = true;
        assert_eq!(targets(&p), vec![0, 2], "all at once");
    }

    #[test]
    fn midi_keeps_record_unless_an_audio_track_is_the_target() {
        let mut p = project(&[TrackKind::Instrument, TrackKind::Audio]);
        p.recording = true;
        assert!(!takes_over(&p), "an instrument is selected");
        p.selected_track = 1;
        assert!(takes_over(&p));
        p.recording = false;
        assert!(!takes_over(&p));
    }

    #[test]
    fn the_input_is_held_only_while_a_track_wants_it() {
        let mut p = project(&[TrackKind::Audio, TrackKind::Instrument]);
        assert!(!needs_input(&p));
        p.tracks[1].rec = true;
        assert!(!needs_input(&p), "an instrument needs no audio input");
        p.tracks[0].rec = true;
        assert!(needs_input(&p), "armed");
        p.tracks[0].rec = false;
        p.recording = true;
        assert!(needs_input(&p), "about to record the selected track");
        p.recording = false;
        p.tracks[0].monitor = true;
        assert!(needs_input(&p), "listening to the input");
    }

    #[test]
    fn the_input_is_asked_for_the_highest_channel_a_track_takes() {
        let mut p = project(&[TrackKind::Audio, TrackKind::Audio, TrackKind::Instrument]);
        assert_eq!(channels_needed(&p), 1);
        p.tracks[1].input = InputSource::Mono(6);
        assert_eq!(channels_needed(&p), 7);
        p.tracks[0].input = InputSource::Stereo(8);
        assert_eq!(channels_needed(&p), 10);
    }

    #[test]
    fn a_track_name_makes_a_safe_file_name() {
        assert_eq!(file_name("Lead Vox", 3), "Lead Vox-3.wav");
        assert_eq!(file_name("../../etc/passwd", 1), "etcpasswd-1.wav");
        assert_eq!(file_name("  ", 2), "Audio-2.wav");
        assert!(file_name(&"x".repeat(500), 1).len() < 60);
    }

    #[test]
    fn a_track_without_a_device_input_records_and_opens_nothing() {
        let mut p = project(&[TrackKind::Audio, TrackKind::Audio]);
        p.tracks[0].input = InputSource::None;
        p.tracks[1].input = InputSource::Bus(22);
        p.tracks[0].rec = true;
        p.tracks[1].monitor = true;
        assert!(targets(&p).is_empty(), "armed, but nothing to record");
        assert!(
            !needs_input(&p),
            "a bus is heard from the mix, not the device"
        );
        p.selected_track = 1;
        assert!(
            targets(&p).is_empty(),
            "the selected track has no input either"
        );
        assert!(!takes_over(&p));
        p.tracks[1].input = InputSource::Mono(1);
        p.tracks[0].input = InputSource::Mono(0);
        assert_eq!(
            targets(&p),
            vec![0],
            "the armed track, which has a device input now"
        );
        assert!(needs_input(&p));
    }

    #[test]
    fn input_names() {
        assert_eq!(input_label(InputSource::Mono(0)), "Input 1");
        assert_eq!(input_label(InputSource::Stereo(2)), "Input 3-4");
        assert_eq!(input_label(InputSource::None), "");
        assert_eq!(input_label(InputSource::Bus(22)), "Bus 22");
    }

    #[test]
    fn an_aborted_count_in_does_not_start_the_next_audio_recording_early() {
        let mut p = project(&[TrackKind::Audio]);
        p.count_in = true;
        let mut rec = AudioRecorder::default();

        // First attempt: the count-in starts, then the user stops before a take begins.
        p.recording = true;
        p.playing = true;
        p.counting_in = true;
        assert!(!rec.wants_recording(&p));

        p.playing = false;
        p.recording = false;
        assert!(!rec.wants_recording(&p));

        // The next attempt, in the frame before sync sends CountIn, must still wait.
        p.recording = true;
        p.playing = true;
        p.counting_in = false;
        assert!(
            !rec.wants_recording(&p),
            "a stale count-in must not start a take"
        );
        assert!(!rec.active());

        // It starts only when the new count-in has finished.
        p.counting_in = true;
        assert!(!rec.wants_recording(&p));
        p.counting_in = false;
        assert!(rec.wants_recording(&p));
    }

    #[test]
    fn the_channels_of_the_chosen_device_or_of_the_default() {
        let info = |id: &str, channels, is_default| InputInfo {
            id: id.into(),
            name: id.into(),
            channels,
            is_default,
        };
        let mut c = InputChoice {
            devices: vec![info("a", 2, true), info("b", 8, false)],
            ..InputChoice::default()
        };
        assert_eq!(c.channels(), 2);
        c.pick(Some("b".into()));
        assert_eq!(c.channels(), 8);
        c.pick(Some("gone".into()));
        assert_eq!(c.channels(), 2, "a device that left");
        assert_eq!(
            InputChoice::default().channels(),
            2,
            "before the first look"
        );
    }

    #[test]
    fn a_new_device_reopens_the_input_only_when_it_changed() {
        let mut c = InputChoice::default();
        c.pick(None);
        assert!(!c.changed, "the same choice");
        c.pick(Some("b".into()));
        assert!(c.changed);
    }

    #[test]
    fn a_finished_take_becomes_an_audio_region_of_the_files_length() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("take.wav");
        // 2 seconds at 120 BPM are 4 quarter notes: one bar of 4/4.
        prowave_engine::write_wav(&path, &vec![0.1; 48_000 * 2 * 2], 48_000).unwrap();
        let mut p = project(&[TrackKind::Audio]);
        p.tracks[0].name = "Vox".into();
        p.tempo = 120.0;
        p.tracks[0].regions.push(Region {
            name: "*Vox".into(),
            start_bar: 2.0,
            len_bars: 0.01,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            generated: None,
            aria: None,
            auto: Default::default(),
            audio: None,
            params: RegionParams::default(),
        });
        let rev = p.song_rev;
        assert!(is_open(&p, 0, 0));
        let file = AudioFile::open(&path).unwrap();
        apply_take(&mut p, 0, 0, 4.0, file, 0, &egui::Context::default());
        let region = &p.tracks[0].regions[0];
        assert_eq!(region.name, "Vox");
        assert!((region.len_bars - 1.0).abs() < 1e-3, "{}", region.len_bars);
        assert!(region.audio.is_some());
        assert!(!is_open(&p, 0, 0), "no longer being recorded");
        assert_eq!(p.song_rev, rev + 1, "the engine hears about it");
    }

    #[test]
    fn a_recording_over_the_cycle_becomes_a_take_folder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Vox-1.wav");
        // 120 BPM: a bar of 4/4 is 2 s. Two and a half passes of a one-bar cycle.
        prowave_engine::write_wav(&path, &vec![0.1; 48_000 * 5 * 2], 48_000).unwrap();
        let mut p = project(&[TrackKind::Audio]);
        p.tracks[0].name = "Vox".into();
        p.tempo = 120.0;
        p.tracks[0].regions.push(Region {
            name: "*Vox".into(),
            start_bar: 2.0,
            len_bars: 0.01,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            generated: None,
            aria: None,
            auto: Default::default(),
            audio: None,
            params: RegionParams::default(),
        });
        let take = Take {
            track: 0,
            region: 0,
            id: 0,
            start: 4.0,
            path: path.clone(),
            cycle: Some((4.0, 8.0)),
            punch: None,
        };
        let file = AudioFile::open(&path).unwrap();
        assert_eq!(cycle_takes(&mut p, &take, &file, 0), Ok(true));
        let region = &p.tracks[0].regions[0];
        assert_eq!((region.name.as_str(), region.start_bar), ("Vox", 2.0));
        assert!((region.len_bars - 1.0).abs() < 1e-4);
        let folder = region.folder.as_ref().unwrap();
        assert_eq!(folder.takes.len(), 3);
        let last = folder.takes[2].audio.as_ref().unwrap();
        assert_eq!(region.audio.as_ref(), Some(last), "the last pass plays");
        assert_eq!(last.file.frames, 96_000, "every take covers the cycle");

        // A comp of two takes is a new file, and the saved project brings the takes back.
        let region = &mut p.tracks[0].regions[0];
        region.folder.as_mut().unwrap().swipe(0, 0.0, 2.0);
        assert_eq!(crate::audio_takes::apply(&mut p, 0, 0), None);
        let comp = p.tracks[0].regions[0].audio.clone().unwrap();
        assert!(comp.file.path.ends_with("Comp.wav"));
        let saved = dir.path().join("Takes.prowave");
        let saved = crate::project_io::save_project(&p, &saved).unwrap();
        let loaded = crate::project_io::open_project(&saved, &egui::Context::default()).unwrap();
        let q = loaded.0;
        let region = &q.tracks[0].regions[0];
        let folder = region.folder.as_ref().unwrap();
        assert_eq!(folder.takes.len(), 3);
        assert!(folder.takes.iter().all(|t| t.audio.is_some()));
        assert_eq!(region.audio.as_ref().unwrap().file.frames, 96_000);
        assert!(!crate::region_edit::can_split_at_beat(&q, 0, 0, 6.0));
    }

    #[test]
    fn autopunch_keeps_what_was_recorded_between_the_punch_points() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Vox-1.wav");
        prowave_engine::write_wav(&path, &vec![0.1; 48_000 * 6 * 2], 48_000).unwrap();
        let mut p = project(&[TrackKind::Audio]);
        p.tempo = 120.0;
        p.tracks[0].regions.push(Region {
            name: "*Vox".into(),
            start_bar: 1.0,
            len_bars: 0.01,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            generated: None,
            aria: None,
            auto: Default::default(),
            audio: None,
            params: RegionParams::default(),
        });
        let mut take = Take {
            track: 0,
            region: 0,
            id: 0,
            start: 0.0,
            path: path.clone(),
            cycle: None,
            punch: Some((4.0, 8.0)),
        };
        // 100 ms of delay: the punch starts 2 s in and lasts 2 s.
        let file = AudioFile::open(&path).unwrap();
        let ctx = egui::Context::default();
        assert!(apply_punch(
            &mut p,
            &take,
            file.clone(),
            4_800,
            (4.0, 8.0),
            &ctx
        ));
        let region = &p.tracks[0].regions[0];
        assert_eq!((region.start_bar, region.len_bars), (2.0, 1.0));
        let audio = region.audio.as_ref().unwrap();
        assert_eq!(
            (audio.start_frame, audio.len_frames),
            (100_800, Some(96_000))
        );
        // Stopped before punch in: nothing is left.
        take.start = 0.0;
        assert!(!apply_punch(&mut p, &take, file, 0, (16.0, 20.0), &ctx));
    }

    /// A two second file with a delay of `latency` frames.
    fn take_with_latency(latency: u64) -> (Project, u64) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("take.wav");
        prowave_engine::write_wav(&path, &vec![0.1; 48_000 * 2 * 2], 48_000).unwrap();
        let mut p = project(&[TrackKind::Audio]);
        p.tempo = 120.0;
        p.tracks[0].regions.push(Region {
            name: "*T".into(),
            start_bar: 1.0,
            len_bars: 0.01,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            generated: None,
            aria: None,
            auto: Default::default(),
            audio: None,
            params: RegionParams::default(),
        });
        let file = AudioFile::open(&path).unwrap();
        let frames = file.frames;
        apply_take(&mut p, 0, 0, 0.0, file, latency, &egui::Context::default());
        (p, frames)
    }

    #[test]
    fn a_take_skips_the_delay_of_the_devices() {
        let (p, _) = take_with_latency(2_400); // 50 ms
        let audio = p.tracks[0].regions[0].audio.as_ref().unwrap();
        assert_eq!(audio.start_frame, 2_400);
    }

    #[test]
    fn a_delay_that_is_longer_than_the_take_does_not_empty_it() {
        // The whole take is 2 s; a delay of 1.5 s (wrong, but it was reported) would leave
        // 0.5 s, so nothing is skipped and the take is kept whole.
        let (p, frames) = take_with_latency(72_000);
        let region = &p.tracks[0].regions[0];
        assert_eq!(region.audio.as_ref().unwrap().start_frame, 0);
        assert_eq!(frames, 96_000);
        assert!(region.len_bars > 0.9, "{}", region.len_bars);
    }

    #[test]
    fn an_input_that_never_delivers_is_reopened_once_and_then_reported() {
        use std::time::Duration;
        let late = Duration::from_secs(3);
        assert_eq!(stall_action(0, Duration::from_millis(500), 0), Stall::Fine);
        assert_eq!(stall_action(480, late, 0), Stall::Fine, "it delivers");
        assert_eq!(stall_action(0, late, 0), Stall::Reopen);
        assert_eq!(stall_action(0, late, 1), Stall::GiveUp);
    }

    /// The same path as the running program, on real hardware: the output engine plays, the
    /// transport and the engine are synchronised every frame, the armed track records. Needs an
    /// audio input and output: `cargo test -p prowave-app records_with_the_engine_playing --
    /// --ignored --nocapture`.
    #[test]
    #[ignore = "needs an audio input and output device"]
    fn records_with_the_engine_playing() {
        let ctx = egui::Context::default();
        let mut p = project(&[TrackKind::Audio]);
        p.tracks[0].name = "Vox".into();
        p.tracks[0].rec = true;
        p.count_in = std::env::var("COUNT_IN").is_ok();
        let engine = prowave_engine::Engine::start_on(None, None).unwrap();
        let mut sync = crate::engine_sync::EngineSync::new(engine, &p);
        let (mut rec, mut choice) = (AudioRecorder::default(), InputChoice::default());
        let mut frame = |p: &mut Project, rec: &mut AudioRecorder, choice: &mut InputChoice| {
            sync.sync(p);
            let latency = sync.engine.state().output_latency_us;
            let out = rec.update(choice, p, latency, &ctx);
            if let Some(feed) = rec.take_feed() {
                sync.engine
                    .send(prowave_engine::Command::SetInput(Some(feed)));
            }
            std::thread::sleep(std::time::Duration::from_millis(16));
            (out, latency)
        };
        for _ in 0..10 {
            frame(&mut p, &mut rec, &mut choice);
        }
        p.recording = true;
        p.playing = true;
        let mut latency = 0;
        let frames = if p.count_in { 300 } else { 80 };
        for _ in 0..frames {
            let (out, l) = frame(&mut p, &mut rec, &mut choice);
            latency = l;
            assert_eq!(out, Outcome::Nothing);
        }
        println!(
            "output latency {latency} us, playing={} recording={} position={}",
            p.playing, p.recording, p.position_beats
        );
        assert!(p.playing && p.recording && rec.active(), "still recording");
        p.playing = false;
        let (out, _) = frame(&mut p, &mut rec, &mut choice);
        println!("outcome {out:?}");
        assert!(matches!(out, Outcome::Finished(Some(_), _)), "{out:?}");
        let audio = p.tracks[0].regions[0].audio.as_ref().unwrap();
        println!(
            "recorded {} frames, region starts {} frames in",
            audio.file.frames, audio.start_frame
        );
        assert!(audio.file.duration_secs() > 0.8);
    }

    #[test]
    fn a_region_that_was_deleted_is_not_written_to() {
        let p = project(&[TrackKind::Audio]);
        assert!(!is_open(&p, 0, 0));
        assert!(!is_open(&p, 5, 0));
    }

    #[test]
    fn armed_tracks_meter_their_input() {
        let mut p = project(&[TrackKind::Audio, TrackKind::Audio]);
        p.tracks[0].rec = true;
        p.tracks[0].input = InputSource::Stereo(0);
        let rec = AudioRecorder::default();
        let mut meters = vec![(0.5, 0.5), (0.5, 0.5)];
        rec.show_levels(&p, &mut meters);
        assert_eq!(meters, vec![(0.5, 0.5), (0.5, 0.5)], "the input is closed");
    }

    /// The whole path on real hardware: arm, record, stop, a region with the audio. Needs an
    /// input device, so it runs only on request:
    /// `cargo test -p prowave-app records_from_the_real_input -- --ignored --nocapture`
    #[test]
    #[ignore = "needs an audio input device"]
    fn records_from_the_real_input() {
        let ctx = egui::Context::default();
        let mut p = project(&[TrackKind::Audio]);
        p.tracks[0].name = "Vox".into();
        p.tracks[0].rec = true;
        let (mut rec, mut choice) = (AudioRecorder::default(), InputChoice::default());
        assert_eq!(rec.update(&mut choice, &mut p, 0, &ctx), Outcome::Nothing);
        assert!(rec.listening(), "arming opens the input");

        p.position_beats = 4.0;
        p.recording = true;
        p.playing = true;
        for _ in 0..50 {
            assert_eq!(rec.update(&mut choice, &mut p, 0, &ctx), Outcome::Nothing);
            std::thread::sleep(std::time::Duration::from_millis(20));
            p.position_beats += 0.04;
        }
        assert_eq!(rec.regions().collect::<Vec<_>>(), vec![(0, 0)]);
        assert!(
            p.tracks[0].regions[0].len_bars > 0.2,
            "the red region grows"
        );

        p.playing = false;
        let outcome = rec.update(&mut choice, &mut p, 0, &ctx);
        assert_eq!(outcome, Outcome::Finished(Some((0, 0)), None));
        assert!(!p.recording && !rec.active());
        let region = &p.tracks[0].regions[0];
        let file = &region.audio.as_ref().unwrap().file;
        println!("recorded {} frames at {} Hz", file.frames, file.sample_rate);
        assert!(file.duration_secs() > 0.8, "{}", file.duration_secs());
        assert_eq!(region.start_bar, 2.0);
        assert_eq!(region.name, "Vox");

        p.tracks[0].rec = false;
        rec.update(&mut choice, &mut p, 0, &ctx);
        assert!(!rec.listening(), "the input closes when nothing wants it");
    }
}

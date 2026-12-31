//! Bridges the UI project model to `prowave-engine` using only `Command`s (never direct mutation).
use crate::drum_kit::DrumsUse;
use crate::model::TrackKind;
use crate::model::{Insert, Project, Region, SamplerUse, SoundFontUse, TempoPoint, Track};
use crate::patches::synth_patch;
use prowave_engine::{
    AutoLane, AutoTarget, Chain, Command, ControlEvent, Engine, Fx, InputSource, MonitorTrack,
    NoteEvent, Pdc, Route, SendSpec, SfPlayer, Song, SynthPatch, TrackMix, MAX_MONITORS,
    MAX_TRACKS,
};

/// The player for a track's SoundFont preset. The file's first preset plays if it has none
/// with the saved bank and program.
fn soundfont_player(sf: &SoundFontUse, sample_rate: f32) -> Result<Box<SfPlayer>, String> {
    let bank = crate::soundfonts::load(&sf.path)?;
    let preset = bank
        .presets()
        .iter()
        .find(|p| p.bank == sf.bank && p.program == sf.program)
        .or(bank.presets().first())
        .cloned()
        .ok_or_else(|| format!("{}: the SoundFont has no presets", sf.path))?;
    SfPlayer::new(&bank, &preset, sample_rate).map(Box::new)
}

#[derive(Clone, Copy, PartialEq)]
struct Mix {
    gain_db: f32,
    mute: bool,
    solo: bool,
    solo_safe: bool,
    pan: f32,
}

/// Mirrors what the engine has accepted. Each field changes only when `Engine::send`
/// returns `true`, so a command rejected because the queue was full is retried on the next
/// `sync`. `None` means nothing has been accepted yet.
pub struct EngineSync {
    pub engine: Engine,
    /// The MIDI input has this engine's queue for live notes.
    pub live_attached: bool,
    playing: bool,
    /// The tracks that hear their input, as last sent.
    monitors: Vec<MonitorTrack>,
    /// Tempo, tempo changes and signature last sent.
    tempo: Option<TempoKey>,
    metronome: bool,
    /// The click level in dB and accent, and the reference pitch, as last sent.
    click: Option<(f32, bool)>,
    tuning: Option<f32>,
    /// The table of the scale last sent; the outer `None`: none sent yet.
    scale: Option<Option<[f32; 128]>>,
    cycle: (bool, f64, f64),
    master: Option<f32>,
    position: Option<f64>,
    mixes: Vec<Mix>,
    /// Last synth patch sent for each track (re-sent whenever the Library changes it).
    patches: Vec<SynthPatch>,
    /// The SoundFont each track was last given (`None`: its synth patch), by track.
    soundfonts: Vec<Option<SoundFontUse>>,
    /// The Drum Machine each track was last given, by track (`None`: none).
    drum_kits: Vec<Option<DrumsUse>>,
    /// Drum machines being built off the UI thread, by track.
    drum_jobs: std::collections::HashMap<usize, DrumJob>,
    /// The Sampler each track was last given, by track (`None`: none).
    samplers: Vec<Option<SamplerUse>>,
    /// Samplers being loaded off the UI thread, by track.
    sampler_jobs: std::collections::HashMap<usize, SamplerJob>,
    /// The Deepwater each track was last given, by track (`None`: none).
    deepwaters: Vec<Option<crate::model::DeepwaterUse>>,
    /// Deepwaters being built off the UI thread, by track.
    deepwater_jobs: std::collections::HashMap<usize, DeepwaterJob>,
    /// The Electric Piano dials each track was last given (`None`: no Electric Piano), by track.
    pianos: Vec<Option<[f32; prowave_engine::epiano::PARAMS]>>,
    /// Which tracks the engine was told are external, by track.
    externals: Vec<bool>,
    vst3_tracks: crate::vst3_track_engine::Vst3Tracks,
    /// The controller changes the engine has.
    controls: Vec<ControlEvent>,
    /// MIDI Time Code as the engine was last told: on, frame rate, project start in frames.
    mtc: Option<(bool, prowave_engine::SmpteRate, i64)>,
    song_rev: Option<u64>,
    /// Audio layout of the song last sent with `SetSong`.
    layout: Option<AudioLayout>,
    /// The effects, routes and automation the engine has, by track.
    fx: Vec<Vec<Insert>>,
    /// The effects the engine has on the master bus.
    master_fx: Vec<Insert>,
    /// Space Designer responses being made off the UI thread, by track and slot.
    irs: std::collections::HashMap<(usize, usize), IrJob>,
    routes: Vec<Route>,
    /// The compensation delays the engine has, by track.
    pdc: Vec<(usize, usize)>,
    automation: Vec<AutoLane>,
    /// A command was rejected during the last `sync`.
    retry: bool,
    /// The plug-in revision the chains were last built for (see `plugins::revision`): when a
    /// missing plug-in is installed again, the strips that use hosted plug-ins are rebuilt.
    plugin_rev: u64,
}

/// The settings that change the impulse response of a Space Designer (not Predelay, Dry, Wet,
/// Input or Output EQ, which the audio thread applies as they move).
fn ir_key(insert: &Insert) -> Vec<u32> {
    let mut key: Vec<u32> = prowave_engine::IR_PARAMS
        .iter()
        .map(|&i| insert.params[i].to_bits())
        .collect();
    // A different impulse-response file is a different response.
    key.push(
        insert
            .ir_file
            .map_or(u32::MAX, crate::ir_files::IrFileId::number),
    );
    key
}

/// The key of the master bus in the Space Designer jobs (no track has this number).
const MASTER_KEY: usize = usize::MAX;

/// A Drum Machine being built on a background thread.
struct DrumJob {
    kit: DrumsUse,
    rx: Option<std::sync::mpsc::Receiver<prowave_engine::drum_machine::DrumMachine>>,
}

/// A Deepwater being built on a background thread (it reads its one-shot, if it has one).
struct DeepwaterJob {
    want: crate::model::DeepwaterUse,
    rx: Option<std::sync::mpsc::Receiver<prowave_engine::deepwater::Deepwater>>,
}

/// A Sampler being loaded on a background thread.
struct SamplerJob {
    source: crate::sampler_load::SamplerSource,
    /// The dials it was built with.
    params: [f32; prowave_engine::sampler::PARAMS],
    rx: Option<std::sync::mpsc::Receiver<Result<prowave_engine::sampler::Sampler, String>>>,
    ready: Option<prowave_engine::sampler::Sampler>,
    /// It could not be loaded: not tried again until the source changes.
    failed: bool,
}

/// A Space Designer response being made on a background thread. Settings that change while it
/// runs wait in `next`; only the newest is made after it, so dragging a control does not queue
/// up work.
struct IrJob {
    running: Option<std::sync::mpsc::Receiver<Box<prowave_engine::Convolver>>>,
    next: Option<(
        [f32; prowave_engine::MAX_FX_PARAMS],
        Option<crate::ir_files::IrFileId>,
    )>,
    /// A finished response the engine did not take yet.
    ready: Option<Box<prowave_engine::Convolver>>,
}

/// Play, or with Record and Count-in on, the bars of clicks set in Project Settings >
/// Recording first.
fn start_command(p: &Project) -> Command {
    if !(p.recording && p.count_in) {
        return Command::Play;
    }
    let bar = p.beats_to_bar(p.position_beats).floor().max(0.0) as u32;
    let (clicks, unit) = p.signature_of_bar(bar);
    Command::CountIn {
        clicks: clicks.saturating_mul(p.count_in_bars.clamp(1, 4)),
        beats_per_click: 4.0 / f64::from(unit.max(1)),
    }
}

/// The audio tracks whose I button is on.
fn monitors_of(p: &Project) -> Vec<MonitorTrack> {
    p.tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == TrackKind::Audio && t.monitor)
        .take(MAX_MONITORS)
        .map(|(i, t)| {
            let (channel, stereo) = match t.input {
                InputSource::Mono(c) => (c, false),
                InputSource::Stereo(c) => (c, true),
            };
            MonitorTrack {
                track: i.min(usize::from(u16::MAX)) as u16,
                channel,
                stereo,
            }
        })
        .collect()
}

/// Where track `i`'s signal goes: its sends, and for an Aux strip the bus it listens to.
pub(crate) fn route_of(p: &Project, i: usize) -> Route {
    let Some(t) = p.tracks.get(i) else {
        return Route::default();
    };
    let mut route = Route {
        bus_in: p.aux_bus_of(i),
        output: t.output,
        ..Route::default()
    };
    // An Aux strip does not send (a loop through the buses would never end).
    if t.kind != TrackKind::Aux {
        for (slot, s) in route.sends.iter_mut().zip(&t.sends) {
            if let Some(bus) = s.bus {
                *slot = SendSpec {
                    bus,
                    level: s.level,
                    pre: s.pre,
                };
            }
        }
    }
    route.sanitized()
}

/// The effects as a chain the audio thread can run (made here, off that thread).
fn chain_of(inserts: &[Insert], sample_rate: f32) -> Box<Chain> {
    Box::new(Chain::new(
        inserts
            .iter()
            .map(|i| {
                if i.hosted != 0 {
                    crate::hosted_plugins::fx(i.hosted, i.bypass, sample_rate)
                } else {
                    let mut fx = Fx::new(i.kind, i.params, i.bypass, sample_rate);
                    // A LADSPA plug-in is started here, off the audio thread. One that cannot
                    // start leaves its slot passing the sound through (with the same delay).
                    if let Some(id) = i.plugin {
                        match crate::plugins::load_effect(id, sample_rate) {
                            Ok(plugin) => fx.set_plugin(plugin),
                            Err(e) => tracing::warn!("plug-in {}: {e}", crate::plugins::name(id)),
                        }
                    }
                    fx
                }
            })
            .collect(),
    ))
}

/// Volume automation adds the VCA and independent Read-mode trim before the engine clamp.
fn lane_offset(p: &Project, i: usize, target: AutoTarget) -> f32 {
    match target {
        AutoTarget::Volume => {
            p.vca_of(i).map_or(0.0, |v| v.volume_db) + p.tracks[i].auto.read_trim_db()
        }
        _ => 0.0,
    }
}

/// The lanes the engine should have for the project's automation.
fn automation_lanes(p: &Project) -> Vec<AutoLane> {
    let mut lanes = Vec::new();
    for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
        for (target, points) in t.auto.lanes() {
            if !points.is_empty() {
                lanes.push(
                    AutoLane {
                        track: i as u16,
                        target,
                        follow: t.auto.follows(target),
                        offset_db: lane_offset(p, i, target),
                        points: points.to_vec(),
                    }
                    .sanitized(),
                );
            }
        }
    }
    lanes
}

/// Whether `sent` is what [`automation_lanes`] would make, without making it (it runs every
/// frame, and a long recording has many points).
fn automation_unchanged(p: &Project, sent: &[AutoLane]) -> bool {
    let mut it = sent.iter();
    for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
        for (target, points) in t.auto.lanes() {
            if points.is_empty() {
                continue;
            }
            let Some(lane) = it.next() else {
                return false;
            };
            let (lo, hi) = crate::model::Automation::range(target);
            let (lo, hi) = match target {
                AutoTarget::Volume => (-96.0f32.max(lo), hi),
                _ => (lo, hi),
            };
            if lane.track as usize != i
                || lane.target != target
                || lane.follow != t.auto.follows(target)
                || lane.offset_db != lane_offset(p, i, target)
                || lane.points.len() != points.len().min(prowave_engine::MAX_AUTO_POINTS)
                || !lane.points.iter().zip(points).all(|(a, b)| {
                    a.beat == b.beat && a.value == b.value.clamp(lo, hi) && a.curve == b.curve
                })
            {
                return false;
            }
        }
    }
    it.next().is_none()
}

/// The delay every effect of the strip puts on the sound, in samples.
fn latency_of(t: &Track, sample_rate: f32) -> usize {
    t.inserts
        .iter()
        .filter(|i| !i.bypass)
        .map(|i| {
            if i.hosted != 0 {
                crate::hosted_plugins::latency_samples(i.hosted)
            } else {
                i.kind.latency_samples(sample_rate)
                    + i.plugin.map_or(0, crate::plugins::reported_latency)
            }
        })
        .sum()
}

/// Delay compensation for every track: (before the fader and sends, after them), in samples.
/// Strips whose effects look ahead delay the sound; the others wait for them so everything
/// stays in time. The signal sent to a bus is aligned too, and an Aux strip's own effects
/// are made up for after the fader.
#[cfg(test)]
fn pdc_plan(p: &Project, sample_rate: f32) -> Vec<(usize, usize)> {
    pdc_plan_with_instruments(p, sample_rate, |_| 0)
}
fn pdc_plan_with_instruments(
    p: &Project,
    sample_rate: f32,
    latency: impl Fn(usize) -> usize,
) -> Vec<(usize, usize)> {
    let sounds = |t: &Track| !matches!(t.kind, TrackKind::Vca | TrackKind::Folder);
    let lat: Vec<usize> = p
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| latency_of(t, sample_rate).saturating_add(latency(i)))
        .collect();
    let (mut plain, mut aux) = (0, 0);
    for (i, _) in p.tracks.iter().enumerate().filter(|(_, t)| sounds(t)) {
        if p.aux_bus_of(i) > 0 {
            aux = aux.max(lat[i]);
        } else {
            plain = plain.max(lat[i]);
        }
    }
    p.tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if !sounds(t) {
                (0, 0)
            } else if p.aux_bus_of(i) > 0 {
                (0, aux - lat[i])
            } else {
                (plain - lat[i], aux)
            }
        })
        .collect()
}

/// Engine track number for UI track `i`. Tracks past the engine's `MAX_TRACKS` have none:
/// they are left out of the song (silent) instead of being folded onto the last track.
fn track_index(i: usize) -> Option<u16> {
    (i < MAX_TRACKS).then_some(i as u16)
}

/// The mix the engine plays track `i` with: its fader and its VCA's, Mute and Solo from the
/// track or its VCA.
fn mix_of(p: &Project, i: usize) -> Mix {
    let (gain_db, mute, solo) = p.track_mix_of(i);
    Mix {
        gain_db,
        mute,
        solo,
        solo_safe: p.is_solo_safe(i),
        pan: p.tracks[i].pan,
    }
}

/// Every track's mix as an engine song carries it.
fn track_mixes(p: &Project) -> Vec<TrackMix> {
    mixes(p)
        .into_iter()
        .map(|m| TrackMix {
            gain_db: m.gain_db,
            mute: m.mute,
            solo: m.solo,
            solo_safe: m.solo_safe,
            pan: m.pan,
        })
        .collect()
}

fn mixes(p: &Project) -> Vec<Mix> {
    (0..p.tracks.len().min(MAX_TRACKS))
        .map(|i| mix_of(p, i))
        .collect()
}

/// Notes of one MIDI region as the engine should play them, with the Region Inspector
/// (quantize, transpose, velocity) and Track Inspector (transpose, velocity, key and
/// velocity limits) applied non-destructively, as Logic does on playback.
pub(crate) fn region_notes(t: &Track, r: &Region, origin: f64, track: u16) -> Vec<NoteEvent> {
    // An Aria track's notes are sung (its regions' sound plays); they are not played.
    if t.kind == TrackKind::Aria {
        return Vec::new();
    }
    let (rp, tp) = (r.params, t.params);
    r.notes
        .iter()
        .filter_map(|n| {
            let start = match rp.quantize {
                Some(q) if q > 0.0 => (n.start / q).round() * q,
                _ => n.start,
            };
            let pitch = n.pitch as i32 + rp.transpose as i32 + tp.transpose as i32;
            let vel = (n.vel as i32 + rp.velocity as i32 + tp.velocity as i32).clamp(1, 127);
            let in_keys = (tp.key_limit.0 as i32..=tp.key_limit.1 as i32).contains(&pitch);
            let in_vels = (tp.vel_limit.0 as i32..=tp.vel_limit.1 as i32).contains(&vel);
            (in_keys && in_vels && (0..=127).contains(&pitch)).then_some(NoteEvent {
                start_beat: origin + start as f64,
                end_beat: origin + (start + n.len) as f64,
                pitch: pitch as u8,
                vel: vel as u8,
                track,
            })
        })
        .collect()
}

/// Every unmuted region on an engine track, with its engine track number and start beat
/// (quarter notes, as the engine counts them).
fn playing_regions(p: &Project) -> impl Iterator<Item = (u16, &Track, &Region, f64)> {
    p.tracks
        .iter()
        .enumerate()
        .filter_map(|(ti, t)| Some((ti, track_index(ti)?, t)))
        .flat_map(move |(ti, track, t)| {
            t.regions
                .iter()
                .enumerate()
                .filter(move |(ri, r)| crate::spotlight::heard(p, ti, *ri, r))
                .map(|(_, r)| r)
                .map(move |r| (track, t, r, p.region_start_beats(r)))
        })
}

/// The audio of the repeats of looped regions (Eddy): each repeat's engine track, track,
/// region, start beat and the part of the file it plays (a last repeat that the loop cuts short
/// plays less of it).
fn audio_repeats(p: &Project) -> Vec<(u16, &Track, &Region, f64, prowave_engine::FileSpan)> {
    let map = p.tempo_map();
    let mut out = Vec::new();
    for (track, t, r, _) in playing_regions(p) {
        let Some(a) = r.audio.as_ref() else {
            continue;
        };
        let full = p.region_len_beats(r);
        for (origin, play) in p.loop_repeats(r) {
            let mut span = a.span();
            if play < full - 1e-6 {
                let secs = map.seconds_at(origin + play) - map.seconds_at(origin);
                let frames = (secs.max(0.0) * f64::from(a.file.sample_rate)).round() as u64;
                span.len = Some(span.len.map_or(frames, |l| l.min(frames)));
            }
            out.push((track, t, r, origin, span));
        }
    }
    out
}

/// Recorded and generated controllers on External MIDI and hosted VST3i tracks, preserving
/// 14-bit bends, pressure and (external MIDI only) SysEx bytes instead of clamping the kind.
fn song_controls(p: &Project) -> Vec<ControlEvent> {
    p.tracks
        .iter()
        .enumerate()
        .filter_map(|(ti, t)| Some((ti, track_index(ti)?, t)))
        .filter(|(_, _, t)| t.kind == TrackKind::ExternalMidi || t.vst3_instrument.is_some())
        .flat_map(move |(ti, track, t)| {
            let mut out = Vec::new();
            let (mut from, mut to) = (f64::MAX, 0.0f64);
            for r in t
                .regions
                .iter()
                .enumerate()
                .filter(move |(ri, r)| crate::spotlight::heard(p, ti, *ri, r))
                .map(|(_, r)| r)
            {
                let origin = p.region_start_beats(r);
                from = from.min(origin);
                to = to.max(p.region_end_beats(r));
                let end = p.region_end_beats(r);
                out.extend(r.controls.iter().filter_map(|c| {
                    let beat = origin + f64::from(c.start);
                    if !beat.is_finite() || beat < origin || beat > end {
                        return None;
                    }
                    let limit = match c.num {
                        0..=127 | crate::model::CHANNEL_PRESSURE => 127,
                        crate::model::PITCH_BEND => 16383,
                        crate::model::SYSEX_BYTE if t.kind == TrackKind::ExternalMidi => 255,
                        _ => return None,
                    };
                    Some(ControlEvent {
                        beat,
                        track,
                        number: c.num,
                        value: c.val.min(limit),
                    })
                }));
            }
            // A Modulator on the track sends its controller along all the regions.
            out.extend(
                crate::midi_fx::controls(&t.midi_fx, from, to)
                    .into_iter()
                    .map(|m| ControlEvent {
                        beat: m.beat,
                        track,
                        number: m.number,
                        value: u16::from(m.value),
                    }),
            );
            out
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn song_notes_for_test(p: &Project) -> Vec<NoteEvent> {
    song_notes(p)
}

fn song_notes(p: &Project) -> Vec<NoteEvent> {
    // The Groove Track's timing, for the tracks that follow it.
    let groove = p
        .tracks
        .iter()
        .any(|t| t.params.follow_groove)
        .then(|| crate::groove::template(p))
        .flatten();
    p.tracks
        .iter()
        .enumerate()
        .filter_map(|(ti, t)| Some((ti, track_index(ti)?, t)))
        .flat_map(move |(ti, track, t)| {
            let mut notes: Vec<NoteEvent> = t
                .regions
                .iter()
                .enumerate()
                .filter(move |(ri, r)| crate::spotlight::heard(p, ti, *ri, r))
                .flat_map(|(_, r)| {
                    let mut notes = region_notes(t, r, p.region_start_beats(r), track);
                    // The repeats of a looped region; the last one stops where the loop ends.
                    for (origin, play) in p.loop_repeats(r) {
                        notes.extend(
                            region_notes(t, r, origin, track)
                                .into_iter()
                                .filter(|n| n.start_beat < origin + play - 1e-9),
                        );
                    }
                    notes
                })
                .collect();
            if let Some(g) = groove
                .as_ref()
                .filter(|_| t.params.follow_groove && !t.params.groove)
            {
                crate::groove::apply(&mut notes, g);
            }
            // The track's MIDI FX change what it plays.
            if t.midi_fx.iter().any(|s| s.on) {
                crate::midi_fx::apply(&t.midi_fx, notes)
            } else {
                notes
            }
        })
        .collect()
}

/// What the engine's streamed audio depends on: the track count and each playing audio
/// region's file, track and start. When an edit leaves it unchanged (MIDI edits, mixer
/// changes), only the notes are swapped and the audio streams keep running.
#[derive(PartialEq, Default, Debug)]
struct AudioLayout {
    tracks: usize,
    /// File, track, start, edits, and the part of the file played (start frame, length).
    clips: Vec<(std::path::PathBuf, u16, u64, String, u64, Option<u64>)>,
}

/// The edits of region `r` of track `t`: its own gain, fades and reverse, with the fades
/// lengthened where it crossfades with another region.
fn clip_edit(p: &Project, t: &Track, r: &Region) -> prowave_engine::ClipEdit {
    let ti = p.tracks.iter().position(|x| std::ptr::eq(x, t));
    let ri = t.regions.iter().position(|x| std::ptr::eq(x, r));
    match (ti, ri) {
        (Some(ti), Some(ri)) => p.clip_edit_of(ti, ri),
        _ => r.params.clip_edit(),
    }
}

fn audio_layout(p: &Project) -> AudioLayout {
    AudioLayout {
        tracks: p.tracks.len(),
        clips: playing_regions(p)
            .filter_map(|(track, t, r, origin)| {
                let a = r.audio.as_ref()?;
                // Gain, fades and reverse are set when a clip starts streaming.
                let edit = format!("{:?}", clip_edit(p, t, r));
                Some((
                    a.file.path.clone(),
                    track,
                    origin.to_bits(),
                    edit,
                    a.start_frame,
                    a.len_frames,
                ))
            })
            .chain(
                audio_repeats(p)
                    .into_iter()
                    .filter_map(|(track, t, r, origin, span)| {
                        let a = r.audio.as_ref()?;
                        let edit = format!("{:?}", clip_edit(p, t, r));
                        Some((
                            a.file.path.clone(),
                            track,
                            origin.to_bits(),
                            edit,
                            span.start,
                            span.len,
                        ))
                    }),
            )
            .collect(),
    }
}

fn build_song(engine: &Engine, p: &Project) -> Song {
    // Every clip reads ahead as much as the whole song's prefetch memory allows.
    let repeats = audio_repeats(p);
    let streamed = playing_regions(p)
        .filter(|(_, _, r, _)| r.audio.is_some())
        .count()
        + repeats.len();
    let clips = playing_regions(p)
        .filter_map(|(track, t, r, origin)| {
            let a = r.audio.as_ref()?;
            Some(engine.stream_span_in(
                &a.file,
                track,
                origin,
                clip_edit(p, t, r),
                streamed,
                a.span(),
            ))
        })
        .chain(repeats.iter().filter_map(|(track, t, r, origin, span)| {
            let a = r.audio.as_ref()?;
            Some(engine.stream_span_in(
                &a.file,
                *track,
                *origin,
                clip_edit(p, t, r),
                streamed,
                *span,
            ))
        }))
        .collect();
    let notes = song_notes(p);
    let tracks = track_mixes(p);
    Song::new(notes, tracks).with_clips(clips)
}

/// Prepare changed streams only; a matching identity consumes one prior instance. This
/// is used for active clip-grid revisions, where replacing the full song would seek all
/// tracks and kill voices. The engine receives both clips and notes atomically.
fn grid_audio_update(
    engine: &Engine,
    p: &Project,
    old: &AudioLayout,
    new: &AudioLayout,
) -> Option<Command> {
    if old.tracks != new.tracks || old.clips.len() > 512 || new.clips.len() > 512 {
        return None;
    }
    let mut used = vec![false; old.clips.len()];
    let clips = playing_regions(p)
        .filter_map(|(track, t, r, origin)| Some((track, t, r, origin, r.audio.as_ref()?)))
        .enumerate()
        .map(|(i, (track, t, r, origin, a))| {
            if let Some(idx) = old
                .clips
                .iter()
                .enumerate()
                .position(|(idx, key)| !used[idx] && *key == new.clips[i])
            {
                used[idx] = true;
                prowave_engine::ClipSlot::Keep(idx)
            } else {
                prowave_engine::ClipSlot::New(Box::new(engine.stream_span_in(
                    &a.file,
                    track,
                    origin,
                    clip_edit(p, t, r),
                    new.clips.len(),
                    a.span(),
                )))
            }
        })
        .collect();
    Command::update_clips(old.clips.len(), clips, song_notes(p))
}

/// The project's MIDI as an engine song, without audio regions (which need a running
/// `Engine` to stream). Used by the offline benchmark.
pub fn offline_song(p: &Project) -> Song {
    Song::new(song_notes(p), track_mixes(p))
}

/// The project's Tempo track and time signature as an engine tempo map.
fn tempo_map(p: &Project) -> Command {
    Command::SetTempoMap(Box::new(p.tempo_map()))
}

/// What the engine's tempo map depends on: the start tempo, the tempo changes, the first
/// signature and the signature changes.
type TempoKey = (f32, Vec<TempoPoint>, (u8, u8), Vec<crate::model::SigChange>);

fn tempo_key(p: &Project) -> TempoKey {
    (p.tempo, p.tempo_points(), p.sig, p.sig_changes.clone())
}

/// What Project Settings > Audio shows about the running output.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioInfo {
    /// The output device's name.
    pub device: String,
    pub sample_rate: u32,
    /// The callback size the stream gets, in frames: measured once the callbacks run, else the
    /// size that was asked for, else `None`.
    pub buffer_frames: Option<u32>,
    /// The output latency the device reports, in microseconds, once the engine knows it.
    pub output_latency_us: Option<u32>,
}

impl AudioInfo {
    /// The output latency in milliseconds: one buffer, plus the device's reported delay when
    /// it is known. `None` until the buffer size is known.
    pub fn latency_ms(&self) -> Option<f32> {
        let buffer = self.buffer_frames?;
        let buffer_ms = buffer as f32 * 1000.0 / self.sample_rate.max(1) as f32;
        let device_ms = self.output_latency_us.unwrap_or(0) as f32 / 1000.0;
        Some(buffer_ms + device_ms)
    }
}

impl EngineSync {
    /// The output the engine plays on: its device, sample rate and buffer size.
    pub fn audio_info(&mut self) -> AudioInfo {
        let (block, latency_us) = {
            let state = self.engine.state();
            (state.block_frames, state.output_latency_us)
        };
        AudioInfo {
            device: self.engine.device_name().to_string(),
            sample_rate: self.engine.sample_rate(),
            buffer_frames: (block > 0).then_some(block).or(self.engine.buffer_frames()),
            output_latency_us: (latency_us > 0).then_some(latency_us),
        }
    }

    pub fn new(engine: Engine, p: &Project) -> Self {
        let mut sync = Self {
            engine,
            live_attached: false,
            playing: false,
            monitors: Vec::new(),
            tempo: None,
            metronome: false,
            click: None,
            tuning: None,
            scale: None,
            cycle: (false, 0.0, 0.0),
            master: None,
            position: None,
            mixes: Vec::new(),
            patches: Vec::new(),
            soundfonts: Vec::new(),
            drum_kits: Vec::new(),
            drum_jobs: std::collections::HashMap::new(),
            deepwaters: Vec::new(),
            deepwater_jobs: std::collections::HashMap::new(),
            samplers: Vec::new(),
            sampler_jobs: std::collections::HashMap::new(),
            pianos: Vec::new(),
            externals: Vec::new(),
            vst3_tracks: crate::vst3_track_engine::Vst3Tracks::default(),
            controls: Vec::new(),
            mtc: None,
            song_rev: None,
            layout: None,
            fx: Vec::new(),
            master_fx: Vec::new(),
            irs: std::collections::HashMap::new(),
            routes: Vec::new(),
            pdc: Vec::new(),
            automation: Vec::new(),
            retry: false,
            plugin_rev: crate::hosted_plugins::revision(),
        };
        sync.push(p);
        sync
    }

    /// Check only after offline settle (and after rendering), to catch failed hosted instruments.
    pub fn offline_vst3_failure(&self, p: &Project) -> Option<String> {
        self.vst3_tracks.offline_failure(p)
    }

    pub fn take_vst3_notice(&mut self) -> Option<String> {
        self.vst3_tracks.take_notice()
    }
    pub fn request_vst3_snapshot(&mut self, p: &Project, index: usize) -> bool {
        self.vst3_tracks
            .request_snapshot(p, &mut self.engine, index)
    }

    pub fn poll_vst3_snapshot(&mut self, p: &mut Project) -> Option<Result<(), String>> {
        self.vst3_tracks.poll_snapshot(p, &mut self.engine)
    }

    pub fn vst3_snapshot_pending(&self) -> bool {
        self.vst3_tracks.snapshot_pending()
    }

    pub fn reset_vst3_instruments(&mut self) {
        self.vst3_tracks.reset();
    }

    /// Sends every change of `p` the engine has not accepted yet. Returns `false` while some
    /// are still waiting: a full command queue, or a Space Designer response still being made.
    /// Offline, the caller renders blocks between calls (which takes the queue) and tries again.
    pub fn settle(&mut self, p: &mut Project) -> bool {
        self.sync(p);
        !self.retry
    }

    /// Call once per frame: push UI-side changes to the engine, then pull the playhead back.
    pub fn sync(&mut self, p: &mut Project) {
        let counted = !self.playing && p.playing && p.recording && p.count_in;
        let seek_done = self.push(p);
        if counted {
            p.counting_in = true;
        } else if p.counting_in && self.engine.state().playing {
            p.counting_in = false;
        }
        // Engine owns time while playing, unless a seek is still waiting to be accepted
        // (then the UI keeps the requested position and `push` retries it).
        if seek_done {
            if p.playing {
                p.position_beats = self.engine.state().position_beats;
            }
            self.position = Some(p.position_beats);
        }
    }

    /// Sends every change the engine has not accepted yet. Returns `false` while a playhead
    /// move is still pending.
    fn push(&mut self, p: &Project) -> bool {
        self.retry = false;
        // Tracks or regions changed. Re-streaming audio reopens every file and briefly drops
        // it out, so swap only the notes unless the audio layout itself changed.
        if self.song_rev != Some(p.song_rev) {
            let layout = audio_layout(p);
            let sent = if self.layout.as_ref() == Some(&layout) {
                self.send(Command::set_notes(song_notes(p)))
            } else if let Some(cmd) = self.layout.as_ref().and_then(|old| {
                // SceneState uses this reserved overlay bit for temporary arrangements.
                // Ordinary arrangement edits keep their established SetSong semantics.
                (p.song_rev & (1u64 << 63) != 0
                    && self.song_rev.is_some_and(|r| r & (1u64 << 63) != 0))
                .then(|| grid_audio_update(&self.engine, p, old, &layout))
                .flatten()
            }) {
                let sent = self.send(cmd);
                if sent {
                    self.layout = Some(layout);
                }
                sent
            } else {
                let song = build_song(&self.engine, p);
                let sent = self.send(Command::SetSong(Box::new(song)));
                if sent {
                    self.mixes = mixes(p);
                    self.layout = Some(layout);
                    // The new song has no controllers yet: they follow below.
                    self.controls.clear();
                }
                sent
            };
            if sent {
                self.song_rev = Some(p.song_rev);
            }
        }
        let controls = song_controls(p);
        if self.song_rev == Some(p.song_rev)
            && controls != self.controls
            && self.send(Command::set_controls(controls.clone()))
        {
            self.controls = controls;
        }
        // The user moved the playhead (ruler drag, rewind buttons, menu).
        let seek_done = match self.position {
            Some(q) if (p.position_beats - q).abs() <= 1e-9 => true,
            _ => self.send(Command::SetPosition {
                beat: p.position_beats,
            }),
        };
        let monitors = monitors_of(p);
        if monitors != self.monitors {
            let mut tracks = [MonitorTrack::default(); MAX_MONITORS];
            tracks[..monitors.len()].copy_from_slice(&monitors);
            let count = monitors.len() as u8;
            if self.send(Command::SetMonitors { tracks, count }) {
                self.monitors = monitors;
            }
        }
        if p.playing != self.playing
            && self.send(if p.playing {
                start_command(p)
            } else {
                Command::Pause
            })
        {
            self.playing = p.playing;
        }
        let key = tempo_key(p);
        if self.tempo.as_ref() != Some(&key) && self.send(tempo_map(p)) {
            self.tempo = Some(key);
        }
        let mtc = (p.mtc_out.is_some(), p.smpte_rate, p.smpte_offset_frames());
        if self.mtc != Some(mtc)
            && self.send(Command::SetMtc {
                on: mtc.0,
                rate: mtc.1,
                offset_frames: mtc.2,
            })
        {
            self.mtc = Some(mtc);
        }
        if p.metronome != self.metronome && self.send(Command::SetMetronome { on: p.metronome }) {
            self.metronome = p.metronome;
        }
        let click = (p.click_volume_db, p.click_accent);
        if self.click != Some(click)
            && self.send(Command::SetClick {
                gain_db: click.0,
                accent: click.1,
            })
        {
            self.click = Some(click);
        }
        if self.tuning != Some(p.tuning_hz) && self.send(Command::SetTuning { a4_hz: p.tuning_hz })
        {
            self.tuning = Some(p.tuning_hz);
        }
        let scale = p.scale.as_ref().map(|s| *s.ratios());
        if self.scale != Some(scale)
            && self.send(Command::SetScale {
                ratios: scale.map(Box::new),
            })
        {
            self.scale = Some(scale);
        }
        let cycle = (p.cycle, p.cycle_start, p.cycle_end);
        if cycle != self.cycle
            && self.send(Command::SetCycle {
                on: p.cycle,
                start_beat: p.cycle_start,
                end_beat: p.cycle_end,
            })
        {
            self.cycle = cycle;
        }
        if self.master != Some(p.master_vol)
            && self.send(Command::SetMasterGain {
                linear: p.master_vol,
            })
        {
            self.master = Some(p.master_vol);
        }
        // Library patches: send each track's synth patch whenever it changes. Stop at the
        // first rejection so `patches` stays indexed by track; the rest go next frame.
        for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
            let patch = synth_patch(t);
            if self.patches.get(i) == Some(&patch) {
                continue;
            }
            let track = i as u16;
            if !self.send(Command::SetTrackPatch { track, patch }) {
                break;
            }
            if i < self.patches.len() {
                self.patches[i] = patch;
            } else {
                self.patches.push(patch);
            }
        }
        // SoundFont instruments: a track's player is made again whenever its file or preset
        // changes. A file that cannot be played is logged and the track plays its synth patch.
        let sample_rate = self.engine.sample_rate() as f32;
        for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
            let external = t.kind == TrackKind::ExternalMidi;
            // A Drum Machine wins over a Sampler, an Electric Piano and a SoundFont; its sample
            // pads are read in the background, and its pad settings move while it plays.
            if let Some(drums) = t.drums.as_ref().filter(|_| !external) {
                if !self.sync_drums(i, drums) {
                    break;
                }
                self.forget_deepwater(i);
                if let Some(slot) = self.pianos.get_mut(i) {
                    *slot = None;
                }
                continue;
            }
            // A Sampler wins over an Electric Piano and a SoundFont: it is loaded in the
            // background and handed over when ready; its dials move while it plays.
            if let Some(deep) = t.deepwater.as_ref().filter(|_| !external) {
                if !self.sync_deepwater(i, deep) {
                    break;
                }
                if let Some(slot) = self.pianos.get_mut(i) {
                    *slot = None;
                }
                continue;
            }
            if let Some(sampler) = t.sampler.as_ref().filter(|_| !external) {
                if !self.sync_sampler(i, sampler) {
                    break;
                }
                self.forget_deepwater(i);
                if let Some(slot) = self.pianos.get_mut(i) {
                    *slot = None;
                }
                continue;
            }
            // The Sampler was taken away: the engine still plays it, so what the track should
            // play now (a piano, a SoundFont, or its synth patch) is sent even if it did not
            // change.
            let drums_were = self
                .drum_kits
                .get_mut(i)
                .is_some_and(|d| d.take().is_some());
            self.drum_jobs.remove(&i);
            let deep_were = self.forget_deepwater(i);
            let force = self.samplers.get_mut(i).is_some_and(|s| s.take().is_some())
                || drums_were
                || deep_were;
            self.sampler_jobs.remove(&i);
            let want = if external { None } else { t.soundfont.as_ref() };
            let want_piano = if external {
                None
            } else {
                t.epiano.map(|e| prowave_engine::epiano::clamp(e.params))
            };
            let sent_piano = self.pianos.get(i).copied().flatten();
            let same_sound = match self.soundfonts.get(i) {
                Some(sent) => sent.as_ref() == want,
                None => want.is_none(),
            } && sent_piano.is_some() == want_piano.is_some();
            if same_sound && !force {
                // Only the Electric Piano's dials moved: they change while the notes ring.
                if let (Some(dials), true) = (want_piano, sent_piano != want_piano) {
                    if !self.send(Command::SetPianoParams {
                        track: i as u16,
                        params: dials,
                    }) {
                        break;
                    }
                    self.pianos[i] = Some(dials);
                }
                continue;
            }
            // An Electric Piano wins over a SoundFont; a SoundFont that cannot be played is
            // logged and the track plays its synth patch.
            let player = if let Some(dials) = want_piano {
                Some(Box::new(SfPlayer::electric_piano(dials, sample_rate)))
            } else {
                match want {
                    Some(sf) => match soundfont_player(sf, sample_rate) {
                        Ok(player) => Some(player),
                        Err(e) => {
                            tracing::warn!("SoundFont of track {}: {e}", t.name);
                            None
                        }
                    },
                    None => None,
                }
            };
            if !self.send(Command::SetTrackSoundFont {
                track: i as u16,
                player,
            }) {
                break;
            }
            if self.soundfonts.len() <= i {
                self.soundfonts.resize(i + 1, None);
            }
            self.soundfonts[i] = want.cloned();
            if self.pianos.len() <= i {
                self.pianos.resize(i + 1, None);
            }
            self.pianos[i] = want_piano;
        }
        // External MIDI tracks: their notes go out as MIDI instead of sounding here.
        for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
            let external = t.kind == TrackKind::ExternalMidi;
            if self.externals.get(i).copied().unwrap_or(false) == external {
                continue;
            }
            if !self.send(Command::SetTrackExternal {
                track: i as u16,
                external,
            }) {
                break;
            }
            self.externals
                .resize(self.externals.len().max(i + 1), false);
            self.externals[i] = external;
        }
        if !self.vst3_tracks.sync(p, &mut self.engine) {
            self.retry = true;
        }
        self.sync_strips(p);
        // Mixer moves. Until a song is accepted, its `SetSong` carries the mix instead.
        if self.layout.is_some() {
            for i in 0..p.tracks.len().min(MAX_TRACKS) {
                let m = mix_of(p, i);
                if self.mixes.get(i) == Some(&m) {
                    continue;
                }
                let mix = TrackMix {
                    gain_db: m.gain_db,
                    mute: m.mute,
                    solo: m.solo,
                    solo_safe: m.solo_safe,
                    pan: m.pan,
                };
                if !self.send(Command::SetTrackMix {
                    track: i as u16,
                    mix,
                }) {
                    break;
                }
                if let Some(slot) = self.mixes.get_mut(i) {
                    *slot = m;
                }
            }
        }
        seek_done
    }

    /// Effects, sends and automation. Each is sent only when it differs from what the engine
    /// has; a rejected command is tried again next frame.
    fn sync_strips(&mut self, p: &Project) {
        let sr = self.engine.sample_rate() as f32;
        let n = p.tracks.len().min(MAX_TRACKS).max(self.fx.len());
        self.fx.resize_with(n, Vec::new);
        self.routes.resize(n, Route::default());
        let revision = crate::hosted_plugins::revision();
        // A plug-in that was missing and is installed now is only in the engine once the chains
        // that use it are built again: those are rebuilt although their kinds did not change.
        let relinked = revision != self.plugin_rev;
        if !self.sync_master_fx(p, sr, relinked) {
            return;
        }
        for i in 0..n {
            let want: &[Insert] = p
                .tracks
                .get(i)
                .filter(|_| i < MAX_TRACKS)
                .map_or(&[], |t| &t.inserts);
            let rebuild = relinked && want.iter().any(|x| x.hosted != 0);
            let same_kinds = !rebuild
                && self.fx[i].len() == want.len()
                && self.fx[i]
                    .iter()
                    .zip(want)
                    .all(|(a, b)| a.kind == b.kind && a.plugin == b.plugin && a.hosted == b.hosted);
            if !same_kinds {
                let chain = chain_of(want, sr);
                if !self.send(Command::SetInserts {
                    track: i as u16,
                    chain,
                }) {
                    return;
                }
                self.fx[i] = want.to_vec();
                self.irs.retain(|(t, _), _| *t != i);
                self.queue_file_irs(i, want);
            } else {
                for (slot, (have, w)) in self.fx[i].iter_mut().zip(want).enumerate() {
                    if have == w {
                        continue;
                    }
                    let cmd = Command::SetFx {
                        track: i as u16,
                        slot: slot as u8,
                        params: w.params,
                        bypass: w.bypass,
                    };
                    if !self.engine.send(cmd) {
                        self.retry = true;
                        return;
                    }
                    if w.kind == prowave_engine::FxKind::Reverb && ir_key(have) != ir_key(w) {
                        let job = self.irs.entry((i, slot)).or_insert(IrJob {
                            running: None,
                            next: None,
                            ready: None,
                        });
                        job.next = Some((w.params, w.ir_file));
                    }
                    *have = *w;
                }
            }
            let route = route_of(p, i);
            if self.routes[i] != route {
                if !self.send(Command::SetRoute {
                    track: i as u16,
                    route,
                }) {
                    return;
                }
                self.routes[i] = route;
            }
        }
        // Delay compensation follows the effects (a limiter looks ahead).
        let plan = pdc_plan_with_instruments(p, sr, |i| self.vst3_tracks.latency(i));
        self.pdc.resize(n, (0, 0));
        for (i, want) in plan.iter().copied().enumerate().take(n) {
            if self.pdc[i] != want {
                let cmd = Command::SetPdc {
                    track: i as u16,
                    pdc: Box::new(Pdc::new(want.0, want.1)),
                };
                if !self.send(cmd) {
                    return;
                }
                self.pdc[i] = want;
            }
        }
        // Tracks that are gone have no compensation either.
        for i in plan.len()..n {
            if self.pdc[i] != (0, 0) {
                let cmd = Command::SetPdc {
                    track: i as u16,
                    pdc: Box::new(Pdc::default()),
                };
                if !self.send(cmd) {
                    return;
                }
                self.pdc[i] = (0, 0);
            }
        }
        self.run_ir_jobs(sr);
        if !automation_unchanged(p, &self.automation) {
            let lanes = automation_lanes(p);
            if self.send(Command::SetAutomation(lanes.clone())) {
                self.automation = lanes;
            }
        }
        self.plugin_rev = revision;
    }

    /// The effects of the Stereo Out strip, sent like a track's: a new chain when the kinds
    /// change (or a hosted plug-in was found again, see `sync_strips`), else the changed
    /// settings. Returns false when the engine's queue was full.
    fn sync_master_fx(&mut self, p: &Project, sr: f32, relinked: bool) -> bool {
        let want = &p.master_inserts;
        let rebuild = relinked && want.iter().any(|x| x.hosted != 0);
        let same_kinds = !rebuild
            && self.master_fx.len() == want.len()
            && self
                .master_fx
                .iter()
                .zip(want)
                .all(|(a, b)| a.kind == b.kind && a.plugin == b.plugin && a.hosted == b.hosted);
        if !same_kinds {
            if !self.send(Command::SetMasterInserts(chain_of(want, sr))) {
                return false;
            }
            self.master_fx = want.to_vec();
            self.irs.retain(|(t, _), _| *t != MASTER_KEY);
            self.queue_file_irs(MASTER_KEY, want);
            return true;
        }
        for (slot, (have, w)) in self.master_fx.iter_mut().zip(want).enumerate() {
            if have == w {
                continue;
            }
            let cmd = Command::SetFx {
                track: prowave_engine::MASTER_TRACK,
                slot: slot as u8,
                params: w.params,
                bypass: w.bypass,
            };
            if !self.engine.send(cmd) {
                self.retry = true;
                return false;
            }
            if w.kind == prowave_engine::FxKind::Reverb && ir_key(have) != ir_key(w) {
                let job = self.irs.entry((MASTER_KEY, slot)).or_insert(IrJob {
                    running: None,
                    next: None,
                    ready: None,
                });
                job.next = Some((w.params, w.ir_file));
            }
            *have = *w;
        }
        true
    }

    /// Keeps track `i`'s Drum Machine in step with `want`: pad settings that changed move live;
    /// a change in which pads play which sample files builds the kit again in the background
    /// and swaps it in when it is ready (the old kit plays until then). Returns false when the
    /// engine's queue was full.
    fn sync_drums(&mut self, i: usize, want: &DrumsUse) -> bool {
        if self.drum_kits.len() <= i {
            self.drum_kits.resize(i + 1, None);
        }
        if let Some(sent) = self.drum_kits[i].clone() {
            if sent.sample_pads() == want.sample_pads()
                && sent
                    .pads
                    .iter()
                    .map(|p| p.settings.kind)
                    .eq(want.pads.iter().map(|p| p.settings.kind))
            {
                self.drum_jobs.remove(&i);
                for (pad, (a, b)) in sent.pads.iter().zip(&want.pads).enumerate() {
                    if a.settings != b.settings {
                        let cmd = Command::SetDrumPad {
                            track: i as u16,
                            pad: pad as u8,
                            settings: b.settings,
                        };
                        if !self.send(cmd) {
                            return false;
                        }
                        if let Some(s) = self.drum_kits[i].as_mut() {
                            s.pads[pad].settings = b.settings;
                        }
                    }
                }
                return true;
            }
        }
        if !self.drum_jobs.get(&i).is_some_and(|j| j.kit == *want) {
            let (tx, rx) = std::sync::mpsc::channel();
            let kit = want.clone();
            let sr = self.engine.sample_rate() as f32;
            let spawned = std::thread::Builder::new()
                .name("drum-kit-load".into())
                .spawn(move || {
                    let _ = tx.send(crate::drum_kit::build_machine(&kit, sr));
                });
            self.drum_jobs.insert(
                i,
                DrumJob {
                    kit: want.clone(),
                    rx: spawned.is_ok().then_some(rx),
                },
            );
        }
        let Some(job) = self.drum_jobs.get_mut(&i) else {
            return true;
        };
        let machine = match job.rx.as_ref().map(std::sync::mpsc::Receiver::try_recv) {
            Some(Ok(machine)) => Some(machine),
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) => {
                self.retry = true;
                None
            }
            _ => None,
        };
        if let Some(machine) = machine {
            let kit = job.kit.clone();
            let cmd = Command::SetTrackSoundFont {
                track: i as u16,
                player: Some(Box::new(SfPlayer::drum_machine(machine))),
            };
            // A rejected command drops the built kit with it; the next frame builds it again.
            if !self.send(cmd) {
                self.drum_jobs.remove(&i);
                return false;
            }
            self.drum_kits[i] = Some(kit);
            if self.soundfonts.len() <= i {
                self.soundfonts.resize(i + 1, None);
            }
            self.soundfonts[i] = None;
            self.drum_jobs.remove(&i);
        }
        true
    }

    /// Drops what is remembered of track `i`'s Deepwater (it was taken away, or another
    /// instrument took its place). Returns whether the engine had one.
    fn forget_deepwater(&mut self, i: usize) -> bool {
        self.deepwater_jobs.remove(&i);
        self.deepwaters
            .get_mut(i)
            .is_some_and(|d| d.take().is_some())
    }

    /// Keeps track `i`'s Deepwater in step with `want`: moves its dials when only they changed,
    /// else builds it in the background and swaps it in when it is ready. Returns false when
    /// the engine's queue was full.
    fn sync_deepwater(&mut self, i: usize, want: &crate::model::DeepwaterUse) -> bool {
        if self.deepwaters.len() <= i {
            self.deepwaters.resize(i + 1, None);
        }
        if let Some(sent) = self.deepwaters[i].clone() {
            if sent.sample == want.sample {
                self.deepwater_jobs.remove(&i);
                for (k, (a, b)) in sent.params.iter().zip(&want.params).enumerate() {
                    if a == b {
                        continue;
                    }
                    let cmd = Command::SetDeepwaterParam {
                        track: i as u16,
                        index: k as u16,
                        value: *b,
                    };
                    if !self.send(cmd) {
                        return false;
                    }
                    if let Some(s) = self.deepwaters[i].as_mut() {
                        s.params[k] = *b;
                    }
                }
                return true;
            }
        }
        if !self.deepwater_jobs.get(&i).is_some_and(|j| j.want == *want) {
            let (tx, rx) = std::sync::mpsc::channel();
            let spec = prowave_engine::deepwater::DeepwaterSpec {
                sample: want.sample.clone().unwrap_or_default(),
                root_hz: 0.0,
                params: prowave_engine::deepwater::params_from(&want.params),
            };
            let rate = self.engine.sample_rate();
            let spawned = std::thread::Builder::new()
                .name("deepwater-build".into())
                .spawn(move || {
                    let (voice, problems) = prowave_engine::deepwater::Deepwater::new(&spec, rate);
                    for p in problems {
                        tracing::warn!("Deepwater: {p}");
                    }
                    let _ = tx.send(voice);
                });
            self.deepwater_jobs.insert(
                i,
                DeepwaterJob {
                    want: want.clone(),
                    rx: spawned.is_ok().then_some(rx),
                },
            );
        }
        let Some(job) = self.deepwater_jobs.get_mut(&i) else {
            return true;
        };
        let voice = match job.rx.as_ref().map(std::sync::mpsc::Receiver::try_recv) {
            Some(Ok(voice)) => Some(voice),
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) => {
                self.retry = true;
                None
            }
            _ => None,
        };
        if let Some(voice) = voice {
            let made = job.want.clone();
            let cmd = Command::SetTrackSoundFont {
                track: i as u16,
                player: Some(Box::new(SfPlayer::deepwater(voice))),
            };
            // A rejected command drops the built voice with it; the next frame builds it again.
            if !self.send(cmd) {
                self.deepwater_jobs.remove(&i);
                return false;
            }
            self.deepwaters[i] = Some(made);
            if self.soundfonts.len() <= i {
                self.soundfonts.resize(i + 1, None);
            }
            self.soundfonts[i] = None;
            self.deepwater_jobs.remove(&i);
        }
        true
    }

    /// Keeps track `i`'s Sampler in step with `want`: moves its dials when only they changed,
    /// else loads the new instrument in the background and swaps it in when it is ready (the
    /// old instrument plays until then; one that cannot be loaded is logged and the old one
    /// stays). Returns false when the engine's queue was full.
    fn sync_sampler(&mut self, i: usize, want: &SamplerUse) -> bool {
        if self.samplers.len() <= i {
            self.samplers.resize(i + 1, None);
        }
        if let Some(sent) = &self.samplers[i] {
            if sent.source == want.source {
                self.sampler_jobs.remove(&i);
                if sent.params != want.params {
                    let cmd = Command::SetSamplerParams {
                        track: i as u16,
                        params: want.params,
                    };
                    if !self.send(cmd) {
                        return false;
                    }
                    self.samplers[i] = Some(want.clone());
                }
                return true;
            }
        }
        if !self
            .sampler_jobs
            .get(&i)
            .is_some_and(|j| j.source == want.source)
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let (source, params) = (want.source.clone(), want.params);
            let sr = self.engine.sample_rate() as f32;
            let spawned = std::thread::Builder::new()
                .name("sampler-load".into())
                .spawn(move || {
                    let loaded = crate::sampler_load::build_zones(&source)
                        .map(|zones| prowave_engine::sampler::Sampler::new(zones, sr, params));
                    let _ = tx.send(loaded);
                });
            self.sampler_jobs.insert(
                i,
                SamplerJob {
                    source: want.source.clone(),
                    params: want.params,
                    rx: spawned.is_ok().then_some(rx),
                    ready: None,
                    failed: spawned.is_err(),
                },
            );
        }
        let Some(job) = self.sampler_jobs.get_mut(&i) else {
            return true;
        };
        if job.failed {
            // Not tried again until the source changes (the old instrument keeps playing).
            return true;
        }
        if let Some(rx) = &job.rx {
            match rx.try_recv() {
                Ok(Ok(sampler)) => {
                    job.ready = Some(sampler);
                    job.rx = None;
                }
                Ok(Err(e)) => {
                    tracing::warn!("Sampler of track {}: {e}", i + 1);
                    job.rx = None;
                    job.failed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => self.retry = true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    job.rx = None;
                    job.failed = true;
                }
            }
        }
        let Some(job) = self.sampler_jobs.get_mut(&i) else {
            return true;
        };
        if let Some(sampler) = job.ready.take() {
            let (source, params) = (job.source.clone(), job.params);
            let cmd = Command::SetTrackSoundFont {
                track: i as u16,
                player: Some(Box::new(SfPlayer::sampler(sampler))),
            };
            // A rejected command drops the loaded instrument with it; the next frame loads it
            // again (the queue is only ever full for a moment).
            if !self.send(cmd) {
                self.sampler_jobs.remove(&i);
                return false;
            }
            self.samplers[i] = Some(SamplerUse { source, params });
            if self.soundfonts.len() <= i {
                self.soundfonts.resize(i + 1, None);
            }
            self.soundfonts[i] = None;
            self.sampler_jobs.remove(&i);
        }
        true
    }

    /// A new chain's Space Designers start with a built-in response; the ones that play an
    /// impulse-response file get a job that reads it and swaps its response in.
    fn queue_file_irs(&mut self, key: usize, inserts: &[Insert]) {
        for (slot, ins) in inserts.iter().enumerate() {
            let file = ins.ir_file.filter(|_| {
                ins.kind == prowave_engine::FxKind::Reverb
                    && ins.params[prowave_engine::sd::IR_TYPE].round() as i32 == 2
            });
            if let Some(file) = file {
                self.irs.insert(
                    (key, slot),
                    IrJob {
                        running: None,
                        next: Some((ins.params, Some(file))),
                        ready: None,
                    },
                );
            }
        }
    }

    /// Starts the response for the newest Space Designer settings, hands finished ones to the
    /// engine, and keeps the screen redrawing while any is being made.
    fn run_ir_jobs(&mut self, sr: f32) {
        let keys: Vec<(usize, usize)> = self.irs.keys().copied().collect();
        for key in keys {
            let strip = if key.0 == MASTER_KEY {
                Some(&self.master_fx)
            } else {
                self.fx.get(key.0)
            };
            let still_there = strip
                .and_then(|f| f.get(key.1))
                .is_some_and(|i| i.kind == prowave_engine::FxKind::Reverb);
            let Some(job) = self.irs.get_mut(&key) else {
                continue;
            };
            if !still_there {
                self.irs.remove(&key);
                continue;
            }
            if let Some(rx) = &job.running {
                match rx.try_recv() {
                    Ok(conv) => {
                        job.running = None;
                        job.ready = Some(conv);
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => job.running = None,
                }
            }
            if let Some(conv) = job.ready.take() {
                let cmd = Command::SetConvolver {
                    track: if key.0 == MASTER_KEY {
                        prowave_engine::MASTER_TRACK
                    } else {
                        key.0 as u16
                    },
                    slot: key.1 as u8,
                    conv,
                };
                // A rejected command is dropped with its response: the next one replaces it.
                if !self.engine.send(cmd) {
                    self.retry = true;
                }
            }
            let Some(job) = self.irs.get_mut(&key) else {
                continue;
            };
            if job.running.is_none() {
                if let Some((params, file)) = job.next.take() {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let spawned = std::thread::Builder::new()
                        .name("space-designer-ir".into())
                        .spawn(move || {
                            // An impulse-response file is read and resampled here, off the UI
                            // and audio threads; one that cannot be read plays the built-in
                            // response chosen by IR.
                            let frames = file
                                .and_then(|id| crate::ir_files::resampled(id, sr.round() as u32));
                            let conv = prowave_engine::Convolver::for_params_with(
                                &params,
                                sr,
                                frames.as_ref().map(|f| f.as_slice()),
                            );
                            let _ = tx.send(Box::new(conv));
                        });
                    job.running = spawned.is_ok().then_some(rx);
                }
            }
            if job.running.is_some() || job.next.is_some() {
                self.retry = true;
            }
        }
        self.irs
            .retain(|_, j| j.running.is_some() || j.next.is_some() || j.ready.is_some());
    }

    /// `Engine::send`, remembering a rejection so the caller keeps redrawing to retry.
    fn send(&mut self, cmd: Command) -> bool {
        let sent = self.engine.send(cmd);
        self.retry |= !sent;
        sent
    }

    /// The MIDI the engine sends to external instruments (once).
    pub fn take_midi_out(&mut self) -> Option<rtrb::Consumer<prowave_engine::MidiOutEvent>> {
        self.engine.take_midi_out()
    }

    /// The MIDI Clock the engine sends (once).
    pub fn take_clock_out(&mut self) -> Option<rtrb::Consumer<prowave_engine::ClockMessage>> {
        self.engine.take_clock_out()
    }

    /// The MIDI Time Code the engine sends (once).
    pub fn take_mtc_out(&mut self) -> Option<rtrb::Consumer<prowave_engine::MtcMessage>> {
        self.engine.take_mtc_out()
    }

    /// Whether a command was rejected (queue full) and is waiting to be retried.
    pub fn needs_retry(&self) -> bool {
        self.retry
    }

    pub fn underruns(&self) -> u32 {
        self.engine
            .shared()
            .underruns
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Post-fader stereo peaks for the first `n` tracks (linear), for the mixer meters.
    pub fn track_meters(&mut self, n: usize, pre_fader: bool) -> Vec<(f32, f32)> {
        let state = self.engine.state();
        (0..n)
            .map(|i| {
                if pre_fader {
                    state.pre_fader_peaks.get(i).copied().unwrap_or_default()
                } else {
                    state.track_peaks(i)
                }
            })
            .collect()
    }

    /// Gain reduction in dB of the compressors of the first `n` tracks, for the mixer.
    pub fn gain_reduction(&mut self, n: usize) -> Vec<f32> {
        let state = self.engine.state();
        (0..n).map(|i| state.gain_reduction(i)).collect()
    }

    /// The level going into the Space Designer of the first `n` tracks (linear), for its Input
    /// meter.
    pub fn fx_inputs(&mut self, n: usize) -> Vec<f32> {
        let state = self.engine.state();
        (0..n).map(|i| state.fx_input(i)).collect()
    }

    /// What each of the first `n` tracks' pitch correctors last heard, made and aimed at.
    pub fn pitches(&mut self, n: usize) -> Vec<[f32; 3]> {
        let state = self.engine.state();
        (0..n).map(|i| state.pitch(i)).collect()
    }

    /// Gain reduction in dB and Space Designer input level (linear) of the master bus's effects.
    pub fn master_fx_meters(&mut self) -> (f32, f32) {
        let state = self.engine.state();
        (state.master_reduction, state.master_fx_input)
    }

    /// Highest audio-callback DSP load since the last call (1.0 = full budget).
    pub fn take_dsp_load(&self) -> f32 {
        self.engine.shared().take_dsp_load()
    }

    /// How busy the disk streaming thread has been lately, 0 to 1 (the LCD's HD meter).
    pub fn disk_load(&self) -> f32 {
        self.engine.disk_load()
    }

    pub fn master_peaks(&mut self) -> (f32, f32) {
        self.engine.state().peaks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Note, RegionParams, TrackKind, TrackParams};
    use prowave_engine::TempoMap;

    #[test]
    fn solo_safe_goes_to_the_engine_with_the_mix() {
        let mut p = Project::demo();
        p.tracks[2].solo_safe = true;
        let mixes = track_mixes(&p);
        assert!(mixes[2].solo_safe);
        assert!(mixes
            .iter()
            .enumerate()
            .all(|(i, m)| m.solo_safe == (i == 2)));
        // A change to it alone is sent: the mix differs from the one the engine has.
        assert!(mix_of(&p, 2) != mix_of(&Project::demo(), 2));
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    #[test]
    fn vst3_instrument_actual_project_track_plays_and_reopens() {
        use prowave_plugin_host::ExperimentalVst3Instrument;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fixture.vst3");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../prowave-plugin-host/tests/vst3_instrument_fixture.c");
        let built = std::process::Command::new("cc")
            .args(["-std=c11", "-shared", "-fPIC", "-O2", "-o"])
            .arg(&path)
            .arg(fixture)
            .status();
        if matches!(&built, Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
            eprintln!("VST3i fixture compiler unavailable");
            return;
        }
        assert!(built.unwrap().success());
        let info = ExperimentalVst3Instrument::scan(&path).unwrap().remove(0);
        let reference = crate::model::Vst3InstrumentUse {
            format: "vst3".into(),
            path: path.to_string_lossy().into_owned(),
            class_id: info.id,
            name: info.name,
            state_hex: "040000000000003f".into(), // fixture state: 4-byte component, 0.5 gain
            parameters: Vec::new(),
            parameter_info: vec![("Gain".into(), 500_000)],
        };
        let mut p = Project::empty();
        p.tempo = 120.0;
        let t = p.add_track(TrackKind::Instrument);
        let r = p.add_midi_region(t, 1.0, 1.0).unwrap();
        p.tracks[t].regions[r].notes.push(Note {
            start: 0.02,
            len: 0.05,
            pitch: 61,
            vel: 100,
        });
        // The synthetic VST3 fixture deliberately accepts MIDI channel four only.
        p.tracks[t].midi_channel = 4;
        p.tracks[t].vst3_instrument = Some(reference.clone());

        fn play(
            p: &mut Project,
            t: usize,
            reference: &crate::model::Vst3InstrumentUse,
            dir: &std::path::Path,
            edit: bool,
        ) {
            p.playing = false;
            p.position_beats = 0.0;
            let mut sync = EngineSync::new(Engine::offline(48_000).unwrap(), p);
            // The test fixture is compiled here from original C source. Mock explicit local
            // consent only inside the test; never write into the user's approval config.
            sync.vst3_tracks.approve_fixture_for_test(reference.clone());
            let mut block = [0.0f32; 256];
            let mut settled = false;
            for _ in 0..400 {
                let ready = sync.settle(p);
                sync.engine.render_offline(&mut block).unwrap();
                if ready && sync.vst3_tracks.latency(t) == prowave_engine::INSTRUMENT_BLOCK {
                    settled = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(
                settled,
                "approved synthetic instrument must load on its project track"
            );
            assert!(sync.vst3_tracks.latency(t) >= 64);
            p.playing = true;
            sync.sync(p);
            let mut audio = vec![0.0; 4096];
            sync.engine.render_offline(&mut audio).unwrap();
            // The original fixture deliberately has opposite signs on left/right; this
            // distinguishes its output from the ordinary built-in stereo synth fallback.
            let peak = audio.iter().map(|x| x.abs()).fold(0.0f32, f32::max);
            let first = audio
                .as_chunks::<2>()
                .0
                .iter()
                .position(|f| f[0].abs() + f[1].abs() > 0.00001);
            assert!(
                audio
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .any(|f| f[0] > 0.03 && f[1] < -0.03),
                "peak={peak}, first={first:?}, pos={}, notes={:?}, playing={}, mix={:?}",
                sync.engine.state().position_beats,
                song_notes(p),
                p.playing,
                track_mixes(p)
            );
            p.playing = false;
            sync.sync(p);
            sync.engine.render_offline(&mut audio).unwrap();
            if edit {
                assert!(sync.engine.send(Command::NoteOn {
                    track: t as u16,
                    pitch: 61,
                    vel: 100
                }));
                sync.engine.render_offline(&mut audio).unwrap();
                let before = audio[400].abs();
                assert!(before > 0.03);
                p.tracks[t].vst3_instrument.as_mut().unwrap().parameters = vec![(0, 250_000)];
                sync.sync(p);
                sync.engine.render_offline(&mut audio).unwrap();
                assert!(
                    (audio[400].abs() - before * 0.5).abs() < 0.0001,
                    "the held note is still sounding at edited gain"
                );
                let target = prowave_engine::AutoTarget::Instrument { param: 0 };
                p.tracks[t].auto.mode = crate::model::AutoMode::Read;
                p.tracks[t].auto.set_point(target, 0.0, 0.125);
                sync.sync(p);
                sync.engine.render_offline(&mut audio).unwrap();
                assert!(
                    (audio[400].abs() - before * 0.25).abs() < 0.0001,
                    "timeline automation must change actual held instrument gain"
                );
                p.tracks[t].auto.mode = crate::model::AutoMode::Off;
                sync.sync(p);
                sync.engine.render_offline(&mut audio).unwrap();
                assert!(
                    (audio[400].abs() - before * 0.5).abs() < 0.0001,
                    "disabling automation restores saved manual gain"
                );
                assert!(sync.request_vst3_snapshot(p, t));
                sync.engine.render_offline(&mut audio).unwrap();
                assert_eq!(sync.poll_vst3_snapshot(p), Some(Ok(())));
                assert_eq!(
                    p.tracks[t].vst3_instrument.as_ref().unwrap().state_hex,
                    "040000000000803e"
                );
                sync.engine.render_offline(&mut audio).unwrap();
                assert!(audio[512..].iter().all(|v| v.abs() < 0.00001));
            }
            // User selection is recoverable in the native project, not its binary.
            let output = dir.join("instrument.project-test.prowave");
            crate::project_io::save_project(p, &output).unwrap();
        }
        play(&mut p, t, &reference, dir.path(), true);
        let reference = p.tracks[t].vst3_instrument.clone().unwrap();
        let (mut reopened, _) = crate::project_io::open_project(
            &dir.path().join("instrument.project-test.prowave"),
            &egui::Context::default(),
        )
        .unwrap();
        assert_eq!(
            reopened.tracks[t].vst3_instrument.as_ref(),
            Some(&reference)
        );
        assert_eq!(
            reopened.tracks[t]
                .auto
                .lane(prowave_engine::AutoTarget::Instrument { param: 0 })[0]
                .value,
            0.125
        );
        assert_eq!(reopened.tracks[t].regions[0].notes[0].pitch, 61);
        play(&mut reopened, t, &reference, dir.path(), false);
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    #[test]
    fn clap_instrument_native_project_track_plays_controls_and_reopens() {
        clap_project_track_regression("org.prowave.test-synth", -1.0);
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    #[test]
    fn clap_multi_output_native_project_track_folds_buses_and_reopens() {
        clap_project_track_regression("org.prowave.test-multi-synth", -2.0 / 7.0);
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    fn clap_project_track_regression(class: &str, right_over_left: f32) {
        use prowave_plugin_host::{ExperimentalInstrument, Format};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("original-fixture.clap");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../prowave-plugin-host/tests/fixture.c");
        let built = std::process::Command::new("cc")
            .args(["-shared", "-fPIC", "-O2", "-o"])
            .arg(&path)
            .arg(fixture)
            .status();
        if matches!(&built,Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
            assert!(
                std::env::var_os("PROWAVE_REQUIRE_NATIVE_CLAP_FIXTURE").is_none(),
                "required fixture compiler unavailable"
            );
            return;
        }
        assert!(built.unwrap().success());
        let info = ExperimentalInstrument::scan(Format::Clap, &path)
            .unwrap()
            .into_iter()
            .find(|info| info.id == class)
            .expect("requested CLAP fixture instrument class");
        let mut host = ExperimentalInstrument::load(&info, 48000., 64).unwrap();
        assert!(host.configure(&[(0, 0.25)]));
        let state_hex = host
            .save_state()
            .unwrap()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let parameter_info = host
            .parameters()
            .iter()
            .enumerate()
            .map(|(index, info)| {
                (
                    info.name.clone(),
                    (host.parameter(index) * 1_000_000.).round() as u32,
                )
            })
            .collect();
        drop(host);
        let reference = crate::model::Vst3InstrumentUse {
            format: "clap".into(),
            path: info.path.to_string_lossy().into_owned(),
            class_id: info.id,
            name: info.name,
            state_hex,
            parameters: vec![],
            parameter_info,
        };
        let _approval = crate::vst3_track_ui::approve_bounce_fixture_for_test(&reference);
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Instrument);
        p.tracks[t].midi_channel = 4;
        p.tracks[t].vst3_instrument = Some(reference.clone());
        let r = p.add_midi_region(t, 1., 1.).unwrap();
        p.tracks[t].regions[r].notes.push(Note {
            start: 0.02,
            len: 0.1,
            pitch: 61,
            vel: 64,
        });
        p.tracks[t].regions[r].controls.push(crate::model::Control {
            start: 0.05,
            num: 7,
            val: 127,
        });
        let file = dir.path().join("clap-project.prowave");
        crate::project_io::save_project(&p, &file).unwrap();
        let (mut q, _) = crate::project_io::open_project(&file, &egui::Context::default()).unwrap();
        assert_eq!(q.tracks[t].vst3_instrument.as_ref(), Some(&reference));
        assert_eq!(q.tracks[t].regions[r].controls[0].num, 7);
        let mut sync = EngineSync::new(Engine::offline(48000).unwrap(), &q);
        let mut audio = vec![0.0; 8192];
        let mut ready = false;
        for _ in 0..400 {
            let settled = sync.settle(&mut q);
            sync.engine.render_offline(&mut audio).unwrap();
            if settled && sync.vst3_tracks.latency(t) >= 64 {
                ready = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(ready, "CLAP fixture did not load");
        assert!(sync.offline_vst3_failure(&q).is_none());
        assert!(sync.engine.send(Command::NoteOn {
            track: t as u16,
            pitch: 61,
            vel: 64
        }));
        sync.engine.render_offline(&mut audio).unwrap();
        // Keep the folded multi-bus signal below peak clipping after CC7 doubles it.
        let before = audio[400].abs();
        assert!(
            before > 0.02 && audio[400] > 0. && audio[401] < 0.,
            "native CLAP audio {before}"
        );
        assert!(
            (audio[401] / audio[400] - right_over_left).abs() < 0.001,
            "CLAP stereo fold-down ratio: {} vs {right_over_left}",
            audio[401] / audio[400]
        );
        assert!(sync.engine.send(Command::LiveControl {
            track: t as u16,
            number: 7,
            value: 127
        }));
        sync.engine.render_offline(&mut audio).unwrap();
        assert!(
            (audio[400].abs() - before * 2.).abs() < 0.001,
            "CC7 controls held CLAP note: {} vs {before}",
            audio[400]
        );
        assert!(sync.engine.send(Command::NoteOffTrack {
            track: t as u16,
            pitch: 61
        }));
        sync.engine.render_offline(&mut audio).unwrap();
        assert!(audio[1024..].iter().all(|v| v.abs() < 1e-5));
    }

    fn track(notes: Vec<Note>) -> Track {
        Track {
            name: "t".into(),
            kind: TrackKind::Instrument,
            color: egui::Color32::GREEN,
            mute: false,
            solo: false,
            solo_safe: false,
            rec: false,
            monitor: false,
            input: prowave_engine::InputSource::Mono(0),
            output: 0,
            aux_bus: 0,
            volume_db: 0.0,
            pan: 0.0,
            inserts: vec![],
            instrument: None,
            regions: vec![Region {
                name: "r".into(),
                start_bar: 1.0,
                len_bars: 1.0,
                notes,
                controls: Vec::new(),
                folder: None,
                generated: None,
                aria: None,
                audio: None,
                params: RegionParams::default(),
            }],
            playlist: Default::default(),
            params: TrackParams::default(),
            category: None,
            sends: Vec::new(),
            auto: crate::model::Automation::default(),
            group: None,
            height: 1.0,
            indent: 0,
            folded: false,
            icon: None,
            vca: None,
            midi_port: None,
            soundfont: None,
            vst3_instrument: None,
            sampler: None,
            epiano: None,
            organ: None,
            synth: None,
            deepwater: None,
            drums: None,
            summing_stack: false,
            midi_channel: 1,
            midi_program: None,
            midi_bank: None,
            midi_fx: Vec::new(),
        }
    }

    fn note(start: f32, pitch: u8, vel: u8) -> Note {
        Note {
            start,
            len: 0.5,
            pitch,
            vel,
        }
    }

    #[test]
    fn sends_aux_buses_and_automation_reach_the_engine_as_the_project_says() {
        use crate::model::{AutoMode, AutoTarget, SendSlot};
        let mut p = Project::demo();
        let a1 = p.add_track(TrackKind::Aux);
        let a2 = p.add_track(TrackKind::Aux);
        p.tracks[0].sends = vec![
            SendSlot {
                bus: Some(2),
                level: 0.5,
                pre: true,
            },
            SendSlot {
                bus: None,
                level: 0.9,
                pre: false,
            },
        ];
        // Aux strips take Bus 1, Bus 2... in order, and do not send themselves.
        p.tracks[a1].sends = p.tracks[0].sends.clone();
        assert_eq!(
            (p.aux_bus_of(a1), p.aux_bus_of(a2), p.aux_bus_of(0)),
            (1, 2, 0)
        );
        assert_eq!(route_of(&p, a2).bus_in, 2);
        assert!(!route_of(&p, a1).has_sends());
        let r = route_of(&p, 0);
        assert_eq!((r.bus_in, r.sends[0].bus, r.sends[0].pre), (0, 2, true));
        assert_eq!(r.sends[1].bus, 0, "an empty slot sends nothing");
        // The tenth Aux strip takes Bus 10 (the buses are 256 now).
        for _ in 0..8 {
            p.add_track(TrackKind::Aux);
        }
        assert_eq!(p.aux_bus_of(p.tracks.len() - 1), 10);

        // Automation: the lanes sent are what the project has, and the comparison knows it.
        assert!(automation_unchanged(&p, &[]));
        p.tracks[1].auto.mode = AutoMode::Read;
        p.tracks[1].auto.set_point(AutoTarget::Volume, 2.0, -9.0);
        p.tracks[1].auto.set_point(AutoTarget::Pan, 1.0, 0.25);
        let lanes = automation_lanes(&p);
        assert_eq!(lanes.len(), 2);
        assert!(lanes.iter().all(|l| l.track == 1 && l.follow));
        assert!(automation_unchanged(&p, &lanes));
        p.tracks[1].auto.set_point(AutoTarget::Volume, 3.0, -9.0);
        assert!(!automation_unchanged(&p, &lanes));
        let lanes = automation_lanes(&p);
        p.tracks[1].auto.mode = AutoMode::Write;
        assert!(!automation_unchanged(&p, &lanes), "no longer played");
        assert!(automation_lanes(&p).iter().all(|l| !l.follow));
        // A VCA's level is added to the lane.
        let lanes = automation_lanes(&p);
        let vca = p.add_track(TrackKind::Vca);
        p.tracks[vca].volume_db = -4.0;
        p.assign_vca(1, Some(vca));
        assert!(!automation_unchanged(&p, &lanes));
        assert_eq!(automation_lanes(&p)[0].offset_db, -4.0);
        // The effects as the audio thread gets them.
        let chain = chain_of(&p.tracks[0].inserts, 48_000.0);
        assert_eq!(chain.fx.len(), p.tracks[0].inserts.len());
    }

    #[test]
    fn a_look_ahead_effect_delays_the_other_strips_so_everything_stays_in_time() {
        use crate::model::Insert;
        use prowave_engine::FxKind;
        let sr = 48_000.0;
        let mut p = Project::empty();
        let a = p.add_track(TrackKind::Audio);
        let b = p.add_track(TrackKind::Audio);
        let aux = p.add_track(TrackKind::Aux);
        let vca = p.add_track(TrackKind::Vca);
        // Nothing looks ahead: nothing is delayed.
        assert!(pdc_plan(&p, sr).iter().all(|d| *d == (0, 0)));
        let look = FxKind::Limiter.latency_samples(sr);
        assert!(look > 0);
        p.tracks[a].inserts = vec![Insert::new(FxKind::Limiter)];
        let plan = pdc_plan(&p, sr);
        assert_eq!(latency_of(&p.tracks[a], sr), look);
        // The limiter's own strip is the latest: the others wait for it before their sends
        // and faders; none of them needs more after.
        assert_eq!(plan[a], (0, 0));
        assert_eq!(plan[b], (look, 0));
        assert_eq!(plan[0], (look, 0));
        assert_eq!(plan[vca], (0, 0), "a VCA has no sound");
        // A bypassed limiter delays nothing.
        p.tracks[a].inserts[0].bypass = true;
        assert!(pdc_plan(&p, sr).iter().all(|d| *d == (0, 0)));
        p.tracks[a].inserts[0].bypass = false;
        // A limiter on an Aux strip: every other strip is delayed after its fader, by as much
        // as the Aux strip is late; the Aux strip itself needs nothing.
        p.tracks[aux].inserts = vec![Insert::new(FxKind::Limiter)];
        let plan = pdc_plan(&p, sr);
        assert_eq!(plan[aux], (0, 0));
        assert_eq!(plan[b], (look, look));
        assert_eq!(plan[a], (0, look));
        // Two limiters in a row add up.
        p.tracks[b].inserts = vec![Insert::new(FxKind::Limiter), Insert::new(FxKind::Limiter)];
        assert_eq!(latency_of(&p.tracks[b], sr), 2 * look);
        assert_eq!(pdc_plan(&p, sr)[a].0, look);
    }

    #[test]
    fn quantize_transpose_and_velocity_are_applied() {
        let mut t = track(vec![note(0.9, 60, 100)]);
        t.regions[0].params = RegionParams {
            mute: false,
            quantize: Some(0.25),
            transpose: 12,
            velocity: -10,
            ..RegionParams::default()
        };
        t.params.transpose = -2;
        let out = region_notes(&t, &t.regions[0], 4.0, 3);
        assert_eq!(out.len(), 1);
        assert!(
            (out[0].start_beat - 5.0).abs() < 1e-6,
            "{}",
            out[0].start_beat
        );
        assert_eq!((out[0].pitch, out[0].vel, out[0].track), (70, 90, 3));
    }

    #[test]
    fn key_and_velocity_limits_filter_notes() {
        let mut t = track(vec![
            note(0.0, 40, 100),
            note(1.0, 60, 100),
            note(2.0, 60, 20),
        ]);
        t.params.key_limit = (48, 72);
        t.params.vel_limit = (30, 127);
        let out = region_notes(&t, &t.regions[0], 0.0, 0);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].pitch, 60);
        assert!((out[0].start_beat - 1.0).abs() < 1e-6);
    }

    #[test]
    fn velocity_is_clamped_and_out_of_range_pitch_dropped() {
        let mut t = track(vec![note(0.0, 120, 120), note(1.0, 60, 120)]);
        t.regions[0].params.transpose = 12;
        t.regions[0].params.velocity = 50;
        let out = region_notes(&t, &t.regions[0], 0.0, 0);
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].pitch, out[0].vel), (72, 127));
    }

    #[test]
    fn regions_start_where_the_engine_puts_the_bar_in_any_signature() {
        let mut p = Project::demo();
        p.tracks.truncate(1);
        p.tracks[0].regions.truncate(1);
        p.tracks[0].regions[0].params.mute = false;
        p.tracks[0].regions[0].start_bar = 3.0;
        for (sig, quarters_per_bar) in [((4, 4), 4.0), ((6, 8), 3.0), ((7, 8), 3.5), ((2, 2), 4.0)]
        {
            p.sig = sig;
            assert_eq!(p.bar_len(0), quarters_per_bar, "{sig:?}");
            let (_, _, _, origin) = playing_regions(&p).next().unwrap();
            // Bar 3 (1-based) is the engine's bar 2 (0-based).
            let engine_beat = TempoMap::constant(p.tempo, sig).beat_of_bar(2);
            assert!(
                (origin - engine_beat).abs() < 1e-9,
                "{sig:?}: {origin} vs {engine_beat}"
            );
        }
    }

    #[test]
    fn external_tracks_send_the_controllers_recorded_in_their_regions() {
        use crate::model::{Control, TrackKind};
        let mut p = Project::demo();
        let ext = p.add_track(TrackKind::ExternalMidi);
        let plain = p.add_track(TrackKind::Instrument);
        for t in [ext, plain] {
            p.tracks[t].regions.push(crate::model::Region {
                name: "r".into(),
                start_bar: 3.0,
                len_bars: 2.0,
                notes: vec![],
                controls: vec![
                    Control {
                        start: 1.0,
                        num: 64,
                        val: 127,
                    },
                    Control {
                        start: 2.0,
                        num: 64,
                        val: 0,
                    },
                    Control {
                        start: 0.5,
                        num: 1,
                        val: 200,
                    },
                ],
                folder: None,
                audio: None,
                params: RegionParams::default(),
                generated: None,
                aria: None,
            });
        }
        let c = song_controls(&p);
        assert_eq!(c.len(), 3, "only the External MIDI track: {c:?}");
        assert!(c.iter().all(|e| e.track == ext as u16));
        // Bar 3 starts at beat 8.
        let mut beats: Vec<f64> = c.iter().map(|e| e.beat).collect();
        beats.sort_by(f64::total_cmp);
        assert_eq!(beats, [8.5, 9.0, 10.0]);
        assert!(c.iter().all(|e| e.value <= 127), "wild values are repaired");
        p.tracks[ext].regions[0].params.mute = true;
        assert!(song_controls(&p).is_empty(), "a muted region sends nothing");
    }

    #[test]
    fn hosted_instrument_recorded_controls_keep_high_resolution_and_ignore_outside_region_or_sysex()
    {
        use crate::model::{
            Control, TrackKind, Vst3InstrumentUse, CHANNEL_PRESSURE, PITCH_BEND, SYSEX_BYTE,
        };
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Instrument);
        p.tracks[t].vst3_instrument = Some(Vst3InstrumentUse {
            format: "vst3".into(),
            path: "test.vst3".into(),
            class_id: "test".into(),
            name: "Test".into(),
            state_hex: String::new(),
            parameters: vec![],
            parameter_info: vec![],
        });
        let r = p.add_midi_region(t, 1., 1.).unwrap();
        p.tracks[t].regions[r].controls = vec![
            Control {
                start: 0.5,
                num: PITCH_BEND,
                val: 13000,
            },
            Control {
                start: 1.,
                num: CHANNEL_PRESSURE,
                val: 91,
            },
            Control {
                start: 1.5,
                num: 74,
                val: 200,
            },
            Control {
                start: 2.,
                num: SYSEX_BYTE,
                val: 0xf0,
            },
            Control {
                start: 99.,
                num: 1,
                val: 100,
            },
        ];
        let c = song_controls(&p);
        assert_eq!(
            c.iter().map(|c| (c.number, c.value)).collect::<Vec<_>>(),
            vec![(128, 13000), (129, 91), (74, 127)]
        );
        p.tracks[t].regions[r].params.mute = true;
        assert!(song_controls(&p).is_empty());
    }

    #[test]
    fn a_tracks_midi_fx_change_the_notes_the_engine_gets() {
        use crate::midi_fx::{FxSlot, MidiFx};
        let mut p = Project::demo();
        let plain = song_notes(&p);
        p.tracks[0].midi_fx = vec![FxSlot {
            fx: MidiFx::Transposer { semitones: 7 },
            on: true,
        }];
        let fx = song_notes(&p);
        assert_eq!(plain.len(), fx.len());
        let first =
            |notes: &[NoteEvent]| notes.iter().filter(|n| n.track == 0).map(|n| n.pitch).max();
        assert_eq!(first(&fx), first(&plain).map(|x| x + 7));
        // The other tracks are as they were.
        let other = |notes: &[NoteEvent]| notes.iter().filter(|n| n.track == 1).count();
        assert_eq!(other(&fx), other(&plain));
        // Switched off, the notes are the original ones.
        p.tracks[0].midi_fx[0].on = false;
        assert_eq!(song_notes(&p).len(), plain.len());
        assert_eq!(first(&song_notes(&p)), first(&plain));
    }

    #[test]
    fn regions_and_the_engine_agree_on_bars_with_several_signatures() {
        let mut p = Project::demo();
        p.set_signature_from(3, (3, 4));
        p.set_signature_from(5, (6, 8));
        p.set_signature_from(7, (7, 8));
        p.set_signature_from(10, (5, 4));
        let map = p.tempo_map();
        for bar in 0..14u32 {
            let engine = map.beat_of_bar(bar);
            let app = p.bar_to_beats(bar as f64);
            assert!((engine - app).abs() < 1e-9, "bar {bar}: {engine} vs {app}");
        }
        for beats in [0.0, 3.9, 8.0, 12.5, 14.0, 20.0, 23.4, 30.0, 41.0] {
            let pos = map.position(beats);
            let bars = p.beats_to_bar(beats);
            assert_eq!(pos.bar as f64, bars.floor(), "bar of {beats}");
        }
        // A change of signature is sent to the engine as a change of the tempo map.
        let before = tempo_key(&p);
        p.set_signature_from(12, (2, 4));
        assert_ne!(tempo_key(&p), before);
    }

    #[test]
    fn editing_the_signature_repositions_the_notes_sent_to_the_engine() {
        let mut p = Project::demo();
        p.tracks.truncate(1);
        p.tracks[0].regions.truncate(1);
        p.tracks[0].regions[0].params.mute = false;
        p.tracks[0].regions[0].start_bar = 3.0;
        let first = |p: &Project| {
            song_notes(p)
                .iter()
                .map(|n| n.start_beat)
                .fold(f64::MAX, f64::min)
        };
        let (before, rev) = (first(&p), p.song_rev);
        // 4/4 -> 3/4: bar 3 starts at quarter note 6 instead of 8, so every note moves 2 earlier.
        assert!(p.step_signature(crate::model::SigPart::Numerator, -1));
        assert!(
            (before - first(&p) - 2.0).abs() < 1e-9,
            "{before} -> {}",
            first(&p)
        );
        assert_ne!(p.song_rev, rev, "the engine is told to rebuild the song");
    }

    #[test]
    fn bar_display_counts_signature_beats() {
        let mut p = Project::demo();
        // 4.75 quarter notes: bar 2 + 1.75 quarters.
        assert_eq!(p.bbdt(4.75), (2, 1, 4, 1));
        // In 6/8 a bar is 3 quarters: bar 2 + 1.75 quarters = 3.5 eighths -> beat 4, 16th 2.
        p.sig = (6, 8);
        assert_eq!(p.bbdt(4.75), (2, 4, 2, 1));
        p.position_beats = 4.75;
        assert_eq!(p.bar_beat_tick(), (2, 4, 480));
    }

    #[test]
    fn tracks_past_the_engine_limit_are_left_out_not_aliased() {
        let mut p = Project::demo();
        p.tracks.truncate(1);
        p.tracks[0].regions.truncate(1);
        p.tracks[0].regions[0].params.mute = false;
        p.tracks = vec![p.tracks[0].clone(); MAX_TRACKS + 3];
        let notes = song_notes(&p);
        let per_track = notes.iter().filter(|n| n.track == 0).count();
        assert!(per_track > 0);
        assert_eq!(notes.len(), per_track * MAX_TRACKS);
        assert_eq!(
            notes
                .iter()
                .filter(|n| usize::from(n.track) == MAX_TRACKS - 1)
                .count(),
            per_track,
            "the last engine track must not collect notes from later tracks"
        );
        assert_eq!(mixes(&p).len(), MAX_TRACKS);
        assert_eq!(track_index(MAX_TRACKS - 1), Some((MAX_TRACKS - 1) as u16));
        assert_eq!(track_index(MAX_TRACKS), None);
    }

    #[test]
    fn only_audio_changes_need_a_full_song_rebuild() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("loop.wav");
        crate::project_io::tests::write_wav(&wav);
        let ctx = egui::Context::default();
        let mut p = Project::demo();
        crate::import::import_audio(&mut p, &wav, &ctx).unwrap();
        let before = audio_layout(&p);
        assert_eq!(before.clips.len(), 1);

        // MIDI edits and mixer moves keep the streamed audio.
        p.tracks[0].regions[0].notes[0].pitch += 1;
        p.tracks[0].regions[0].start_bar += 1.0;
        p.tracks[1].volume_db = -12.0;
        assert_eq!(audio_layout(&p), before);

        // Moving or muting the audio region, or adding a track, does not.
        let audio = p.tracks.len() - 1;
        p.tracks[audio].regions[0].start_bar += 1.0;
        assert_ne!(audio_layout(&p), before);
        p.tracks[audio].regions[0].start_bar -= 1.0;
        p.tracks[audio].regions[0].params.mute = true;
        assert_ne!(audio_layout(&p), before);
        p.tracks[audio].regions[0].params.mute = false;
        // Nor do gain, fades or reverse, which a clip gets when it starts streaming.
        for edit in [
            |r: &mut RegionParams| r.gain_db = -6.0,
            |r: &mut RegionParams| r.fade_out = 1.0,
            |r: &mut RegionParams| r.reverse = true,
        ] {
            let mut q = Project::demo();
            q.tracks = p.tracks.clone();
            let before = audio_layout(&q);
            edit(&mut q.tracks[audio].regions[0].params);
            assert_ne!(audio_layout(&q), before);
        }
        p.tracks.push(p.tracks[0].clone());
        assert_ne!(audio_layout(&p), before);
    }

    #[test]
    fn record_with_count_in_clicks_one_bar_of_the_signature() {
        let mut p = Project::empty();
        assert!(matches!(start_command(&p), Command::Play), "not recording");
        p.recording = true;
        p.count_in = false;
        assert!(matches!(start_command(&p), Command::Play), "count-in off");
        p.count_in = true;
        p.sig = (6, 8);
        match start_command(&p) {
            Command::CountIn {
                clicks,
                beats_per_click,
            } => assert_eq!((clicks, beats_per_click), (6, 0.5)),
            _ => panic!("no count-in"),
        }
        // Two bars of count-in: twice the clicks.
        p.count_in_bars = 2;
        match start_command(&p) {
            Command::CountIn { clicks, .. } => assert_eq!(clicks, 12),
            _ => panic!("no count-in"),
        }
    }

    #[test]
    fn the_i_button_makes_a_monitor_of_the_tracks_input() {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tracks.push(Track::new("Keys", TrackKind::Instrument));
        p.tracks.push(Track::new("Vox", TrackKind::Audio));
        p.tracks[0].monitor = true;
        assert!(monitors_of(&p).is_empty(), "audio tracks only");
        p.tracks[1].monitor = true;
        p.tracks[1].input = InputSource::Stereo(2);
        assert_eq!(
            monitors_of(&p),
            vec![MonitorTrack {
                track: 1,
                channel: 2,
                stereo: true
            }]
        );
    }

    #[test]
    fn a_track_can_play_into_a_bus_but_an_aux_cannot() {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tracks.push(Track::new("Vox", TrackKind::Audio));
        p.tracks.push(Track::new("Aux 1", TrackKind::Aux));
        p.tracks[0].output = 3;
        p.tracks[1].output = 3;
        assert_eq!(route_of(&p, 0).output, 3);
        assert_eq!(route_of(&p, 1).output, 0);
    }

    #[test]
    fn a_soundfont_that_cannot_be_read_gives_no_player() {
        let sf = SoundFontUse {
            path: "/nonexistent/prowave-missing.sf2".into(),
            bank: 0,
            program: 0,
        };
        assert!(soundfont_player(&sf, 48_000.0).is_err());
    }

    /// The General MIDI SoundFont named by `PROWAVE_TEST_SF2`, if set (it is not in the repo).
    #[test]
    fn a_soundfont_file_gives_a_player_for_its_preset() {
        let Ok(path) = std::env::var("PROWAVE_TEST_SF2") else {
            return;
        };
        let sf = SoundFontUse {
            path,
            bank: 0,
            program: 0,
        };
        assert!(soundfont_player(&sf, 48_000.0).is_ok());
    }

    #[test]
    fn a_different_impulse_response_file_is_a_different_response_for_the_jobs() {
        let mut a = Insert::new(prowave_engine::FxKind::Reverb);
        let b = a;
        assert_eq!(ir_key(&a), ir_key(&b));
        a.ir_file = Some(crate::ir_files::intern(std::path::Path::new("/irs/a.wav")));
        assert_ne!(ir_key(&a), ir_key(&b));
        let mut c = a;
        c.ir_file = Some(crate::ir_files::intern(std::path::Path::new("/irs/c.wav")));
        assert_ne!(ir_key(&a), ir_key(&c));
        // The mix (Dry, Wet) is not part of the response.
        let mut d = a;
        d.params[prowave_engine::sd::WET] = -20.0;
        assert_eq!(ir_key(&a), ir_key(&d));
    }
}

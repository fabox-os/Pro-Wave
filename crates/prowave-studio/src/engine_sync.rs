//! Bridges the UI project model to `prowave-engine` using only `Command`s (never direct mutation).
use crate::drum_kit::DrumsUse;
use crate::model::Insert;
pub use crate::model::Project;
use crate::model::Region;
use crate::model::SamplerUse;
use crate::model::SoundFontUse;
use crate::model::TempoPoint;
use crate::model::Track;
pub use crate::model::TrackKind;
use crate::model::NOTE_CHANNEL;
use crate::patches::synth_patch;
#[cfg(test)]
use crate::pdc::latency_of;
use crate::pdc::pdc_plan;
use crate::track_delay::Delay;
pub use prowave_document::playback::*;
use prowave_engine::AutoLane;
use prowave_engine::AutoTarget;
use prowave_engine::Chain;
use prowave_engine::Command;
use prowave_engine::ControlEvent;
use prowave_engine::Engine;
use prowave_engine::Fx;
use prowave_engine::InputSource;
use prowave_engine::MonitorTrack;
use prowave_engine::NoteEvent;
use prowave_engine::Pdc;
use prowave_engine::Route;
use prowave_engine::SendDelays;
use prowave_engine::SfPlayer;
use prowave_engine::Song;
use prowave_engine::SynthPatch;
use prowave_engine::TrackMix;
use prowave_engine::MAX_MONITORS;
use prowave_engine::MAX_TRACKS;

mod devices;

mod push;

mod song;
#[cfg(any(test, feature = "test-support"))]
pub use song::song_notes_for_test;
use song::*;
pub use song::{chain_of, lane_offset, offline_song};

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
    pan: f32,
}

pub mod automation;
use automation::automation_lanes;
use automation::automation_unchanged;

pub mod drums;

pub mod forget;

pub mod hosted;

pub mod kit;

pub mod spatial;
use drums::DrumJob;
use forget::Playing;

/// The delay compensation a track was last given: (before, after) and its send delays.
type PdcSent = ((usize, usize), SendDelays);

/// Mirrors what the engine has accepted. Each field changes only when `Engine::send`
/// returns `true`, so a command rejected because the queue was full is retried on the next
/// `sync`. `None` means nothing has been accepted yet.
pub struct EngineSync {
    pub engine: Engine,
    playing: bool,
    /// The tracks that hear their input, as last sent.
    monitors: Vec<MonitorTrack>,
    /// Tempo, tempo changes and signature last sent.
    tempo: Option<TempoKey>,
    metronome: bool,
    /// The click level in dB and accent, and the reference pitch, as last sent.
    click: Option<(f32, bool)>,
    tuning: Option<f32>,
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
    /// The tracks each Drum Machine's pads play into, as last sent, by track.
    drum_channels: Vec<[u16; prowave_engine::drum_machine::PADS]>,
    /// The Sampler each track was last given, by track (`None`: none).
    samplers: Vec<Option<SamplerUse>>,
    /// Samplers being loaded off the UI thread, by track.
    sampler_jobs: std::collections::HashMap<usize, SamplerJob>,
    /// The acoustic drum kits the tracks play, as last sent or being built (see `kit.rs`).
    kits: kit::Kits,
    hosted: hosted::HostedInstruments,
    /// The Deepwater each track was last given, by track (`None`: none).
    deepwaters: Vec<Option<crate::model::DeepwaterUse>>,
    /// Deepwaters being built off the UI thread, by track.
    deepwater_jobs: std::collections::HashMap<usize, DeepwaterJob>,
    /// The Electric Piano dials each track was last given (`None`: no Electric Piano), by track.
    pianos: Vec<Option<[f32; prowave_engine::epiano::PARAMS]>>,
    /// The software instruments of `prowave_instruments` the engine has.
    synths: crate::synth_sync::SynthSync,
    /// Which tracks the engine was told are external, by track.
    externals: Vec<bool>,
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
    pdc: Vec<PdcSent>,
    /// The Stereo Pan widths the engine has, by track.
    stereo: Vec<Option<f32>>,
    automation: Vec<AutoLane>,
    /// The Dolby Atmos settings the engine has.
    spatial: prowave_engine::spatial::Setup,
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

/// A Deepwater being built on a background thread (it reads its one-shot, if it has one).
struct DeepwaterJob {
    want: crate::model::DeepwaterUse,
    rx: Option<std::sync::mpsc::Receiver<prowave_engine::deepwater::Deepwater>>,
}

/// A Sampler being loaded on a background thread.
struct SamplerJob {
    source: crate::sampler_load::SamplerSource,
    edit: Edit,
    /// The dials it was built with.
    params: [f32; prowave_engine::sampler::PARAMS],
    rx: Option<std::sync::mpsc::Receiver<Result<prowave_engine::sampler::Sampler, String>>>,
    ready: Option<prowave_engine::sampler::Sampler>,
    /// It could not be loaded: not tried again until the source changes.
    failed: bool,
}

/// The edited zones of a Sampler, if it has any.
type Edit = Option<std::sync::Arc<crate::instruments::mapping::Mapping>>;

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

/// What the engine's streamed audio depends on: the track count and each playing audio
/// region's file, track and start. When an edit leaves it unchanged (MIDI edits, mixer
/// changes), only the notes are swapped and the audio streams keep running.
#[derive(PartialEq, Default, Debug)]
struct AudioLayout {
    tracks: usize,
    /// File, track, start, edits, and the part of the file played (start frame, length).
    clips: Vec<(std::path::PathBuf, u16, u64, String, u64, Option<u64>)>,
}

/// What the engine's tempo map depends on: the start tempo, the tempo changes, the first
/// signature and the signature changes.
type TempoKey = (f32, Vec<TempoPoint>, (u8, u8), Vec<crate::model::SigChange>);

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
            playing: false,
            monitors: Vec::new(),
            tempo: None,
            metronome: false,
            click: None,
            tuning: None,
            cycle: (false, 0.0, 0.0),
            master: None,
            position: None,
            mixes: Vec::new(),
            patches: Vec::new(),
            soundfonts: Vec::new(),
            drum_kits: Vec::new(),
            drum_jobs: std::collections::HashMap::new(),
            drum_channels: Vec::new(),
            deepwaters: Vec::new(),
            deepwater_jobs: std::collections::HashMap::new(),
            samplers: Vec::new(),
            sampler_jobs: std::collections::HashMap::new(),
            kits: Default::default(),
            hosted: Default::default(),
            pianos: Vec::new(),
            synths: Default::default(),
            externals: Vec::new(),
            controls: Vec::new(),
            mtc: None,
            song_rev: None,
            layout: None,
            fx: Vec::new(),
            master_fx: Vec::new(),
            irs: std::collections::HashMap::new(),
            routes: Vec::new(),
            pdc: Vec::new(),
            stereo: Vec::new(),
            automation: Vec::new(),
            spatial: Default::default(),
            retry: false,
            plugin_rev: crate::hosted_plugins::revision(),
        };
        sync.push(p);
        sync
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
    pub fn track_meters(&mut self, n: usize) -> Vec<(f32, f32)> {
        let state = self.engine.state();
        (0..n).map(|i| state.track_peaks(i)).collect()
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

    /// Peaks before the faders, for the first `n` tracks and the master bus (Pre-Fader Metering).
    pub fn pre_fader_meters(&mut self, n: usize) -> (Vec<(f32, f32)>, (f32, f32)) {
        let state = self.engine.state();
        let tracks = (0..n).map(|i| state.pre_peaks(i)).collect();
        (tracks, state.master_pre_peaks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Note, RegionParams, TrackKind, TrackParams};
    use crate::waker::Waker;
    use prowave_engine::TempoMap;

    /// An audio track with the given input and nothing else.
    fn track_with_input(input: InputSource) -> Track {
        let mut t = Track::new("Audio", TrackKind::Audio);
        t.input = input;
        t
    }

    fn track(notes: Vec<Note>) -> Track {
        Track {
            name: "t".into(),
            kind: TrackKind::Instrument,
            color: crate::rgb::Rgb(0, 255, 0),
            mute: false,
            solo: false,
            rec: false,
            monitor: false,
            input: prowave_engine::InputSource::Mono(0),
            output: 0,
            aux_bus: 0,
            volume_db: 0.0,
            pan: 0.0,
            inserts: vec![],
            instrument: None,
            no_instrument: false,
            regions: vec![Region {
                name: "r".into(),
                start_bar: 1.0,
                len_bars: 1.0,
                notes,
                controls: Vec::new(),
                folder: None,
                generated: None,
                aria: None,
                auto: Default::default(),
                audio: None,
                params: RegionParams::default(),
                extra: Default::default(),
            }],
            live: Vec::new(),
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
            midi_in_port: None,
            soundfont: None,
            sampler: None,
            epiano: None,
            deepwater: None,
            synth: None,
            drums: None,
            acoustic: None,
            hosted_instrument: 0,
            hosted_outputs: Vec::new(),
            summing_stack: false,
            pad: None,
            smart: None,
            midi_channel: 1,
            stereo_width: None,
            midi_program: None,
            midi_bank: None,
            midi_fx: Vec::new(),
            extra: Default::default(),
        }
    }

    fn note(start: f32, pitch: u8, vel: u8) -> Note {
        Note {
            start,
            len: 0.5,
            pitch,
            vel,
            ..Default::default()
        }
    }

    #[test]
    fn a_bus_input_is_heard_through_the_route_only_while_monitoring() {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tracks.push(track_with_input(InputSource::Bus(22)));
        assert_eq!(route_of(&p, 0).input_bus, 0, "not monitored, not heard");
        assert!(monitors_of(&p).is_empty(), "a bus is not a device channel");
        p.tracks[0].monitor = true;
        assert_eq!(route_of(&p, 0).input_bus, 22);
        assert!(
            monitors_of(&p).is_empty(),
            "heard from the mix, not the device"
        );
        p.tracks[0].input = InputSource::None;
        assert_eq!(route_of(&p, 0).input_bus, 0);
        p.tracks[0].input = InputSource::Stereo(2);
        assert_eq!(route_of(&p, 0).input_bus, 0);
        assert_eq!(
            monitors_of(&p).len(),
            1,
            "a device input is monitored as before"
        );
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
                tap: Default::default(),
            },
            SendSlot {
                bus: None,
                level: 0.9,
                pre: false,
                tap: Default::default(),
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
        // An Aux strip made for a bus hears that one, and does not count in the ranks.
        assert_eq!(p.add_aux_for_bus(200), Some(p.tracks.len() - 1));
        assert_eq!(p.aux_bus_of(p.tracks.len() - 1), 200);
        assert_eq!(p.add_aux_for_bus(200), None, "the bus has its Aux strip");
        assert_eq!(p.add_aux_for_bus(10), None, "the tenth Aux strip hears it");
        p.add_track(TrackKind::Aux);
        assert_eq!(p.aux_bus_of(p.tracks.len() - 1), 11);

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
        assert_eq!(automation_lanes(&p)[0].offset, -4.0);
        // The effects as the audio thread gets them.
        let chain = chain_of(&p.tracks[0].inserts, 48_000.0);
        assert_eq!(chain.fx.len(), p.tracks[0].inserts.len());
    }

    #[test]
    fn a_plug_in_instruments_block_delays_the_other_strips() {
        let sr = 48_000.0;
        let mut p = Project::empty();
        let keys = p.add_track(TrackKind::Instrument);
        let audio = p.add_track(TrackKind::Audio);
        let info = crate::hosted_plugins::PluginInfo {
            format: crate::hosted_plugins::Format::Clap,
            id: "org.test.pdc".into(),
            name: "Delayed".into(),
            vendor: String::new(),
            path: "/nonexistent/pdc.clap".into(),
            instrument: true,
        };
        p.tracks[keys].hosted_instrument = crate::hosted_plugins::add(&info, None);
        assert_eq!(
            latency_of(&p.tracks[keys], sr),
            prowave_engine::PLUGIN_BLOCK
        );
        let plan = pdc_plan(&p, sr).strips;
        assert_eq!(plan[keys], (0, 0));
        assert_eq!(plan[audio], (prowave_engine::PLUGIN_BLOCK, 0));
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
        assert!(pdc_plan(&p, sr).strips.iter().all(|d| *d == (0, 0)));
        let look = FxKind::Limiter.latency_samples(sr);
        assert!(look > 0);
        p.tracks[a].inserts = vec![Insert::new(FxKind::Limiter)];
        let plan = pdc_plan(&p, sr).strips;
        assert_eq!(latency_of(&p.tracks[a], sr), look);
        // The limiter's own strip is the latest: the others wait for it before their sends
        // and faders; none of them needs more after.
        assert_eq!(plan[a], (0, 0));
        assert_eq!(plan[b], (look, 0));
        assert_eq!(plan[0], (look, 0));
        assert_eq!(plan[vca], (0, 0), "a VCA has no sound");
        // A bypassed limiter delays nothing.
        p.tracks[a].inserts[0].bypass = true;
        assert!(pdc_plan(&p, sr).strips.iter().all(|d| *d == (0, 0)));
        p.tracks[a].inserts[0].bypass = false;
        // A limiter on an Aux strip: every other strip is delayed after its fader, by as much
        // as the Aux strip is late; the Aux strip itself needs nothing.
        p.tracks[aux].inserts = vec![Insert::new(FxKind::Limiter)];
        let plan = pdc_plan(&p, sr).strips;
        assert_eq!(plan[aux], (0, 0));
        assert_eq!(plan[b], (look, look));
        assert_eq!(plan[a], (0, look));
        // Two limiters in a row add up.
        p.tracks[b].inserts = vec![Insert::new(FxKind::Limiter), Insert::new(FxKind::Limiter)];
        assert_eq!(latency_of(&p.tracks[b], sr), 2 * look);
        assert_eq!(pdc_plan(&p, sr).strips[a].0, look);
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
        let out = region_notes(&t, &t.regions[0], 4.0, 3, &[]);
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
        let out = region_notes(&t, &t.regions[0], 0.0, 0, &[]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].pitch, 60);
        assert!((out[0].start_beat - 1.0).abs() < 1e-6);
    }

    #[test]
    fn velocity_is_clamped_and_out_of_range_pitch_dropped() {
        let mut t = track(vec![note(0.0, 120, 120), note(1.0, 60, 120)]);
        t.regions[0].params.transpose = 12;
        t.regions[0].params.velocity = 50;
        let out = region_notes(&t, &t.regions[0], 0.0, 0, &[]);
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
    fn software_instruments_get_bend_pedal_and_channel_from_their_regions() {
        use crate::model::{Control, NOTE_CHANNEL, PITCH_BEND};
        use crate::synth_use::SynthUse;
        let mut p = Project::demo();
        let t = p.add_track(TrackKind::Instrument);
        p.tracks[t].synth = Some(SynthUse::new(prowave_instruments::Kind::Strings));
        let control = |start, num, val| Control {
            start,
            num,
            val,
            chan: 0,
        };
        let region = |start_bar, controls| crate::model::Region {
            name: "r".into(),
            start_bar,
            len_bars: 1.0,
            notes: vec![],
            controls,
            folder: None,
            audio: None,
            params: RegionParams::default(),
            generated: None,
            aria: None,
            ..Default::default()
        };
        p.tracks[t].regions = vec![
            region(1.0, vec![control(1.0, PITCH_BEND, 12_000)]),
            region(3.0, vec![control(0.0, NOTE_CHANNEL, 4)]),
        ];
        let got: Vec<(f64, u8, u16)> = song_controls(&p)
            .iter()
            .map(|e| (e.beat, e.number, e.value))
            .collect();
        assert_eq!(
            got,
            [
                (0.0, NOTE_CHANNEL, 0),
                (1.0, PITCH_BEND, 12_000),
                (8.0, NOTE_CHANNEL, 0),
                (8.0, NOTE_CHANNEL, 4),
            ]
        );
    }

    #[test]
    fn every_midi_track_sends_the_controllers_recorded_in_its_regions() {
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
                        chan: 0,
                    },
                    Control {
                        start: 2.0,
                        num: 64,
                        val: 0,
                        chan: 0,
                    },
                    Control {
                        start: 0.5,
                        num: 1,
                        val: 200,
                        chan: 0,
                    },
                ],
                folder: None,
                audio: None,
                params: RegionParams::default(),
                generated: None,
                aria: None,
                ..Default::default()
            });
        }
        let c = song_controls(&p);
        assert_eq!(
            c.len(),
            6,
            "the external and the built-in synth track: {c:?}"
        );
        // Bar 3 starts at beat 8.
        let mut beats: Vec<f64> = c
            .iter()
            .filter(|e| e.track == ext as u16)
            .map(|e| e.beat)
            .collect();
        beats.sort_by(f64::total_cmp);
        assert_eq!(beats, [8.5, 9.0, 10.0]);
        assert!(c.iter().all(|e| e.value <= 127), "wild values are repaired");
        p.tracks[ext].regions[0].params.mute = true;
        assert!(
            song_controls(&p).iter().all(|e| e.track != ext as u16),
            "a muted region sends nothing"
        );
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
        prowave_document::test_support::write_wav(&wav);
        let waker = Waker::default();
        let mut p = Project::demo();
        crate::import::import_audio(&mut p, &wav, &waker).unwrap();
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

    /// An Instrument track with one note in bar 2 and a track delay.
    fn delayed(delay_ms: i16) -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tempo = 120.0;
        p.tempo_changes.clear();
        let t = p.add_track(TrackKind::Instrument);
        p.tracks[t].regions = vec![Region {
            name: "part".into(),
            start_bar: 2.0,
            len_bars: 1.0,
            notes: vec![crate::model::Note {
                start: 0.0,
                len: 1.0,
                pitch: 60,
                vel: 100,
                ..Default::default()
            }],
            ..Default::default()
        }];
        p.tracks[t].params.delay_ms = delay_ms;
        p
    }

    #[test]
    fn a_tracks_notes_come_later_or_earlier_by_its_delay() {
        let at = |ms| {
            let n = song_notes(&delayed(ms))[0];
            (n.start_beat, n.end_beat)
        };
        assert_eq!(at(0), (4.0, 5.0));
        // 250 ms is half a beat at 120 BPM.
        assert_eq!(at(250), (4.5, 5.5));
        assert_eq!(at(-250), (3.5, 4.5));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod loop_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod groove_tests;

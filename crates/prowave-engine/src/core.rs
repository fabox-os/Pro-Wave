//! Device-independent engine core. `EngineCore::process` is the audio-thread entry point:
//! no allocation, no locks, no syscalls. Unit-testable without an audio device.
mod live;
#[cfg(test)]
mod live_tests;

use crate::clock::{song_position, tick_index, ClockMessage};
use crate::disk::{Block, ClipShared};
use crate::fx::{Chain, Pdc, MAX_FX_PARAMS};
use crate::gain_smoothing::GainRamp;
use crate::monitor::{InputFeed, MonitorTrack, MAX_MONITORS};
use crate::mtc::{MtcGenerator, MtcMessage};
use crate::pan::pan_gains;
#[cfg(test)]
use crate::routing::AutoPoint;
#[cfg(test)]
use crate::routing::SendSpec;
use crate::routing::{AutoLane, AutoTarget, Route, MAX_BUSES, MAX_SENDS};
use crate::soundfont::SfPlayer;
use crate::synth::{kit_voice, leslie_hz, osc, Kit, Svf, SynthPatch, VoiceKind, DRAWBAR_RATIOS};
use crate::tempo_map::{SmpteRate, TempoMap};
use crate::triple::{triple_buffer, Reader, Writer};
use rtrb::{Consumer, Producer};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Tracks the engine mixes (Logic: 1000 tracks per project).
pub const MAX_TRACKS: usize = 1024;
/// The `track` number that addresses the master bus (the Stereo Out strip) in
/// [`Command::SetFx`] and [`Command::SetConvolver`].
pub const MASTER_TRACK: u16 = u16::MAX;
const MAX_VOICES: usize = 48;
/// Samples between two readings of the automation (0.7 ms at 48 kHz).
const AUTO_BLOCK: u32 = 32;

mod auto_play;
mod expression;
#[cfg(test)]
mod expression_tests;
mod latency;
mod preview;
pub use preview::Preview;
#[cfg(test)]
#[allow(clippy::expect_used)]
mod send_pdc_tests;
mod sends;

/// A note scheduled on the timeline (beats are 0-based quarter notes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteEvent {
    pub start_beat: f64,
    pub end_beat: f64,
    pub pitch: u8,
    pub vel: u8,
    pub track: u16,
}

/// A MIDI note the engine sends out for a track that plays an external instrument (Logic:
/// External MIDI track). The app turns it into a MIDI message on the track's port and channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiOutEvent {
    pub track: u16,
    /// Note On (`true`) or Note Off. Not used by a controller.
    pub on: bool,
    /// The note, or for a controller its number.
    pub pitch: u8,
    /// The velocity, or for a controller its value.
    pub vel: u8,
    /// A controller change (such as the sustain pedal) instead of a note.
    pub controller: bool,
    /// For a controller: its value in full (0-16383 for pitch bend, see `Control`); 0 for notes.
    pub value: u16,
    /// MPE member channel (0-based, 1-15); 0 for the channel of the track.
    pub chan: u8,
}

/// A controller change on a track's timeline (beats are 0-based quarter notes). Only tracks
/// that play an external instrument send them (as [`MidiOutEvent`]s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlEvent {
    pub beat: f64,
    pub track: u16,
    pub number: u8,
    /// 0-127 for a controller, 0-16383 for pitch bend.
    pub value: u16,
}

/// A note sent to an external instrument that has not been released yet.
#[derive(Clone, Copy)]
struct ExtNote {
    track: u16,
    pitch: u8,
    end_beat: f64,
    /// Played from the keyboard: it ends on Note Off, not at `end_beat`.
    live: bool,
    /// The member channel its Note On went out on (0: the track's).
    chan: u8,
}

/// External notes that can sound at once.
const MAX_EXT_NOTES: usize = 512;

#[derive(Clone, Copy, Debug)]
pub struct TrackMix {
    pub gain_db: f32,
    pub mute: bool,
    pub solo: bool,
    /// -1.0 (left) .. 1.0 (right), equal-power, unity at centre.
    pub pan: f32,
}

impl Default for TrackMix {
    fn default() -> Self {
        Self {
            gain_db: 0.0,
            mute: false,
            solo: false,
            pan: 0.0,
        }
    }
}

impl TrackMix {
    fn sanitized(self) -> Self {
        Self {
            gain_db: if self.gain_db.is_finite() {
                self.gain_db.clamp(-96.0, 6.0)
            } else {
                0.0
            },
            pan: if self.pan.is_finite() {
                self.pan.clamp(-1.0, 1.0)
            } else {
                0.0
            },
            ..self
        }
    }
}

/// Immutable-by-the-audio-thread snapshot of the arrangement.
#[derive(Default)]
pub struct Song {
    /// Must be sorted by `start_beat`; use [`Song::new`].
    pub notes: Vec<NoteEvent>,
    pub tracks: Vec<TrackMix>,
    /// Streamed audio regions (create with `Engine::stream_clip`).
    pub clips: Vec<AudioClip>,
    /// Controller changes for external instruments, sorted by beat (see [`Song::with_controls`]).
    pub controls: Vec<ControlEvent>,
}

impl Song {
    pub fn new(mut notes: Vec<NoteEvent>, tracks: Vec<TrackMix>) -> Self {
        notes.sort_by(|a, b| a.start_beat.total_cmp(&b.start_beat));
        Self {
            notes,
            tracks,
            clips: Vec::new(),
            controls: Vec::new(),
        }
    }

    /// The song with these controller changes (sorted here).
    pub fn with_controls(mut self, mut controls: Vec<ControlEvent>) -> Self {
        controls.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        self.controls = controls;
        self
    }

    pub fn with_clips(mut self, clips: Vec<AudioClip>) -> Self {
        self.clips = clips;
        self
    }
}

/// Audio-thread side of a streamed audio region (Logic Pro: audio region on an audio track).
/// Reads [`Block`]s produced by the disk thread; never allocates or blocks.
pub struct AudioClip {
    pub track: u16,
    pub start_beat: f64,
    end_beat: f64,
    /// Length in device-rate frames.
    pub len_frames: u64,
    edit: ClipEdit,
    gain_linear: f32,
    rx: Consumer<Block>,
    shared: Arc<ClipShared>,
    gen: u16,
    cur: Option<Block>,
    /// Next clip-relative frame to play (negative = before the region starts).
    pos: i64,
    underruns: u32,
    /// An offline render waited out its whole budget for this clip's disk thread once (the
    /// file cannot be read); from then on the clip only counts underruns, without waiting.
    gave_up: bool,
}

/// How long an offline render waits for the disk thread to deliver one frame of a clip:
/// [`OFFLINE_DISK_STEPS`] sleeps of [`OFFLINE_DISK_STEP`], about half a minute. A live engine
/// never waits; it plays silence instead.
const OFFLINE_DISK_STEPS: u32 = 150_000;
const OFFLINE_DISK_STEP: Duration = Duration::from_micros(200);

/// Non-destructive region edits (Logic Pro: Region Inspector Gain, Fade In/Out, Reverse).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipEdit {
    /// Region gain in dB, clamped to -96..=+24.
    pub gain_db: f32,
    /// Fade durations in quarter-note beats, following the project tempo map.
    pub fade_in_beats: f64,
    pub fade_out_beats: f64,
    pub fade_curve: FadeCurve,
    pub reverse: bool,
}

impl Default for ClipEdit {
    fn default() -> Self {
        Self {
            gain_db: 0.0,
            fade_in_beats: 0.0,
            fade_out_beats: 0.0,
            fade_curve: FadeCurve::EqualPower,
            reverse: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FadeCurve {
    Linear,
    #[default]
    EqualPower,
    SCurve,
}

impl ClipEdit {
    fn clean(self) -> Self {
        Self {
            gain_db: if self.gain_db.is_finite() {
                self.gain_db.clamp(-96.0, 24.0)
            } else {
                0.0
            },
            fade_in_beats: if self.fade_in_beats.is_finite() {
                self.fade_in_beats.max(0.0)
            } else {
                0.0
            },
            fade_out_beats: if self.fade_out_beats.is_finite() {
                self.fade_out_beats.max(0.0)
            } else {
                0.0
            },
            ..self
        }
    }
}

impl AudioClip {
    pub(crate) fn new(
        track: u16,
        start_beat: f64,
        len_frames: u64,
        edit: ClipEdit,
        rx: Consumer<Block>,
        shared: Arc<ClipShared>,
    ) -> Self {
        let edit = edit.clean();
        let gain_linear = 10.0f32.powf(edit.gain_db / 20.0);
        Self {
            track,
            start_beat,
            end_beat: start_beat,
            len_frames,
            edit,
            gain_linear,
            rx,
            shared,
            gen: 0,
            cur: None,
            pos: 0,
            underruns: 0,
            gave_up: false,
        }
    }

    /// Continue playback `offset` frames into the clip (negative: before it starts).
    fn reposition(&mut self, offset: i64) {
        self.pos = offset;
        self.gen = self.gen.wrapping_add(1);
        self.cur = None;
        let want = self.pos.clamp(0, self.len_frames as i64) as u64;
        self.shared.request(self.gen, want);
    }

    /// Once per callback: drop stale blocks so the disk thread gets ring space back.
    fn service(&mut self) {
        while self.cur.as_ref().is_none_or(|b| b.gen != self.gen) {
            match self.rx.pop() {
                Ok(b) if b.gen == self.gen => self.cur = Some(b),
                Ok(_) => self.cur = None,
                Err(_) => break,
            }
        }
    }

    /// The clip's frame at the playhead. When the disk thread has not caught up, a live engine
    /// counts an underrun and plays silence; with `wait` (offline rendering, which is not in
    /// real time) it waits for the block instead.
    fn tick(&mut self, wait: bool) -> Option<(f32, f32)> {
        let p = self.pos;
        self.pos += 1;
        if p < 0 || p as u64 >= self.len_frames {
            return None;
        }
        let p = p as u64;
        let mut waited = 0u32;
        loop {
            if let Some(b) = &self.cur {
                if b.gen == self.gen {
                    if p < b.start {
                        return None; // gap: data for later frames already queued
                    }
                    if p < b.start + b.frames as u64 {
                        let i = (p - b.start) as usize * 2;
                        return Some((b.data[i], b.data[i + 1]));
                    }
                }
                self.cur = None;
            }
            match self.rx.pop() {
                Ok(b) if b.gen == self.gen => self.cur = Some(b),
                Ok(_) => {}
                Err(_) => {
                    // A producer that is gone (the file did not open) never delivers again.
                    let may_wait = wait && !self.gave_up && !self.rx.is_abandoned();
                    if may_wait {
                        if waited < OFFLINE_DISK_STEPS {
                            waited += 1;
                            std::thread::sleep(OFFLINE_DISK_STEP);
                            continue;
                        }
                        self.gave_up = true;
                    }
                    self.underruns += 1;
                    return None;
                }
            }
        }
    }

    fn envelope(&self, beat: f64, end_beat: f64) -> f32 {
        let curve = |x: f64| -> f32 {
            let x = x.clamp(0.0, 1.0);
            // Outside the fade, return its exact endpoint without evaluating sin.
            if x == 0.0 || x == 1.0 {
                return x as f32;
            }
            match self.edit.fade_curve {
                FadeCurve::Linear => x as f32,
                FadeCurve::EqualPower => (x * std::f64::consts::FRAC_PI_2).sin() as f32,
                FadeCurve::SCurve => (x * x * (3.0 - 2.0 * x)) as f32,
            }
        };
        let mut gain = self.gain_linear;
        if self.edit.fade_in_beats > 0.0 {
            gain *= curve((beat - self.start_beat) / self.edit.fade_in_beats);
        }
        if self.edit.fade_out_beats > 0.0 {
            gain *= curve((end_beat - beat) / self.edit.fade_out_beats);
        }
        gain
    }
}

/// UI -> engine messages. Heap payloads are boxed so the queue slot stays small; the old
/// payload travels back through the garbage queue so it is freed off the audio thread.
pub enum Command {
    /// Live Loops and the Remix FX.
    Live(prowave_live::Command),
    /// Prelisten a sound (`None` stops it); the one before is sent back to be dropped.
    Preview(Option<Box<Preview>>),
    PreviewGain {
        gain: f32,
    },
    Play,
    /// Clicks `clicks` times, `beats_per_click` quarter notes apart, then plays from where
    /// the playhead is (Logic: Count-in). Pause or Stop cancels it.
    CountIn {
        clicks: u8,
        beats_per_click: f64,
    },
    /// Every finished frame (the master mix, after the master fader) goes into this sink, for
    /// a bounce; a full ring drops the frame and counts it. `None` stops capturing.
    SetCapture(Option<CaptureSink>),
    /// A second listener to the same master frames, for the Tidegauge window; it never
    /// disturbs a bounce. `None` stops it.
    SetTidegaugeTap(Option<CaptureSink>),
    /// The live input, for monitoring. Replaces the one before.
    SetInput(Option<Box<InputFeed>>),
    /// The tracks that hear their input now (the first `count` of `tracks`).
    SetMonitors {
        tracks: [MonitorTrack; MAX_MONITORS],
        count: u8,
    },
    Pause,
    /// Stop and return to the position the transport started from.
    Stop,
    SetPosition {
        beat: f64,
    },
    /// Tempo and time-signature changes (Logic: Tempo / Signature tracks). Build the map on
    /// the UI thread; the old one is sent back through the garbage queue.
    SetTempoMap(Box<TempoMap>),
    SetMetronome {
        on: bool,
    },
    /// Metronome settings (Logic: Project Settings > Metronome): the click's level in dB
    /// (clamped to -60..0) and whether the first beat of each bar has the higher accent click.
    /// Non-finite levels are ignored.
    SetClick {
        gain_db: f32,
        accent: bool,
    },
    /// Reference pitch of software instruments: the frequency of A4 in Hz (Logic: Project
    /// Settings > Tuning), clamped to 427..453 like Logic's. Non-finite values are ignored.
    SetTuning {
        a4_hz: f32,
    },
    /// Master fader (Logic: Stereo Out level), clamped to 0..2 linear. Changes ramp over
    /// 5 ms during playback/audition; silent stopped setup is immediate. Non-finite values
    /// are ignored so malformed commands cannot poison the output.
    SetMasterGain {
        linear: f32,
    },
    /// Logic's cycle locators, in quarter-note beats. The end is exclusive; wrapping
    /// preserves fractional-sample elapsed time. Invalid or non-finite bounds disable cycle.
    SetCycle {
        on: bool,
        start_beat: f64,
        end_beat: f64,
    },
    /// Track fader/pan (Logic: channel strip). Gain and pan ramp over 5 ms while sounding;
    /// mute and solo retain immediate switching. New song snapshots initialize immediately.
    SetTrackMix {
        track: u16,
        mix: TrackMix,
    },
    SetSong(Box<Song>),
    /// Replaces only the song's notes (sorted by start; build with [`Command::set_notes`]).
    /// Streamed audio clips keep playing and sounding voices are not cut, so MIDI edits while
    /// playing cause no audio dropout. Use `SetSong` when clips or the track count change.
    SetNotes(Vec<NoteEvent>),
    /// Replaces the song's controller changes for external instruments (sorted by beat; build
    /// with [`Command::set_controls`]).
    SetControls(Vec<ControlEvent>),
    /// Logic Pro "Test Oscillator": a sine on the output, independent of the transport.
    /// `hz <= 0` turns it off.
    SetTestTone {
        hz: f32,
        gain: f32,
    },
    /// Live note (clicking the Piano Roll keys, auditioning while editing). Works while the
    /// transport is stopped and is released by `NoteOff` (or automatically after 4 s).
    NoteOn {
        pitch: u8,
        vel: u8,
        track: u16,
    },
    /// Releases this live pitch on every track (legacy/global audition release).
    NoteOff {
        pitch: u8,
    },
    /// A controller played live on `track` (a keyboard's wheel or pedal, a bend or modulation
    /// control): a controller `number` 0-127 with a 7-bit `value`, channel pressure, or
    /// [`crate::PITCH_BEND_CONTROL`] with a 14-bit one. It reaches an external instrument as
    /// MIDI and an instrument in the engine as the same message. The channel announcements of
    /// `prowave_instruments` make a note or a controller one note's (MPE).
    LiveControl {
        track: u16,
        number: u8,
        value: u16,
    },
    /// Releases a live pitch only on its instrument track, like Logic's per-track MIDI
    /// routing. Other tracks and timeline notes are unaffected; unknown tracks are ignored.
    NoteOffTrack {
        pitch: u8,
        track: u16,
    },
    /// Makes `track` play an external instrument: its notes go out as [`MidiOutEvent`]s
    /// instead of sounding in the engine.
    SetTrackExternal {
        track: u16,
        external: bool,
    },
    /// Sets the synth patch used by instrument notes on `track` (Library patch).
    SetTrackPatch {
        track: u16,
        patch: SynthPatch,
    },
    /// Makes `track` play its notes with a SoundFont instrument (`None`: back to its synth
    /// patch). The player is made off the audio thread; the one it replaces, and the notes
    /// sounding on it, go away with it.
    SetTrackSoundFont {
        track: u16,
        player: Option<Box<SfPlayer>>,
    },
    /// New settings for pad `pad` of the Drum Machine on `track` while it plays (no allocation).
    /// Ignored when the track's instrument is not a Drum Machine.
    SetDrumPad {
        track: u16,
        pad: u8,
        settings: crate::drum_machine::PadSettings,
    },
    /// Sets parameter `index` of Deepwater on `track` while it plays (no allocation). Ignored
    /// when the track's instrument is not Deepwater.
    SetDeepwaterParam {
        track: u16,
        index: u16,
        value: f32,
    },
    /// Moves the dials of the Sampler on `track` while it plays (no allocation). Ignored when the
    /// track's instrument is not a Sampler.
    SetSamplerParams {
        track: u16,
        params: [f32; crate::sampler::PARAMS],
    },
    /// Sets setting `index` of the software instrument of `prowave_instruments` on `track`
    /// while it plays (no allocation). Ignored when the track plays something else.
    SetInstrumentParam {
        track: u16,
        index: u16,
        value: f32,
    },
    /// Changes one piece of the acoustic drum kit on `track` while it plays (no allocation; a new
    /// model is heard after the kit is rebuilt). Ignored when the track has no kit.
    SetKitPiece {
        track: u16,
        piece: u8,
        settings: crate::drumkit::PieceSettings,
    },
    /// Changes the microphones of the acoustic drum kit on `track` (no allocation).
    SetKitMics {
        track: u16,
        mics: crate::drumkit::MicSettings,
    },
    /// Changes one insert effect of a pad's channel strip in the Drum Machine on `track` while
    /// it plays (no allocation). Ignored when the track has no such pad or effect.
    SetPadFx {
        track: u16,
        pad: u8,
        slot: u8,
        params: [f32; crate::fx::MAX_FX_PARAMS],
        bypass: bool,
    },
    /// Changes the filter, envelope, LFOs and modulation matrix of the Sampler on `track` while
    /// it plays (no allocation). Ignored when the track's instrument is not a Sampler.
    SetSamplerSettings {
        track: u16,
        settings: crate::sampler::SamplerSettings,
    },
    /// Moves the dials of the Electric Piano on `track` while it plays (no allocation). Ignored
    /// when the track's instrument is not an Electric Piano.
    SetPianoParams {
        track: u16,
        params: [f32; crate::epiano::PARAMS],
    },
    /// The effects of a channel strip (Logic: Audio FX slots), made off the audio thread. The
    /// strip's old effects come back through the garbage queue; their tails stop.
    SetInserts {
        track: u16,
        chain: Box<Chain>,
    },
    /// The effects of the master bus (Stereo Out): they process the whole mix before the master
    /// fader. The old chain goes back through the garbage queue.
    SetMasterInserts(Box<Chain>),
    /// Space Designer: a new impulse response for the effect in `slot` of `track` (made with
    /// [`Convolver::for_params`]); the old one goes back through the garbage queue.
    SetConvolver {
        track: u16,
        slot: u8,
        conv: Box<crate::convolver::Convolver>,
    },
    /// New settings for an effect with a bank (Delay Designer's taps, the Pedalboard's
    /// pedals, Match EQ's curves) in `slot` of `track` or of [`MASTER_TRACK`]. The box comes
    /// back through the garbage queue.
    SetFxBank {
        track: u16,
        slot: u8,
        bank: Box<[f32]>,
    },
    /// Listens to one effect for its window's analyzer: every sample, the effect's input and
    /// its side chain (its output when it has none), each summed to mono, go into the sink.
    /// `None` stops. The old tap comes back through the garbage queue.
    SetFxTap(Option<Box<FxTap>>),
    /// New parameters and bypass for effect `slot` of a strip's chain (no allocation, so
    /// knobs can move while it plays). Ignored when the slot does not exist.
    SetFx {
        track: u16,
        slot: u8,
        params: [f32; MAX_FX_PARAMS],
        bypass: bool,
    },
    /// Delay compensation of a strip (see [`Pdc`]): every strip is delayed so that effects with
    /// a look-ahead do not put it out of time with the others. The old delay comes back
    /// through the garbage queue.
    SetPdc {
        track: u16,
        pdc: Box<Pdc>,
    },
    /// Where a strip's signal goes: its sends, and for an Aux strip the bus it listens to.
    SetRoute {
        track: u16,
        route: Route,
    },
    /// A strip's pan knob: Stereo Pan with a width (see [`crate::pan_gains`]), or `None` for
    /// Balance.
    SetStereoPan {
        track: u16,
        width: Option<f32>,
    },
    /// Replaces all automation lanes (build each with [`AutoLane::sanitized`]).
    SetAutomation(Vec<AutoLane>),
    /// Turns MIDI Time Code output on or off (Logic: Synchronization > MTC). While on, the
    /// engine sends the SMPTE time of the playhead as [`MtcMessage`]s: quarter frames while
    /// playing, a full frame when the position jumps. `offset_frames` is the SMPTE time of the
    /// project start, in frames.
    SetMtc {
        on: bool,
        rate: SmpteRate,
        offset_frames: i64,
    },
}

impl Command {
    pub(crate) fn retires_state(&self) -> bool {
        matches!(
            self,
            Self::SetSong(_)
                | Self::SetNotes(_)
                | Self::SetControls(_)
                | Self::SetTempoMap(_)
                | Self::SetInserts { .. }
                | Self::SetConvolver { .. }
                | Self::SetFxBank { .. }
                | Self::SetFxTap(_)
                | Self::SetMasterInserts(_)
                | Self::SetPdc { .. }
                | Self::SetAutomation(_)
                | Self::SetInput(_)
                | Self::Preview(_)
        )
    }

    /// [`Command::SetControls`] with `controls` sorted as the engine requires.
    pub fn set_controls(mut controls: Vec<ControlEvent>) -> Self {
        controls.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        Command::SetControls(controls)
    }

    /// [`Command::SetNotes`] with `notes` sorted as the engine requires.
    pub fn set_notes(mut notes: Vec<NoteEvent>) -> Self {
        notes.sort_by(|a, b| a.start_beat.total_cmp(&b.start_beat));
        Command::SetNotes(notes)
    }
}

/// Where a bounce's master frames go: the ring the UI side reads, and how many frames the ring
/// had no room for (shared with the reader, so a lossy bounce can be refused).
pub struct CaptureSink {
    pub frames: Producer<[f32; 2]>,
    pub dropped: Arc<AtomicU64>,
}

pub enum Garbage {
    /// Nothing to drop: a command that replaced nothing still gives its return slot back.
    Nothing,
    Song(Box<Song>),
    Notes(Vec<NoteEvent>),
    Controls(Vec<ControlEvent>),
    TempoMap(Box<TempoMap>),
    Chain(Box<Chain>),
    Convolver(Box<crate::convolver::Convolver>),
    Pdc(Box<Pdc>),
    Automation(Vec<AutoLane>),
    Input(Box<InputFeed>),
    SoundFont(Box<SfPlayer>),
    /// A finished bounce's capture sink, handed back to the UI thread to be dropped there.
    Capture(Box<CaptureSink>),
    Bank(Box<[f32]>),
    FxTap(Box<FxTap>),
    /// A loop of Live Loops that is no longer played.
    LiveClip(Box<prowave_live::Clip>),
    /// A prelistened sound that was replaced or stopped.
    Preview(Box<Preview>),
}

/// Where [`Command::SetFxTap`] listens.
pub struct FxTap {
    /// The strip, or [`MASTER_TRACK`].
    pub track: u16,
    pub slot: u8,
    pub sink: CaptureSink,
}

/// Runs a chain, sending what its tapped effect heard to the tap.
#[inline]
fn run_chain(
    chain: &mut Chain,
    tap: Option<&mut FxTap>,
    (l, r): (f32, f32),
    keys_l: &[f32],
    keys_r: &[f32],
) -> (f32, f32) {
    let Some(tap) = tap else {
        return chain.process_keyed(l, r, keys_l, keys_r);
    };
    let mut heard = [0.0; 2];
    let out = chain.process_tapped(l, r, keys_l, keys_r, usize::from(tap.slot), &mut heard);
    if tap.sink.frames.push(heard).is_err() {
        tap.sink.dropped.fetch_add(1, Ordering::Relaxed);
    }
    out
}

/// What the engine shows the UI after each audio block: the playhead, the transport and the
/// meters, all from the same block. Read with [`StateReader::read`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineState {
    pub position_beats: f64,
    pub playing: bool,
    /// Master output peak (left, right), linear, falling back slowly like a meter.
    pub peaks: (f32, f32),
    /// Post-fader stereo peak per track, linear, for the mixer meters.
    pub track_peaks: [(f32, f32); MAX_TRACKS],
    /// Stereo peaks before the fader and pan (after the effects), for Pre-Fader Metering.
    pub pre_peaks: [(f32, f32); MAX_TRACKS],
    /// The master bus's peak before the master fader (after its effects).
    pub master_pre_peaks: (f32, f32),
    /// Gain reduction in dB (0 or more) of the compressors of each strip, for the mixer's
    /// Gain Reduction meter.
    pub gain_reduction: [f32; MAX_TRACKS],
    /// Level (linear) going into the Space Designer of each strip, for its Input meter.
    pub fx_input: [f32; MAX_TRACKS],
    /// What the pitch corrector of each strip last heard, made and aimed at (MIDI notes; NaN
    /// when it has none or the sound is not voiced), for its window.
    pub pitch: [[f32; 3]; MAX_TRACKS],
    /// The same two for the master bus's effects: gain reduction in dB and Space Designer input.
    pub master_reduction: f32,
    pub master_fx_input: f32,
    /// Frames in the most recent device callback.
    pub block_frames: u32,
    /// Device-reported delay from callback to DAC, in microseconds (0 if unknown).
    pub output_latency_us: u32,
}

impl Default for EngineState {
    fn default() -> Self {
        Self {
            position_beats: 0.0,
            playing: false,
            peaks: (0.0, 0.0),
            track_peaks: [(0.0, 0.0); MAX_TRACKS],
            pre_peaks: [(0.0, 0.0); MAX_TRACKS],
            master_pre_peaks: (0.0, 0.0),
            gain_reduction: [0.0; MAX_TRACKS],
            fx_input: [0.0; MAX_TRACKS],
            pitch: [[f32::NAN; 3]; MAX_TRACKS],
            master_reduction: 0.0,
            master_fx_input: 0.0,
            block_frames: 0,
            output_latency_us: 0,
        }
    }
}

impl EngineState {
    /// Gain reduction in dB of the compressors of `track` (0 when there is none).
    pub fn gain_reduction(&self, track: usize) -> f32 {
        self.gain_reduction.get(track).copied().unwrap_or(0.0)
    }

    /// The level going into the Space Designer of `track` (linear; 0 when it has none).
    pub fn fx_input(&self, track: usize) -> f32 {
        self.fx_input.get(track).copied().unwrap_or(0.0)
    }

    /// The pitch corrector's reading on `track`: heard, made, aimed at (NaN when none).
    pub fn pitch(&self, track: usize) -> [f32; 3] {
        self.pitch.get(track).copied().unwrap_or([f32::NAN; 3])
    }

    /// Pre-fader (left, right) peak of `track`, linear; silence for a track out of range.
    pub fn pre_peaks(&self, track: usize) -> (f32, f32) {
        self.pre_peaks.get(track).copied().unwrap_or((0.0, 0.0))
    }

    /// Post-fader (left, right) peak of `track`, linear; silence for a track out of range.
    pub fn track_peaks(&self, track: usize) -> (f32, f32) {
        self.track_peaks.get(track).copied().unwrap_or((0.0, 0.0))
    }
}

/// UI side of the engine's state: the newest complete [`EngineState`], through a lock-free
/// triple buffer (the audio thread never waits for the UI, and the UI never sees a value made
/// of two different blocks).
pub struct StateReader(Reader<EngineState>);

impl StateReader {
    /// The state after the newest audio block. Wait-free.
    pub fn read(&mut self) -> &EngineState {
        self.0.read()
    }
}

/// Engine -> UI counters, all lock-free. The per-block state is in [`EngineState`].
pub struct Shared {
    pub xruns: AtomicU32,
    /// Callbacks in which a streamed clip had no data ready (disk too slow).
    pub underruns: AtomicU32,
    /// Highest DSP load (f32 bits, 1.0 = the whole callback budget) since the UI last read it.
    dsp_load_max: AtomicU32,
}

impl Shared {
    pub fn new() -> Self {
        Self {
            xruns: AtomicU32::new(0),
            underruns: AtomicU32::new(0),
            dsp_load_max: AtomicU32::new(0),
        }
    }

    /// Audio thread: report one callback's DSP load (see [`dsp_load`]). Lock- and alloc-free.
    pub fn record_dsp_load(&self, load: f32) {
        // Non-negative f32s order like their bit patterns, so an integer max works.
        self.dsp_load_max
            .fetch_max(load.max(0.0).to_bits(), Ordering::Relaxed);
    }

    /// UI thread: the highest DSP load since the previous call (Logic's CPU meter), then reset.
    pub fn take_dsp_load(&self) -> f32 {
        f32::from_bits(self.dsp_load_max.swap(0, Ordering::Relaxed))
    }
}

/// Share of the real-time budget a callback used: time spent rendering `frames` divided by
/// the time those frames take to play. Above 1.0 the device underruns (Logic: "System
/// Overload").
pub fn dsp_load(busy: std::time::Duration, frames: usize, sample_rate: u32) -> f32 {
    if frames == 0 || sample_rate == 0 {
        return 0.0;
    }
    (busy.as_secs_f64() * sample_rate as f64 / frames as f64) as f32
}

impl Default for Shared {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    active: bool,
    releasing: bool,
    phase_a: f32,
    phase_b: f32,
    base_hz: f32,
    amp: f32,
    env: f32,
    /// 0 attack, 1 decay, 2 sustain, 3 release.
    stage: u8,
    rel_step: f32,
    end_beat: f64,
    track: u16,
    /// Live note: ignores the transport and the timeline, ends on `NoteOff`.
    live: bool,
    pitch: u8,
    /// Safety net so a lost `NoteOff` cannot hang a note forever.
    live_left: u32,
    patch: SynthPatch,
    filter: Svf,
    vibrato: f32,
    noise: u32,
    pitch_env: f32,
    /// Drawbar phases for the organ voice, and its percussion, key click and Leslie state.
    phases: [f32; 9],
    perc_env: f32,
    perc_phase: f32,
    perc_ratio: f32,
    perc_block: f32,
    click_env: f32,
    click_block: f32,
    rotor_phase: f32,
    leslie_amp: f32,
    /// Oscillator B / A frequency ratio (fixed per note).
    ratio_b: f32,
    /// `pitch_env` decay over one control block.
    pitch_decay_block: f32,
    /// Samples until the control-rate values below are recomputed.
    ctrl_left: u32,
    dt_a: f32,
    dt_b: f32,
    filter_f: f32,
    filter_damping: f32,
    /// Envelope increments per sample for the attack and decay stages (fixed per note).
    attack_step: f32,
    decay_step: f32,
    /// The MPE member channel of the note (0: the track's own).
    chan: u8,
    /// The key of a live note is up; the sustain pedal may still hold it.
    lifted: bool,
    /// What the wheels and the note's expression do to the level and the filter.
    ctl_gain: f32,
    own_filter: bool,
}

/// Modulation (vibrato, pitch drop, filter envelope) is recomputed every `CTRL_BLOCK` samples
/// (0.33 ms at 48 kHz) instead of every sample: it removes the per-sample `powf`/`sin` calls,
/// the bulk of the synth's cost, without audible stepping.
const CTRL_BLOCK: u32 = 16;

/// The most SoundFont notes sounding at once across all tracks. A note that finds no free
/// slot is not played.
const MAX_SF_NOTES: usize = 128;

/// A note played by a track's SoundFont instrument (see [`SfPlayer`]).
#[derive(Clone, Copy, Debug, Default)]
struct SfNote {
    active: bool,
    track: u16,
    pitch: u8,
    /// Timeline notes end at this beat; live notes end on their `NoteOff`.
    end_beat: f64,
    live: bool,
    /// Safety net so a live note whose `NoteOff` never came still ends.
    live_left: u32,
    /// The note's `NoteOff` was sent (or it must end at the next frame).
    released: bool,
    /// The MPE member channel of the note (0: the track's own).
    chan: u8,
}

/// The app's halves of the queues a core publishes to.
pub(crate) struct Readers {
    pub state: Option<StateReader>,
    pub midi: Option<Consumer<MidiOutEvent>>,
    pub mtc: Option<Consumer<MtcMessage>>,
    pub clock: Option<Consumer<ClockMessage>>,
}

/// The queue the replaced state goes back to the app through, counting what it took.
struct Trash {
    tx: Producer<Garbage>,
    pushed: u32,
}

impl Trash {
    fn push(&mut self, g: Garbage) -> Result<(), ()> {
        self.pushed = self.pushed.wrapping_add(1);
        self.tx.push(g).map_err(drop)
    }

    fn is_full(&self) -> bool {
        self.tx.is_full()
    }
}

pub struct EngineCore {
    sr: f32,
    rx: Consumer<Command>,
    trash: Trash,
    shared: Arc<Shared>,
    /// What the UI was last shown; the meters fall back from it.
    shown: EngineState,
    state: Writer<EngineState>,
    state_reader: Option<StateReader>,
    song: Box<Song>,
    next_note: usize,
    next_control: usize,
    /// External tracks whose sustain pedal was last sent down.
    ext_sustain: Vec<bool>,
    /// Per external track: the member channel waiting for the next note of each pitch, and
    /// the one for the next controller.
    ext_note_chan: Vec<[u8; 128]>,
    ext_control_chan: Vec<u8>,
    /// Wheels and per-note expression of the tracks that play inside the engine.
    expression: expression::Expression,
    beat: f64,
    start_beat: f64,
    playing: bool,
    tempo_map: Box<TempoMap>,
    metronome: bool,
    cycle: Option<(f64, f64)>,
    master: GainRamp,
    voices: [Voice; MAX_VOICES],
    click_remaining: u32,
    click_phase: f32,
    click_freq: f32,
    click_gain: f32,
    click_accent: bool,
    /// Frequency of A4 in Hz.
    tuning_hz: f32,
    /// The tempo at the start of the block being processed, for the instruments.
    host_bpm: f32,
    /// Live Loops and the Remix FX.
    live: Option<Box<live::Live>>,
    preview: Option<Box<Preview>>,
    /// A count-in is running: the clicks left, the frames to the next one, the frames
    /// between clicks and how many clicks it has.
    counting: bool,
    count_left: u8,
    count_wait: u32,
    count_step: u32,
    input: Option<Box<InputFeed>>,
    /// Where the finished master frames go while a bounce is running.
    capture: Option<CaptureSink>,
    tide_tap: Option<CaptureSink>,
    fx_tap: Option<Box<FxTap>>,
    /// Offline rendering: not in real time, so clips and plug-ins wait for their data (see
    /// [`EngineCore::set_offline`]).
    offline: bool,
    /// The largest sample the output may have: full scale, except in an offline render that
    /// keeps what is over it for a bounce's Normalize (see [`EngineCore::keep_overs`]).
    ceiling: f32,
    monitors: [MonitorTrack; MAX_MONITORS],
    monitor_count: usize,
    track_gain_l: Vec<f32>,
    track_gain_r: Vec<f32>,
    track_ramp_l: Vec<GainRamp>,
    track_ramp_r: Vec<GainRamp>,
    /// Stereo Pan's cross gains (left to right, right to left); 0 with Balance.
    track_gain_lr: Vec<f32>,
    track_gain_rl: Vec<f32>,
    track_ramp_lr: Vec<GainRamp>,
    track_ramp_rl: Vec<GainRamp>,
    /// The width of each strip's Stereo Pan (None: Balance).
    pan_width: Vec<Option<f32>>,
    mix_ramp_remaining: u32,
    track_pk_l: Vec<f32>,
    track_pk_r: Vec<f32>,
    pre_pk_l: Vec<f32>,
    pre_pk_r: Vec<f32>,
    track_audible: Vec<bool>,
    track_patch: Vec<SynthPatch>,
    track_external: Vec<bool>,
    /// SoundFont instruments per track (`None`: the track plays its synth patch).
    sf: Vec<Option<Box<SfPlayer>>>,
    /// The tracks that have a SoundFont instrument, rendered every frame.
    sf_tracks: Vec<u16>,
    /// The SoundFont notes sounding now (a fixed table: nothing is allocated per note).
    sf_notes: [SfNote; MAX_SF_NOTES],
    /// Effects per strip (an empty box for none), sends and bus inputs.
    chains: Vec<Option<Box<Chain>>>,
    /// The effects of the master bus.
    master_chain: Option<Box<Chain>>,
    /// Delay compensation per strip.
    pdc: Vec<Option<Box<Pdc>>>,
    routes: Vec<Route>,
    /// Strips with effects or sends (processed in order), then the strips fed from a bus (an
    /// audio track monitoring a bus), then the Aux strips. Each group runs once the buses it
    /// reads are full: only the Aux strips and the fed strips read buses.
    complex: Vec<u16>,
    fed: Vec<u16>,
    aux: Vec<u16>,
    /// 0 plain strip, 1 complex, 2 aux, 3 fed from a bus.
    strip_kind: Vec<u8>,
    /// The signal of each strip for the current sample, before effects and fader.
    /// The strips' signals and the buses are summed in 64 bits, so many strips (and the
    /// buses they feed) add up without losing the quiet ones to rounding.
    in_l: Vec<f64>,
    in_r: Vec<f64>,
    touched: Vec<bool>,
    dirty: Vec<u16>,
    bus_l: [f64; MAX_BUSES],
    bus_r: [f64; MAX_BUSES],
    /// The highest bus number any strip's route names: the buses past it stay silent and are
    /// not cleared at every sample.
    bus_top: usize,
    /// What the buses held at the previous sample: the signal the side chains listen to.
    key_l: [f32; MAX_BUSES],
    key_r: [f32; MAX_BUSES],
    automation: Vec<AutoLane>,
    auto_state: auto_play::AutoState,
    latency: latency::Latency,
    /// Metronome clicks waiting out the mix's latency: (samples left, pitch); 0 is free.
    click_pending: [(u32, f32); 4],
    /// The playhead has gone round the cycle since it was last placed.
    cycle_wrapped: bool,
    /// The value the automation gives each strip right now (None: its fader or knob rules).
    auto_vol: Vec<Option<f32>>,
    auto_pan: Vec<Option<f32>>,
    /// The send levels automation gives each strip right now, per send slot (None: the
    /// strip's own knob rules).
    auto_send: Vec<[Option<f32>; MAX_SENDS]>,
    auto_on: Vec<bool>,
    auto_tracks: Vec<u16>,
    /// Some lane is played.
    auto_any: bool,
    auto_left: u32,
    midi_out: Producer<MidiOutEvent>,
    midi_out_reader: Option<Consumer<MidiOutEvent>>,
    mtc: MtcGenerator,
    mtc_rate: SmpteRate,
    mtc_offset_frames: i64,
    /// Seconds from the project start to the playhead, kept sample by sample while MTC is on.
    mtc_secs: f64,
    mtc_out: Producer<MtcMessage>,
    mtc_out_reader: Option<Consumer<MtcMessage>>,
    /// MIDI Clock messages (Timing Clock, Start, Stop, Song Position) for the app to send.
    clock_out: Producer<ClockMessage>,
    clock_out_reader: Option<Consumer<ClockMessage>>,
    /// The last Timing Clock index sent (see `clock::tick_index`).
    clock_tick: i64,
    ext_notes: Vec<ExtNote>,
    test_hz: f32,
    test_gain: f32,
    test_phase: f32,
}

/// Keeps an oscillator phase in 0..1. `fract` costs a `floorf` call per sample on baseline
/// x86-64; the phase only passes 1.0 once per period, so test first.
#[inline]
fn wrap_phase(p: f32) -> f32 {
    if p < 1.0 {
        p
    } else {
        p.fract()
    }
}

/// `x`, or 0 when it is NaN or infinite.
#[inline]
fn finite_or_zero(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

/// A meter's new peak: this callback's peak, or the old one decayed. Never NaN or infinite, so
/// a bad value cannot stick (`inf * 0.85` is still `inf`).
#[inline]
fn decayed_peak(new: f32, old: f32) -> f32 {
    finite_or_zero(new.max(old * 0.85)).min(16.0)
}

/// Logic's range for the reference pitch (A4) in Hz.
pub const MIN_TUNING_HZ: f32 = 427.0;
pub const MAX_TUNING_HZ: f32 = 453.0;
/// The click's level before Project Settings > Metronome changes it (linear, about -10.5 dB).
const DEFAULT_CLICK_GAIN: f32 = 0.3;

fn midi_hz(p: u8, a4_hz: f32) -> f32 {
    a4_hz * 2f32.powf((p as f32 - 69.0) / 12.0)
}

impl EngineCore {
    pub fn new(
        sample_rate: u32,
        rx: Consumer<Command>,
        trash: Producer<Garbage>,
        shared: Arc<Shared>,
    ) -> Self {
        let (state, reader) = triple_buffer(EngineState::default());
        let (midi_out, midi_out_reader) = rtrb::RingBuffer::new(1024);
        let (mtc_out, mtc_out_reader) = rtrb::RingBuffer::new(256);
        let (clock_out, clock_out_reader) = rtrb::RingBuffer::new(1024);
        Self {
            sr: sample_rate.max(1) as f32,
            rx,
            trash: Trash {
                tx: trash,
                pushed: 0,
            },
            shared,
            shown: EngineState::default(),
            state,
            state_reader: Some(StateReader(reader)),
            song: Box::new(Song::default()),
            next_note: 0,
            next_control: 0,
            ext_sustain: vec![false; MAX_TRACKS],
            ext_note_chan: vec![[0; 128]; MAX_TRACKS],
            ext_control_chan: vec![0; MAX_TRACKS],
            expression: expression::Expression::new(),
            beat: 0.0,
            start_beat: 0.0,
            playing: false,
            tempo_map: Box::default(),
            metronome: false,
            cycle: None,
            master: GainRamp::new(0.8),
            voices: [Voice::default(); MAX_VOICES],
            click_remaining: 0,
            click_phase: 0.0,
            click_freq: 1000.0,
            click_gain: DEFAULT_CLICK_GAIN,
            click_accent: true,
            tuning_hz: 440.0,
            host_bpm: 120.0,
            live: Some(live::Live::new(sample_rate as f32)),
            preview: None,
            counting: false,
            count_left: 0,
            count_wait: 0,
            count_step: 1,
            input: None,
            capture: None,
            tide_tap: None,
            fx_tap: None,
            offline: false,
            ceiling: 1.0,
            monitors: [MonitorTrack::default(); MAX_MONITORS],
            monitor_count: 0,
            track_gain_l: vec![1.0; MAX_TRACKS],
            track_gain_r: vec![1.0; MAX_TRACKS],
            track_ramp_l: vec![GainRamp::new(1.0); MAX_TRACKS],
            track_ramp_r: vec![GainRamp::new(1.0); MAX_TRACKS],
            track_gain_lr: vec![0.0; MAX_TRACKS],
            track_gain_rl: vec![0.0; MAX_TRACKS],
            track_ramp_lr: vec![GainRamp::new(0.0); MAX_TRACKS],
            track_ramp_rl: vec![GainRamp::new(0.0); MAX_TRACKS],
            pan_width: vec![None; MAX_TRACKS],
            auto_state: auto_play::AutoState::new(),
            latency: latency::Latency::new(),
            click_pending: [(0, 0.0); 4],
            cycle_wrapped: false,
            mix_ramp_remaining: 0,
            track_pk_l: vec![0.0; MAX_TRACKS],
            track_pk_r: vec![0.0; MAX_TRACKS],
            pre_pk_l: vec![0.0; MAX_TRACKS],
            pre_pk_r: vec![0.0; MAX_TRACKS],
            track_audible: vec![true; MAX_TRACKS],
            track_patch: vec![SynthPatch::default(); MAX_TRACKS],
            track_external: vec![false; MAX_TRACKS],
            sf: (0..MAX_TRACKS).map(|_| None).collect(),
            sf_tracks: Vec::with_capacity(MAX_TRACKS),
            sf_notes: [SfNote::default(); MAX_SF_NOTES],
            chains: (0..MAX_TRACKS).map(|_| None).collect(),
            master_chain: None,
            pdc: (0..MAX_TRACKS).map(|_| None).collect(),
            routes: vec![Route::default(); MAX_TRACKS],
            complex: Vec::with_capacity(MAX_TRACKS),
            fed: Vec::with_capacity(MAX_TRACKS),
            aux: Vec::with_capacity(MAX_TRACKS),
            strip_kind: vec![0; MAX_TRACKS],
            in_l: vec![0.0; MAX_TRACKS],
            in_r: vec![0.0; MAX_TRACKS],
            touched: vec![false; MAX_TRACKS],
            dirty: Vec::with_capacity(MAX_TRACKS),
            bus_l: [0.0; MAX_BUSES],
            bus_r: [0.0; MAX_BUSES],
            bus_top: 0,
            key_l: [0.0; MAX_BUSES],
            key_r: [0.0; MAX_BUSES],
            auto_any: false,
            automation: Vec::new(),
            auto_vol: vec![None; MAX_TRACKS],
            auto_pan: vec![None; MAX_TRACKS],
            auto_send: vec![[None; MAX_SENDS]; MAX_TRACKS],
            auto_on: vec![false; MAX_TRACKS],
            auto_tracks: Vec::with_capacity(MAX_TRACKS),
            auto_left: 0,
            midi_out,
            midi_out_reader: Some(midi_out_reader),
            mtc: MtcGenerator::default(),
            mtc_rate: SmpteRate::Fps25,
            mtc_offset_frames: 0,
            mtc_secs: 0.0,
            mtc_out,
            mtc_out_reader: Some(mtc_out_reader),
            clock_out,
            clock_out_reader: Some(clock_out_reader),
            clock_tick: 0,
            ext_notes: Vec::with_capacity(MAX_EXT_NOTES),
            test_hz: 0.0,
            test_gain: 0.0,
            test_phase: 0.0,
        }
    }

    /// Offline rendering: the core is driven faster than real time, not by a sound card. A
    /// streamed region then waits for its disk thread instead of playing silence, and a plug-in
    /// in its own process waits for every block instead of letting a late one pass dry. Set it
    /// before the first block; chains installed later get it too.
    pub fn set_offline(&mut self, offline: bool) {
        self.offline = offline;
        if let Some(chain) = self.master_chain.as_mut() {
            chain.set_offline(offline);
        }
        for chain in self.chains.iter_mut().flatten() {
            chain.set_offline(offline);
        }
        for player in self.sf.iter_mut().flatten() {
            player.set_offline(offline);
        }
    }

    /// The output is no longer clipped at full scale. For a bounce that sets the level itself.
    pub fn keep_overs(&mut self) {
        self.ceiling = f32::MAX;
    }

    /// Tells every hosted plug-in where the song is at the first frame of this buffer: the
    /// beat, the tempo, the time signature and bar, the cycle and whether it plays. The plug-in
    /// slots carry it forward to the start of their own blocks.
    fn tell_plugins_the_song_position(&mut self) {
        let beat = self.beat.max(0.0);
        let at = self.tempo_map.position(beat);
        let clock = crate::plugin::HostPosition {
            playing: self.playing,
            recording: false,
            beat,
            seconds: self.tempo_map.seconds_at(beat),
            tempo: f64::from(self.tempo_map.tempo_at(beat)),
            sig_num: u32::from(at.num),
            sig_den: u32::from(at.den),
            bar_start: self.tempo_map.beat_of_bar(at.bar),
            bar_number: at.bar as i32,
            cycle: self.cycle,
        };
        let rate = self.sr;
        if let Some(chain) = self.master_chain.as_mut() {
            chain.set_clock(&clock, rate);
        }
        for chain in self.chains.iter_mut().flatten() {
            chain.set_clock(&clock, rate);
        }
        for player in self.sf.iter_mut().flatten() {
            player.set_host_clock(&clock, rate);
        }
    }

    /// The UI's half of the state this core publishes after every block. There is one;
    /// it is `None` once taken.
    pub fn take_state_reader(&mut self) -> Option<StateReader> {
        self.state_reader.take()
    }

    /// The app's half of the MIDI the engine sends to external instruments. There is one; it
    /// is `None` once taken.
    pub fn take_midi_out_reader(&mut self) -> Option<Consumer<MidiOutEvent>> {
        self.midi_out_reader.take()
    }

    /// The app's half of the MIDI Time Code the engine sends. There is one; it is `None` once
    /// taken.
    pub fn take_mtc_reader(&mut self) -> Option<Consumer<MtcMessage>> {
        self.mtc_out_reader.take()
    }

    /// The app's half of the MIDI Clock the engine sends. There is one; it is `None` once taken.
    pub fn take_clock_reader(&mut self) -> Option<Consumer<ClockMessage>> {
        self.clock_out_reader.take()
    }

    fn clock_send(&mut self, m: ClockMessage) {
        let _ = self.clock_out.push(m);
    }

    /// Starts the MIDI clock where the playhead is: Start at the beginning of the song, otherwise
    /// the Song Position and Continue.
    fn clock_start(&mut self) {
        if self.beat <= 1e-9 {
            self.clock_send(ClockMessage::Start);
        } else {
            self.clock_send(ClockMessage::SongPosition(song_position(self.beat)));
            self.clock_send(ClockMessage::Continue);
        }
        self.clock_tick = tick_index(self.beat);
    }

    /// The playhead jumped while the song plays: the device is told where it is now.
    fn clock_resync(&mut self) {
        self.clock_send(ClockMessage::SongPosition(song_position(self.beat)));
        self.clock_tick = tick_index(self.beat);
    }

    /// Every reader the app takes from the core, together.
    pub(crate) fn take_readers(&mut self) -> Readers {
        Readers {
            state: self.take_state_reader(),
            midi: self.take_midi_out_reader(),
            mtc: self.take_mtc_reader(),
            clock: self.take_clock_reader(),
        }
    }

    /// SMPTE frames of the playhead as MTC counts them.
    fn mtc_frames(&self) -> f64 {
        self.mtc_secs * self.mtc_rate.frames_per_second() + self.mtc_offset_frames as f64
    }

    /// The playhead moved or the tempo map changed: tell MTC receivers where it is.
    fn mtc_locate(&mut self) {
        if !self.mtc.is_on() {
            return;
        }
        self.mtc_secs = self.tempo_map.seconds_at(self.beat);
        let frames = self.mtc_frames();
        let tx = &mut self.mtc_out;
        self.mtc.locate(frames, |m| {
            let _ = tx.push(m);
        });
    }

    /// Sends a Note On or Off to the external instrument of `track`. Lost when the queue is
    /// full (nobody is listening), never blocks.
    fn send_midi(&mut self, track: u16, on: bool, pitch: u8, vel: u8, chan: u8) {
        let _ = self.midi_out.push(MidiOutEvent {
            track,
            on,
            pitch,
            vel,
            controller: false,
            value: 0,
            chan,
        });
    }

    /// A note for an external instrument starts.
    fn ext_note_on(&mut self, n: NoteEvent, live: bool) {
        let chan = self
            .ext_note_chan
            .get_mut(usize::from(n.track))
            .and_then(|c| c.get_mut(usize::from(n.pitch)))
            .filter(|_| !live)
            .map_or(0, std::mem::take);
        // A note that is still sounding is released first, as a keyboard would.
        if let Some(i) = self
            .ext_notes
            .iter()
            .position(|e| e.track == n.track && e.pitch == n.pitch && e.chan == chan)
        {
            let old = self.ext_notes.swap_remove(i);
            self.send_midi(old.track, false, old.pitch, 0, old.chan);
        }
        if self.ext_notes.len() < MAX_EXT_NOTES {
            self.ext_notes.push(ExtNote {
                track: n.track,
                pitch: n.pitch,
                end_beat: n.end_beat,
                live,
                chan,
            });
            self.send_midi(n.track, true, n.pitch, n.vel.max(1), chan);
        }
    }

    /// Releases external notes that are due: those of the timeline once their end is reached
    /// or the transport stopped, all of them when `all`.
    fn release_ext_notes(&mut self, all: bool) {
        let mut i = 0;
        while i < self.ext_notes.len() {
            let e = self.ext_notes[i];
            let due = all || (!e.live && (self.beat >= e.end_beat || !self.playing));
            if due {
                self.ext_notes.swap_remove(i);
                self.send_midi(e.track, false, e.pitch, 0, e.chan);
            } else {
                i += 1;
            }
        }
    }

    /// The device callback's size and output delay, published with the next block's state.
    pub fn set_device_info(&mut self, block_frames: u32, output_latency_us: u32) {
        self.shown.block_frames = block_frames;
        self.shown.output_latency_us = output_latency_us;
    }

    /// Sends a controller change to the external instrument of its track (once; the sustain
    /// pedal is remembered so a stop can let it up).
    fn send_control(&mut self, c: ControlEvent) {
        if !self
            .track_external
            .get(c.track as usize)
            .copied()
            .unwrap_or(false)
        {
            self.internal_control(c, true);
            return;
        }
        use prowave_instruments::{
            ARTICULATION_CONTROL, CHANNEL_CONTROL, CONTROL_OUT_CHANNEL, NOTE_OUT_CHANNEL,
        };
        let track = usize::from(c.track);
        let low = (c.value & 0x0f) as u8;
        match c.number {
            // A note's channel switch and articulation are for Pro Wave's own instruments.
            CHANNEL_CONTROL | ARTICULATION_CONTROL => return,
            NOTE_OUT_CHANNEL => {
                if let Some(chan) = self
                    .ext_note_chan
                    .get_mut(track)
                    .and_then(|t| t.get_mut(usize::from(c.value >> 8)))
                {
                    *chan = low;
                }
                return;
            }
            CONTROL_OUT_CHANNEL => {
                if let Some(chan) = self.ext_control_chan.get_mut(track) {
                    *chan = low;
                }
                return;
            }
            _ => {}
        }
        let chan = self
            .ext_control_chan
            .get_mut(track)
            .map_or(0, std::mem::take);
        if c.number == 64 {
            if let Some(down) = self.ext_sustain.get_mut(c.track as usize) {
                *down = c.value >= 64;
            }
        }
        let _ = self.midi_out.push(MidiOutEvent {
            track: c.track,
            on: false,
            pitch: c.number,
            vel: c.value.min(127) as u8,
            controller: true,
            value: c.value,
            chan,
        });
    }

    /// Lets up the sustain pedal of every external instrument it is down on.
    fn release_ext_sustain(&mut self) {
        for track in 0..self.ext_sustain.len() {
            if std::mem::replace(&mut self.ext_sustain[track], false) {
                let _ = self.midi_out.push(MidiOutEvent {
                    track: track as u16,
                    on: false,
                    pitch: 64,
                    vel: 0,
                    controller: true,
                    value: 0,
                    chan: 0,
                });
            }
        }
    }

    /// Silences timeline voices (seek, pause). Live notes keep playing until `NoteOff`.
    fn kill_voices(&mut self) {
        self.release_ext_sustain();
        self.expression.reset_song();
        for &t in &self.sf_tracks {
            if let Some(Some(player)) = self.sf.get_mut(t as usize) {
                player.release_song_pedal();
            }
        }
        for v in self.voices.iter_mut().filter(|v| !v.live) {
            v.active = false;
        }
        for n in self.sf_notes.iter_mut().filter(|n| n.active && !n.live) {
            n.released = true;
        }
        // The external instruments' timeline notes stop as well (live ones are kept).
        let mut i = 0;
        while i < self.ext_notes.len() {
            if self.ext_notes[i].live {
                i += 1;
            } else {
                let e = self.ext_notes.swap_remove(i);
                self.send_midi(e.track, false, e.pitch, 0, e.chan);
            }
        }
    }

    fn seek(&mut self, beat: f64) {
        self.beat = if beat.is_finite() { beat.max(0.0) } else { 0.0 };
        self.kill_voices();
        if self.playing {
            self.clock_resync();
        }
        self.next_note = self
            .song
            .notes
            .partition_point(|n| n.start_beat < self.beat);
        self.next_control = self.song.controls.partition_point(|c| c.beat < self.beat);
        self.cycle_wrapped = false;
        self.reposition_clips();
        self.mtc_locate();
    }

    fn reposition_clips(&mut self) {
        // Clips play in real time, so their offset is the time since the region start.
        let map = &self.tempo_map;
        let now = map.seconds_at(self.beat);
        for c in self.song.clips.iter_mut() {
            let start = map.seconds_at(c.start_beat);
            // Refresh on song/map changes and seeks. The region's end is constant
            // between these events, including while transport is stopped.
            c.end_beat = map.beat_at(start + c.len_frames as f64 / self.sr as f64);
            let since = now - start;
            c.reposition((since * self.sr as f64).round() as i64);
        }
    }

    /// A metronome click at `freq`, after the mix's latency so it lands on the beat heard.
    fn click(&mut self, freq: f32) {
        let wait = self.latency.total;
        if wait == 0 {
            self.start_click(freq);
            return;
        }
        if let Some(free) = self.click_pending.iter_mut().find(|p| p.0 == 0) {
            // A click started now is first heard on the next frame; so is one that waits.
            *free = (wait + 1, freq);
        }
    }

    fn start_click(&mut self, freq: f32) {
        self.click_remaining = (0.03 * self.sr) as u32;
        self.click_phase = 0.0;
        self.click_freq = freq;
    }

    fn smoothing_samples(&self) -> u32 {
        let sounding = self.playing
            || self.voices.iter().any(|v| v.active)
            || self.click_remaining > 0
            || self.counting
            || (self.test_hz > 0.0 && self.test_gain > 0.0);
        if sounding {
            (self.sr * 0.005).round().max(1.0) as u32
        } else {
            0
        }
    }

    fn rebuild_mix(&mut self, smooth: bool, changed_track: Option<usize>) {
        let samples = if smooth { self.smoothing_samples() } else { 0 };
        self.mix_ramp_remaining = samples;
        let any_solo = self.song.tracks.iter().any(|t| t.solo);
        for i in 0..MAX_TRACKS {
            match self.song.tracks.get(i) {
                Some(t) => {
                    // Solo affects every channel, but another channel's gain/pan
                    // target is unchanged. Preserve full immediate resets when silent.
                    // An Aux strip stays audible under solo: it carries the sends of the
                    // soloed strips (the others have no signal to send).
                    let aux = self.routes[i].bus_in > 0;
                    self.track_audible[i] = !t.mute && (!any_solo || t.solo || aux);
                    if samples > 0 && changed_track.is_some_and(|track| track != i) {
                        continue;
                    }
                    let t = t.sanitized();
                    self.set_strip_gain(
                        i,
                        self.auto_vol[i].unwrap_or(t.gain_db),
                        self.auto_pan[i].unwrap_or(t.pan),
                        samples,
                    );
                }
                None => {
                    self.track_ramp_l[i].set(1.0, 0);
                    self.track_ramp_r[i].set(1.0, 0);
                    self.track_ramp_lr[i].set(0.0, 0);
                    self.track_ramp_rl[i].set(0.0, 0);
                    self.track_audible[i] = true;
                }
            }
            if samples == 0 {
                self.next_gains(i);
            }
        }
    }

    /// Takes the next step of strip `i`'s gain ramps.
    #[inline]
    fn next_gains(&mut self, i: usize) {
        self.track_gain_l[i] = self.track_ramp_l[i].next();
        self.track_gain_r[i] = self.track_ramp_r[i].next();
        self.track_gain_lr[i] = self.track_ramp_lr[i].next();
        self.track_gain_rl[i] = self.track_ramp_rl[i].next();
    }

    /// Aims strip `i`'s left and right gains at a fader (dB) and pan, over `samples`.
    fn set_strip_gain(&mut self, i: usize, gain_db: f32, pan: f32, samples: u32) {
        let g = 10f32.powf(gain_db / 20.0);
        let [ll, rr, lr, rl] = pan_gains(g, pan, self.pan_width[i]);
        self.track_ramp_l[i].set(ll, samples);
        self.track_ramp_r[i].set(rr, samples);
        self.track_ramp_lr[i].set(lr, samples);
        self.track_ramp_rl[i].set(rl, samples);
    }

    /// Sorts the strips into plain, complex (effects or sends) and Aux after any of them changed.
    fn sort_strips(&mut self) {
        self.complex.clear();
        self.fed.clear();
        self.aux.clear();
        for i in 0..MAX_TRACKS {
            let has_chain = self.chains[i].as_ref().is_some_and(|c| !c.fx.is_empty());
            let has_pdc = self.pdc[i].as_ref().is_some_and(|p| !p.is_empty());
            let to_bus = self.routes[i].output > 0;
            self.strip_kind[i] = if self.routes[i].bus_in > 0 {
                self.aux.push(i as u16);
                2
            } else if self.routes[i].input_bus > 0 {
                self.fed.push(i as u16);
                3
            } else if has_chain || has_pdc || to_bus || self.routes[i].has_sends() {
                self.complex.push(i as u16);
                1
            } else {
                0
            };
        }
    }

    /// Runs one strip: effects, delay compensation, pre-fader sends, fader and pan,
    /// post-fader sends, and into the mix.
    #[inline]
    fn run_strip(&mut self, t: usize, out: &mut (f64, f64)) {
        let route = self.routes[t];
        let audible = self.track_audible[t];
        let (mut xl, mut xr) = (self.in_l[t], self.in_r[t]);
        self.in_l[t] = 0.0;
        self.in_r[t] = 0.0;
        // The bus an Aux strip listens to, or the bus an audio track monitors (never both).
        for bus in [route.bus_in, route.input_bus] {
            if bus > 0 {
                let b = bus as usize - 1;
                xl += self.bus_l[b];
                xr += self.bus_r[b];
            }
        }
        if !audible {
            xl = 0.0;
            xr = 0.0;
        }
        // The effects work in 32 bits.
        let (mut xl, mut xr) = (xl as f32, xr as f32);
        // With a side chain, the strip waits ahead of its effects, so that they hear it at
        // the time of the buses they listen to.
        let keyed = self.chains[t].as_ref().is_some_and(|c| c.has_side_chain());
        if keyed {
            if let Some(pdc) = self.pdc[t].as_mut() {
                (xl, xr) = pdc.delay_before(xl, xr);
            }
        }
        if let Some(chain) = self.chains[t].as_mut() {
            let tap = self.fx_tap.as_deref_mut().filter(|a| a.track as usize == t);
            (xl, xr) = run_chain(chain, tap, (xl, xr), &self.key_l, &self.key_r);
        }
        if let Some(pdc) = self.pdc[t].as_mut().filter(|_| !keyed) {
            (xl, xr) = pdc.delay_before(xl, xr);
        }
        self.pre_pk_l[t] = self.pre_pk_l[t].max(xl.abs());
        self.pre_pk_r[t] = self.pre_pk_r[t].max(xr.abs());
        let (xl, xr) = (xl as f64, xr as f64);
        if route.bus_in == 0 {
            self.run_sends(t, &route.sends, true, audible, (xl, xr), (xl, xr));
        }
        let (yl, yr) = (
            xl * self.track_gain_l[t] as f64 + xr * self.track_gain_rl[t] as f64,
            xr * self.track_gain_r[t] as f64 + xl * self.track_gain_lr[t] as f64,
        );
        if route.bus_in == 0 {
            self.run_sends(t, &route.sends, false, audible, (xl, xr), (yl, yr));
        }
        if audible {
            self.track_pk_l[t] = self.track_pk_l[t].max(yl.abs() as f32);
            self.track_pk_r[t] = self.track_pk_r[t].max(yr.abs() as f32);
        }
        // The compensation after the fader keeps running while the strip is silent, so its
        // timing is right the moment it is heard.
        let (yl, yr) = match self.pdc[t].as_mut() {
            Some(pdc) => {
                let (a, b) = pdc.delay_after(yl as f32, yr as f32);
                (a as f64, b as f64)
            }
            None => (yl, yr),
        };
        if audible {
            if route.output > 0 {
                self.bus_l[route.output as usize - 1] += yl;
                self.bus_r[route.output as usize - 1] += yr;
            } else {
                out.0 += yl;
                out.1 += yr;
            }
        }
    }

    /// One frame of a count-in: a click on each beat, then the transport starts.
    fn tick_count_in(&mut self) {
        if self.count_wait == 0 {
            if self.count_left == 0 {
                self.counting = false;
                self.start_beat = self.beat;
                self.clock_start();
                self.playing = true;
                self.mtc_locate();
                return;
            }
            self.click(1000.0);
            self.count_left -= 1;
            self.count_wait = self.count_step;
        }
        self.count_wait -= 1;
    }

    /// One frame of the live input into the strips of the tracks that monitor it.
    fn hear_input(&mut self) {
        let Some(feed) = self.input.as_mut() else {
            return;
        };
        feed.advance();
        for m in &self.monitors[..self.monitor_count] {
            let t = m.track as usize;
            if t >= MAX_TRACKS || !self.track_audible[t] {
                continue;
            }
            let l = feed.value(m.channel as usize);
            let r = if m.stereo {
                feed.value(m.channel as usize + 1)
            } else {
                l
            };
            self.in_l[t] += l as f64;
            self.in_r[t] += r as f64;
            if !self.touched[t] {
                self.touched[t] = true;
                self.dirty.push(t as u16);
            }
        }
    }

    /// The strips' signals of this sample, through their effects, faders and sends, summed.
    fn mix_strips(&mut self) -> (f64, f64) {
        let mut out = (0f64, 0f64);
        for k in 0..self.dirty.len() {
            let t = self.dirty[k] as usize;
            self.touched[t] = false;
            if self.strip_kind[t] != 0 {
                continue;
            }
            let (yl, yr) = (
                self.in_l[t] * self.track_gain_l[t] as f64
                    + self.in_r[t] * self.track_gain_rl[t] as f64,
                self.in_r[t] * self.track_gain_r[t] as f64
                    + self.in_l[t] * self.track_gain_lr[t] as f64,
            );
            self.pre_pk_l[t] = self.pre_pk_l[t].max(self.in_l[t].abs() as f32);
            self.pre_pk_r[t] = self.pre_pk_r[t].max(self.in_r[t].abs() as f32);
            self.in_l[t] = 0.0;
            self.in_r[t] = 0.0;
            out.0 += yl;
            out.1 += yr;
            self.track_pk_l[t] = self.track_pk_l[t].max(yl.abs() as f32);
            self.track_pk_r[t] = self.track_pk_r[t].max(yr.abs() as f32);
        }
        self.dirty.clear();
        for k in 0..self.complex.len() {
            self.run_strip(self.complex[k] as usize, &mut out);
        }
        for k in 0..self.fed.len() {
            self.run_strip(self.fed[k] as usize, &mut out);
        }
        for k in 0..self.aux.len() {
            self.run_strip(self.aux[k] as usize, &mut out);
        }
        if !self.aux.is_empty() || !self.fed.is_empty() || !self.complex.is_empty() {
            for (key, bus) in self.key_l.iter_mut().zip(&self.bus_l[..self.bus_top]) {
                *key = *bus as f32;
            }
            for (key, bus) in self.key_r.iter_mut().zip(&self.bus_r[..self.bus_top]) {
                *key = *bus as f32;
            }
            self.bus_l[..self.bus_top].fill(0.0);
            self.bus_r[..self.bus_top].fill(0.0);
        }
        out
    }

    /// The app counts on one return for every command that retires state; one that had nothing
    /// to replace returns [`Garbage::Nothing`], or its slot would never come back.
    fn settle_return(&mut self, owed: &mut Option<u32>) {
        if owed.take() == Some(self.trash.pushed) {
            let _ = self.trash.push(Garbage::Nothing);
        }
    }

    fn drain_commands(&mut self) {
        let mut owed = None;
        loop {
            self.settle_return(&mut owed);
            let Ok(next) = self.rx.peek() else { break };
            // Leave owning commands in the queue until their old state can be returned.
            // This is the only garbage producer; the consumer can only free more slots,
            // so the single push below is guaranteed to fit after this check.
            let retires = next.retires_state();
            if retires && self.trash.is_full() {
                break;
            }
            let Ok(cmd) = self.rx.pop() else { break };
            owed = retires.then_some(self.trash.pushed);
            match cmd {
                Command::Live(command) => self.live_command(command),
                Command::Preview(new) => {
                    if let Some(old) = std::mem::replace(&mut self.preview, new) {
                        let _ = self.trash.push(Garbage::Preview(old));
                    }
                }
                Command::PreviewGain { gain } => {
                    if let Some(preview) = self.preview.as_mut() {
                        preview.set_gain(gain);
                    }
                }
                Command::CountIn {
                    clicks,
                    beats_per_click,
                } => {
                    if self.playing {
                        continue;
                    }
                    let span = if beats_per_click.is_finite() && beats_per_click > 0.0 {
                        self.tempo_map.seconds_at(self.beat + beats_per_click)
                            - self.tempo_map.seconds_at(self.beat)
                    } else {
                        0.0
                    };
                    self.count_step = ((span * self.sr as f64).round() as u32).max(1);
                    self.count_left = clicks;
                    self.count_wait = 0;
                    self.counting = true;
                }
                Command::SetInput(feed) => {
                    let mut feed = feed;
                    if let Some(f) = feed.as_mut() {
                        f.set_output_rate(self.sr);
                    }
                    if let Some(old) = std::mem::replace(&mut self.input, feed) {
                        let _ = self.trash.push(Garbage::Input(old));
                    }
                }
                Command::SetMonitors { tracks, count } => {
                    self.monitors = tracks;
                    self.monitor_count = (count as usize).min(MAX_MONITORS);
                }
                Command::Play => {
                    self.counting = false;
                    if !self.playing {
                        self.start_beat = self.beat;
                        self.clock_start();
                    }
                    self.playing = true;
                    self.mtc_locate();
                }
                Command::Pause => {
                    self.counting = false;
                    if self.playing {
                        self.clock_send(ClockMessage::Stop);
                    }
                    self.playing = false;
                    self.kill_voices();
                    self.mtc_locate();
                }
                Command::Stop => {
                    self.counting = false;
                    if self.playing {
                        self.clock_send(ClockMessage::Stop);
                    }
                    self.playing = false;
                    let b = self.start_beat;
                    self.seek(b);
                }
                Command::SetPosition { beat } => self.seek(beat),
                Command::SetTempoMap(map) => {
                    let old = std::mem::replace(&mut self.tempo_map, map);
                    let _ = self.trash.push(Garbage::TempoMap(old));
                    self.reposition_clips();
                    // A tempo edit after the playhead leaves the time where it was.
                    if (self.tempo_map.seconds_at(self.beat) - self.mtc_secs).abs() > 0.001 {
                        self.mtc_locate();
                    }
                }
                Command::SetMtc {
                    on,
                    rate,
                    offset_frames,
                } => {
                    self.mtc.configure(on, rate);
                    self.mtc_rate = rate;
                    self.mtc_offset_frames = offset_frames;
                    self.mtc_locate();
                }
                Command::SetMetronome { on } => self.metronome = on,
                Command::SetClick { gain_db, accent } => {
                    if gain_db.is_finite() {
                        self.click_gain = 10f32.powf(gain_db.clamp(-60.0, 0.0) / 20.0);
                    }
                    self.click_accent = accent;
                }
                Command::SetTuning { a4_hz } => {
                    if a4_hz.is_finite() {
                        self.tuning_hz = a4_hz.clamp(MIN_TUNING_HZ, MAX_TUNING_HZ);
                    }
                }
                Command::SetMasterGain { linear } => {
                    if linear.is_finite() {
                        let samples = self.smoothing_samples();
                        self.master.set(linear.clamp(0.0, 2.0), samples);
                    }
                }
                Command::SetCapture(sink) => {
                    if let Some(old) = std::mem::replace(&mut self.capture, sink) {
                        let _ = self.trash.push(Garbage::Capture(Box::new(old)));
                    }
                }
                Command::SetTidegaugeTap(sink) => {
                    if let Some(old) = std::mem::replace(&mut self.tide_tap, sink) {
                        let _ = self.trash.push(Garbage::Capture(Box::new(old)));
                    }
                }
                Command::SetCycle {
                    on,
                    start_beat,
                    end_beat,
                } => {
                    self.cycle = (on
                        && start_beat.is_finite()
                        && end_beat.is_finite()
                        && start_beat >= 0.0
                        && end_beat > start_beat)
                        .then_some((start_beat, end_beat));
                }
                Command::SetTrackMix { track, mix } => {
                    if let Some(t) = self.song.tracks.get_mut(track as usize) {
                        *t = mix.sanitized();
                        self.rebuild_mix(true, Some(track as usize));
                    }
                }
                Command::NoteOn { pitch, vel, track } => {
                    self.live_note_on(pitch.min(127), vel.clamp(1, 127), track)
                }
                Command::NoteOff { pitch } => self.live_note_off(pitch, None),
                Command::NoteOffTrack { pitch, track } => self.live_note_off(pitch, Some(track)),
                Command::LiveControl {
                    track,
                    number,
                    value,
                } => {
                    // The pitch bend is event number 128 on the timeline too.
                    let c = ControlEvent {
                        beat: 0.0,
                        track,
                        number,
                        value,
                    };
                    if self
                        .track_external
                        .get(track as usize)
                        .copied()
                        .unwrap_or(false)
                    {
                        self.send_control(c);
                    } else {
                        self.internal_control(c, false);
                    }
                }
                Command::SetTrackExternal { track, external } => {
                    if let Some(slot) = self.track_external.get_mut(track as usize) {
                        let was = std::mem::replace(slot, external);
                        // Notes already out to the instrument end when the track stops using it.
                        if was && !external {
                            let mut i = 0;
                            while i < self.ext_notes.len() {
                                if self.ext_notes[i].track == track {
                                    let e = self.ext_notes.swap_remove(i);
                                    self.send_midi(e.track, false, e.pitch, 0, e.chan);
                                } else {
                                    i += 1;
                                }
                            }
                        }
                    }
                }
                Command::SetTrackPatch { track, patch } => {
                    if let Some(slot) = self.track_patch.get_mut(track as usize) {
                        *slot = patch.sanitized();
                    }
                }
                Command::SetTrackSoundFont { track, mut player } => {
                    if let Some(player) = player.as_mut() {
                        player.set_offline(self.offline);
                    }
                    let t = track as usize;
                    if t < MAX_TRACKS {
                        self.sf_stop_track(track);
                        let old = std::mem::replace(&mut self.sf[t], player);
                        if let Some(mut old) = old {
                            old.all_notes_off();
                            let _ = self.trash.push(Garbage::SoundFont(old));
                        }
                        self.sf_tracks.retain(|&x| x as usize != t);
                        if self.sf[t].is_some() {
                            self.sf_tracks.push(track);
                        }
                    } else if let Some(p) = player {
                        let _ = self.trash.push(Garbage::SoundFont(p));
                    }
                }
                Command::SetDrumPad {
                    track,
                    pad,
                    settings,
                } => {
                    if let Some(Some(player)) = self.sf.get_mut(track as usize) {
                        player.set_drum_pad(usize::from(pad), settings);
                    }
                }
                Command::SetDeepwaterParam {
                    track,
                    index,
                    value,
                } => {
                    if let Some(Some(player)) = self.sf.get_mut(track as usize) {
                        player.set_deepwater_param(usize::from(index), value);
                    }
                }
                Command::SetSamplerParams { track, params } => {
                    if let Some(Some(player)) = self.sf.get_mut(track as usize) {
                        player.set_sampler_params(params);
                    }
                }
                Command::SetInstrumentParam {
                    track,
                    index,
                    value,
                } => {
                    if let Some(Some(player)) = self.sf.get_mut(track as usize) {
                        player.set_instrument_param(usize::from(index), value);
                    }
                }
                Command::SetKitPiece {
                    track,
                    piece,
                    settings,
                } => {
                    if let Some(Some(player)) = self.sf.get_mut(track as usize) {
                        player.set_kit_piece(usize::from(piece), settings);
                    }
                }
                Command::SetKitMics { track, mics } => {
                    if let Some(Some(player)) = self.sf.get_mut(track as usize) {
                        player.set_kit_mics(mics);
                    }
                }
                Command::SetPadFx {
                    track,
                    pad,
                    slot,
                    params,
                    bypass,
                } => {
                    if let Some(Some(player)) = self.sf.get_mut(track as usize) {
                        player.set_pad_fx(usize::from(pad), usize::from(slot), params, bypass);
                    }
                }
                Command::SetSamplerSettings { track, settings } => {
                    if let Some(Some(player)) = self.sf.get_mut(track as usize) {
                        player.set_sampler_settings(settings);
                    }
                }
                Command::SetPianoParams { track, params } => {
                    if let Some(Some(player)) = self.sf.get_mut(track as usize) {
                        player.set_piano_params(params);
                    }
                }
                Command::SetInserts { mut chain, track } => {
                    let t = track as usize;
                    if t < MAX_TRACKS {
                        chain.set_offline(self.offline);
                        let old = self.chains[t].replace(chain);
                        if let Some(old) = old {
                            let _ = self.trash.push(Garbage::Chain(old));
                        }
                        self.shown.gain_reduction[t] = 0.0;
                        self.sort_strips();
                    } else {
                        let _ = self.trash.push(Garbage::Chain(chain));
                    }
                }
                Command::SetPdc { track, pdc } => {
                    let t = track as usize;
                    if t < MAX_TRACKS {
                        if let Some(old) = self.pdc[t].replace(pdc) {
                            let _ = self.trash.push(Garbage::Pdc(old));
                        }
                        self.sort_strips();
                    } else {
                        let _ = self.trash.push(Garbage::Pdc(pdc));
                    }
                }
                Command::SetMasterInserts(mut chain) => {
                    chain.set_offline(self.offline);
                    if let Some(old) = self.master_chain.replace(chain) {
                        let _ = self.trash.push(Garbage::Chain(old));
                    }
                }
                Command::SetFxBank { track, slot, bank } => {
                    let chain = if track == MASTER_TRACK {
                        self.master_chain.as_mut()
                    } else {
                        self.chains.get_mut(track as usize).and_then(|c| c.as_mut())
                    };
                    if let Some(fx) = chain.and_then(|c| c.fx.get_mut(slot as usize)) {
                        fx.set_bank(&bank);
                    }
                    let _ = self.trash.push(Garbage::Bank(bank));
                }
                Command::SetFxTap(tap) => {
                    if let Some(old) = std::mem::replace(&mut self.fx_tap, tap) {
                        let _ = self.trash.push(Garbage::FxTap(old));
                    }
                }
                Command::SetConvolver { track, slot, conv } => {
                    let chain = if track == MASTER_TRACK {
                        self.master_chain.as_mut()
                    } else {
                        self.chains.get_mut(track as usize).and_then(|c| c.as_mut())
                    };
                    let fx = chain.and_then(|c| c.fx.get_mut(slot as usize));
                    let old = match fx {
                        Some(fx) => fx.set_convolver(conv),
                        None => conv,
                    };
                    let _ = self.trash.push(Garbage::Convolver(old));
                }
                Command::SetFx {
                    track,
                    slot,
                    params,
                    bypass,
                } => {
                    let chain = if track == MASTER_TRACK {
                        self.master_chain.as_mut()
                    } else {
                        self.chains.get_mut(track as usize).and_then(|c| c.as_mut())
                    };
                    if let Some(fx) = chain.and_then(|c| c.fx.get_mut(slot as usize)) {
                        fx.set(params, bypass);
                    }
                }
                Command::SetStereoPan { track, width } => {
                    let t = usize::from(track);
                    if t < MAX_TRACKS {
                        self.pan_width[t] = width.filter(|w| w.is_finite());
                        self.auto_state.reset();
                        self.rebuild_mix(true, Some(t));
                    }
                }
                Command::SetRoute { track, route } => {
                    let t = track as usize;
                    if t < MAX_TRACKS {
                        self.routes[t] = route.sanitized();
                        self.bus_top = self.routes.iter().map(Route::top_bus).max().unwrap_or(0);
                        // A bus that nothing feeds any more must not keep its last sample.
                        self.key_l = [0.0; MAX_BUSES];
                        self.key_r = [0.0; MAX_BUSES];
                        self.sort_strips();
                        self.rebuild_mix(true, Some(t));
                    }
                }
                Command::SetAutomation(lanes) => {
                    let old = std::mem::replace(&mut self.automation, lanes);
                    let _ = self.trash.push(Garbage::Automation(old));
                    self.auto_vol.fill(None);
                    self.auto_pan.fill(None);
                    self.auto_send.fill([None; MAX_SENDS]);
                    self.auto_on.fill(false);
                    self.auto_tracks.clear();
                    // Effect parameters go back to what the user set; the lanes that are
                    // played move them again from the next block.
                    for chain in self.chains.iter_mut().flatten() {
                        chain.restore();
                    }
                    self.auto_any = self.automation.iter().any(|l| l.follow);
                    for lane in self.automation.iter().filter(|l| {
                        l.follow
                            && !matches!(l.target, AutoTarget::Fx { .. } | AutoTarget::Send { .. })
                    }) {
                        let t = lane.track as usize;
                        if t < MAX_TRACKS && !self.auto_on[t] {
                            self.auto_on[t] = true;
                            self.auto_tracks.push(lane.track);
                        }
                    }
                    self.auto_left = 0;
                    self.auto_state.reset();
                    self.rebuild_mix(true, None);
                    self.measure_latency();
                    self.measure_lanes();
                }
                Command::SetTestTone { hz, gain } => {
                    self.test_hz = if hz.is_finite() {
                        hz.clamp(0.0, self.sr * 0.45)
                    } else {
                        0.0
                    };
                    self.test_gain = if gain.is_finite() {
                        gain.clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                }
                Command::SetSong(new) => {
                    let old = std::mem::replace(&mut self.song, new);
                    let _ = self.trash.push(Garbage::Song(old));
                    self.rebuild_mix(false, None);
                    let b = self.beat;
                    self.seek(b);
                }
                Command::SetControls(controls) => {
                    let old = std::mem::replace(&mut self.song.controls, controls);
                    let _ = self.trash.push(Garbage::Controls(old));
                    self.next_control = self.song.controls.partition_point(|c| c.beat < self.beat);
                }
                Command::SetNotes(notes) => {
                    let old = std::mem::replace(&mut self.song.notes, notes);
                    let _ = self.trash.push(Garbage::Notes(old));
                    self.next_note = self
                        .song
                        .notes
                        .partition_point(|n| n.start_beat < self.beat);
                }
            }
        }
    }

    fn trigger(&mut self, n: NoteEvent) -> usize {
        if self
            .track_external
            .get(n.track as usize)
            .copied()
            .unwrap_or(false)
        {
            // An external instrument makes its own sound.
            self.ext_note_on(n, false);
            return 0;
        }
        let sf_track = n.track.min(MAX_TRACKS as u16 - 1);
        if self.sf.get(sf_track as usize).is_some_and(Option::is_some) {
            self.sf_note_on(sf_track, n.pitch, n.vel, n.end_beat, false);
            return 0;
        }
        // No free voice: steal the first one.
        let idx = self
            .voices
            .iter()
            .position(|v| !v.active)
            .unwrap_or_default();
        let track = n.track.min(MAX_TRACKS as u16 - 1);
        let chan = self.take_note_channel(track, n.pitch);
        let mut patch = self.track_patch[track as usize];
        let mut base_hz = midi_hz(n.pitch, self.tuning_hz);
        if patch.kit != Kit::None {
            (patch, base_hz) = kit_voice(&patch, n.pitch);
        }
        self.voices[idx] = Voice {
            active: true,
            releasing: false,
            phase_a: 0.0,
            phase_b: 0.0,
            base_hz,
            amp: (n.vel as f32 / 127.0) * 0.18 * patch.gain,
            env: 0.0,
            stage: 0,
            rel_step: 0.0,
            end_beat: n.end_beat,
            track,
            live: false,
            pitch: n.pitch,
            live_left: 0,
            patch,
            filter: Svf::default(),
            vibrato: 0.0,
            noise: 0x9E37_79B9 ^ (n.pitch as u32).wrapping_mul(2_654_435_761) | 1,
            pitch_env: patch.pitch_drop,
            phases: [0.0; 9],
            perc_env: if patch.voice == VoiceKind::DrawbarOrgan && patch.percussion != 0 {
                1.0
            } else {
                0.0
            },
            perc_phase: 0.0,
            perc_ratio: match patch.percussion {
                2 => 2.0,
                3 => 3.0,
                _ => 0.0,
            },
            perc_block: (-(CTRL_BLOCK as f32) / (patch.percussion_decay.max(0.02) * self.sr)).exp(),
            click_env: if patch.voice == VoiceKind::DrawbarOrgan {
                patch.key_click
            } else {
                0.0
            },
            click_block: (-(CTRL_BLOCK as f32) / (0.004 * self.sr)).exp(),
            rotor_phase: 0.0,
            leslie_amp: 1.0,
            ratio_b: 2f32.powf((patch.semi_b + patch.detune_b / 100.0) / 12.0),
            pitch_decay_block: (-(CTRL_BLOCK as f32) / (patch.pitch_decay.max(0.001) * self.sr))
                .exp(),
            ctrl_left: 0,
            dt_a: 0.0,
            dt_b: 0.0,
            filter_f: 0.0,
            filter_damping: Svf::damping(patch.resonance),
            attack_step: 1.0 / (patch.attack.max(0.001) * self.sr),
            decay_step: (1.0 - patch.sustain).max(0.0) / (patch.decay.max(0.001) * self.sr),
            chan,
            lifted: false,
            ctl_gain: 1.0,
            own_filter: false,
        };
        idx
    }

    fn live_note_on(&mut self, pitch: u8, vel: u8, track: u16) {
        if self
            .track_external
            .get(track as usize)
            .copied()
            .unwrap_or(false)
        {
            self.ext_note_on(
                NoteEvent {
                    start_beat: 0.0,
                    end_beat: f64::MAX,
                    pitch,
                    vel,
                    track,
                },
                true,
            );
            return;
        }
        let sf_track = track.min(MAX_TRACKS as u16 - 1);
        if self.sf.get(sf_track as usize).is_some_and(Option::is_some) {
            self.sf_note_on(sf_track, pitch, vel, f64::MAX, true);
            return;
        }
        let idx = self.trigger(NoteEvent {
            start_beat: 0.0,
            end_beat: f64::MAX,
            pitch,
            vel,
            track,
        });
        // Use the exact slot allocated or stolen, including same-pitch timeline voices.
        let live_left = (4.0 * self.sr) as u32;
        let v = &mut self.voices[idx];
        v.live = true;
        v.live_left = live_left;
    }

    fn live_note_off(&mut self, pitch: u8, track: Option<u16>) {
        let mut i = 0;
        while i < self.ext_notes.len() {
            let e = self.ext_notes[i];
            if e.live && e.pitch == pitch && track.is_none_or(|t| e.track == t) {
                self.ext_notes.swap_remove(i);
                self.send_midi(e.track, false, e.pitch, 0, e.chan);
            } else {
                i += 1;
            }
        }
        for v in self.voices.iter_mut().filter(|v| {
            v.active && v.live && v.pitch == pitch && track.is_none_or(|t| v.track == t)
        }) {
            v.lifted = true;
            v.releasing = !self.expression.wheels(v.track).pedal;
        }
        for n in self.sf_notes.iter_mut().filter(|n| {
            n.active && n.live && n.pitch == pitch && track.is_none_or(|t| n.track == t)
        }) {
            n.released = true;
        }
    }

    /// Starts a SoundFont note on `track`, which has a player. A note that finds no free slot
    /// is not played.
    fn sf_note_on(&mut self, track: u16, pitch: u8, vel: u8, end_beat: f64, live: bool) {
        let Some(slot) = self.sf_notes.iter().position(|n| !n.active) else {
            return;
        };
        let chan = self.take_note_channel(track, pitch);
        if let Some(Some(player)) = self.sf.get_mut(track as usize) {
            if chan == 0 {
                player.note_on(pitch, vel);
            } else {
                player.note_on_member(pitch, vel, chan, self.expression.of(track, chan));
            }
        }
        self.sf_notes[slot] = SfNote {
            active: true,
            track,
            pitch,
            end_beat,
            live,
            live_left: (4.0 * self.sr) as u32,
            released: false,
            chan,
        };
    }

    /// Ends the SoundFont notes that are due: a timeline note at its end beat (or when the
    /// transport stops), a live note on its `NoteOff` (or after the safety time).
    fn sf_release_due(&mut self) {
        for n in self.sf_notes.iter_mut().filter(|n| n.active) {
            let due = if n.live {
                n.live_left = n.live_left.saturating_sub(1);
                n.live_left == 0 || n.released
            } else {
                n.released || !self.playing || self.beat >= n.end_beat
            };
            if due {
                n.active = false;
                if let Some(Some(player)) = self.sf.get_mut(n.track as usize) {
                    player.note_off_member(n.pitch, n.chan);
                }
            }
        }
    }

    /// Stops the SoundFont notes of `track` at once (its instrument is being replaced).
    fn sf_stop_track(&mut self, track: u16) {
        for n in self
            .sf_notes
            .iter_mut()
            .filter(|n| n.active && n.track == track)
        {
            n.active = false;
        }
    }

    /// Adds one frame of every SoundFont instrument to its track's strip.
    fn sf_render(&mut self) {
        let clock = prowave_instruments::Clock {
            playing: self.playing,
            beat: self.beat,
            bpm: self.host_bpm,
            tuning_hz: self.tuning_hz,
        };
        for k in 0..self.sf_tracks.len() {
            let t = self.sf_tracks[k] as usize;
            let Some(Some(player)) = self.sf.get_mut(t) else {
                continue;
            };
            player.clock(&clock);
            let (x, y) = player.render();
            let audible = self.track_audible[t];
            if audible {
                self.in_l[t] += finite_or_zero(x) as f64;
                self.in_r[t] += finite_or_zero(y) as f64;
                if !self.touched[t] {
                    self.touched[t] = true;
                    self.dirty.push(t as u16);
                }
            }
            // A Drum Machine's pads send to the buses from their own strips. Buses above the
            // highest one a strip uses are never read (or cleared).
            for (bus, l, r) in player.pad_sends() {
                let mut x = if audible {
                    (finite_or_zero(l), finite_or_zero(r))
                } else {
                    (0.0, 0.0)
                };
                if let Some(pdc) = self.pdc[t].as_mut() {
                    x = pdc.delay_pad(bus, x.0, x.1);
                }
                let bus = usize::from(bus);
                if bus > 0 && bus <= self.bus_top {
                    self.bus_l[bus - 1] += f64::from(x.0);
                    self.bus_r[bus - 1] += f64::from(x.1);
                }
            }
        }
    }

    /// Render interleaved stereo (`out.len() == frames * 2`).
    pub fn process(&mut self, out: &mut [f32]) {
        flush_denormals();
        self.drain_commands();
        self.live_retire();
        self.tell_plugins_the_song_position();
        self.host_bpm = self.tempo_map.tempo_at(self.beat);
        let frame_secs = 1.0 / self.sr as f64;
        let (mut pk_l, mut pk_r) = (0f32, 0f32);
        for c in self.song.clips.iter_mut() {
            c.service();
        }
        self.measure_latency();
        self.measure_lanes();
        self.track_pk_l.fill(0.0);
        self.track_pk_r.fill(0.0);
        self.pre_pk_l.fill(0.0);
        self.pre_pk_r.fill(0.0);
        let (mut pre_l, mut pre_r) = (0f32, 0f32);
        if let Some(feed) = self.input.as_mut() {
            feed.trim(self.monitor_count > 0);
        }

        for frame in out.as_chunks_mut::<2>().0 {
            if self.counting {
                self.tick_count_in();
            }
            let sample_beat = self.beat;
            // Advance once per track/sample, not once per voice or overlapping audio clip.
            if self.mix_ramp_remaining > 0 {
                for i in 0..MAX_TRACKS {
                    if !self.auto_on[i] {
                        self.next_gains(i);
                    }
                }
                self.mix_ramp_remaining -= 1;
            }
            if self.auto_any {
                self.automation_tick();
            }
            let (mut l, mut r) = (0f64, 0f64);
            if self.playing {
                while let Some(c) = self.song.controls.get(self.next_control).copied() {
                    if c.beat > self.beat {
                        break;
                    }
                    self.next_control += 1;
                    self.send_control(c);
                }
                while let Some(n) = self.song.notes.get(self.next_note).copied() {
                    if n.start_beat > self.beat {
                        break;
                    }
                    self.next_note += 1;
                    if n.end_beat > self.beat && !self.live_owns(n.track) {
                        self.trigger(n);
                    }
                }
                for i in 0..self.song.clips.len() {
                    let owned = self.live_owns(self.song.clips[i].track);
                    let c = &mut self.song.clips[i];
                    // A clip of a row that plays loops is read on, unheard, to stay in time.
                    if let Some((cl, cr)) = c.tick(self.offline) {
                        let t = (c.track as usize).min(MAX_TRACKS - 1);
                        if self.track_audible[t] && !owned {
                            let edit_gain = c.envelope(sample_beat, c.end_beat);
                            self.in_l[t] += (cl * edit_gain) as f64;
                            self.in_r[t] += (cr * edit_gain) as f64;
                            if !self.touched[t] {
                                self.touched[t] = true;
                                self.dirty.push(t as u16);
                            }
                        }
                    }
                }
                self.live_tick(frame_secs);
            }
            if !self.ext_notes.is_empty() {
                self.release_ext_notes(false);
            }
            if self.monitor_count > 0 {
                self.hear_input();
            }
            if !self.sf_tracks.is_empty() {
                self.sf_release_due();
            }
            for v in self.voices.iter_mut().filter(|v| v.active) {
                let wheels = self.expression.wheels(v.track);
                if v.live {
                    v.live_left = v.live_left.saturating_sub(1);
                    if v.live_left == 0 || (v.lifted && !wheels.pedal) {
                        v.releasing = true;
                    }
                } else if (self.beat >= v.end_beat && !wheels.pedal) || !self.playing {
                    v.releasing = true;
                }
                let sr = self.sr;
                if v.releasing && v.stage != 3 {
                    v.stage = 3;
                    v.rel_step = v.env / (v.patch.release.max(0.002) * sr);
                }
                let pt = &v.patch;
                match v.stage {
                    0 => {
                        v.env += v.attack_step;
                        if v.env >= 1.0 {
                            v.env = 1.0;
                            v.stage = 1;
                        }
                    }
                    1 => {
                        v.env -= v.decay_step;
                        if v.env <= pt.sustain {
                            v.env = pt.sustain;
                            v.stage = 2;
                        }
                    }
                    2 => {}
                    _ => {
                        v.env -= v.rel_step;
                        if v.env <= 0.0 {
                            v.active = false;
                            continue;
                        }
                    }
                }
                let organ = pt.voice == VoiceKind::DrawbarOrgan;
                let shaped = pt.cutoff < 19_000.0 || pt.highpass;
                if v.ctrl_left == 0 {
                    v.ctrl_left = CTRL_BLOCK;
                    let own = self.expression.of(v.track, v.chan);
                    v.ctl_gain = wheels.gain() * own.gain();
                    v.own_filter = own.timbre < 0.0;
                    // The patch's vibrato, deepened by the modulation wheel.
                    let cents = pt.vibrato_cents + wheels.wheel * 50.0;
                    let vib = if cents != 0.0 {
                        let hz = if pt.vibrato_cents != 0.0 {
                            pt.vibrato_hz
                        } else {
                            5.0
                        };
                        v.vibrato = (v.vibrato + hz * CTRL_BLOCK as f32 / sr).fract();
                        (v.vibrato * std::f32::consts::TAU).sin() * cents / 1200.0
                    } else {
                        0.0
                    };
                    // The Leslie is an amplitude and pitch modulation of the organ; it is
                    // computed with the other control-rate values and held for the block.
                    let leslie = if organ && pt.leslie > 0 {
                        v.rotor_phase = wrap_phase(
                            v.rotor_phase + leslie_hz(pt.leslie) * CTRL_BLOCK as f32 / sr,
                        );
                        let s = (v.rotor_phase * std::f32::consts::TAU).sin();
                        v.leslie_amp = 1.0 + pt.leslie_depth * 0.25 * s;
                        pt.leslie_depth * 12.0 * s / 1200.0
                    } else {
                        v.leslie_amp = 1.0;
                        0.0
                    };
                    // Percussion and key click fade out; at control rate that is smooth.
                    v.perc_env *= v.perc_block;
                    v.click_env *= v.click_block;
                    if v.perc_env < 1e-6 {
                        v.perc_env = 0.0;
                    }
                    if v.click_env < 1e-6 {
                        v.click_env = 0.0;
                    }
                    let bend = v.pitch_env / 12.0 + vib + leslie + (wheels.bend + own.bend) / 12.0;
                    let mul = if bend == 0.0 { 1.0 } else { 2f32.powf(bend) };
                    if pt.pitch_drop != 0.0 {
                        v.pitch_env *= v.pitch_decay_block;
                    }
                    v.dt_a = v.base_hz * mul / sr;
                    v.dt_b = v.dt_a * v.ratio_b;
                    if !organ && (shaped || v.own_filter) {
                        let base = if shaped {
                            pt.cutoff
                        } else {
                            pt.cutoff.min(19_000.0)
                        };
                        let fc = if pt.filter_env == 0.0 {
                            base
                        } else {
                            base * 2f32.powf(pt.filter_env * v.env * 4.0)
                        } * own.cutoff();
                        v.filter_f =
                            Svf::coefficient(fc, sr).min(Svf::max_coefficient(v.filter_damping));
                    }
                }
                v.ctrl_left -= 1;
                let filtered = !organ && (shaped || v.own_filter);
                let (dt_a, dt_b) = (v.dt_a, v.dt_b);
                v.phase_a = wrap_phase(v.phase_a + dt_a);
                v.phase_b = wrap_phase(v.phase_b + dt_b);
                let mut x = if organ {
                    // Nine sine drawbars at their harmonic ratios.
                    let mut sum = 0.0;
                    for (i, phase) in v.phases.iter_mut().enumerate() {
                        *phase = wrap_phase(*phase + dt_a * DRAWBAR_RATIOS[i]);
                        sum += (*phase * std::f32::consts::TAU).sin()
                            * (pt.drawbars[i].min(8) as f32 / 8.0);
                    }
                    let mut x = sum * 0.2;
                    if v.perc_env > 0.0 {
                        v.perc_phase = wrap_phase(v.perc_phase + dt_a * v.perc_ratio);
                        x += (v.perc_phase * std::f32::consts::TAU).sin()
                            * v.perc_env
                            * pt.percussion_level;
                    }
                    if v.click_env > 0.0 {
                        v.noise ^= v.noise << 13;
                        v.noise ^= v.noise >> 17;
                        v.noise ^= v.noise << 5;
                        x += ((v.noise as f32 / u32::MAX as f32) * 2.0 - 1.0) * v.click_env * 0.3;
                    }
                    x * v.leslie_amp
                } else {
                    let mut x = osc(pt.wave_a, v.phase_a, dt_a, pt.pulse_width) * pt.level_a
                        + osc(pt.wave_b, v.phase_b, dt_b, pt.pulse_width) * pt.level_b;
                    if pt.noise > 0.0 {
                        v.noise ^= v.noise << 13;
                        v.noise ^= v.noise >> 17;
                        v.noise ^= v.noise << 5;
                        x += ((v.noise as f32 / u32::MAX as f32) * 2.0 - 1.0) * pt.noise;
                    }
                    x
                };
                if filtered {
                    let (low, high) = v.filter.tick(x, v.filter_f, v.filter_damping);
                    x = if pt.highpass { high } else { low };
                }
                // Last line of defence: a voice that ever goes NaN or infinite is silenced for
                // that sample and its filter reset, instead of poisoning the mix and meters.
                if !x.is_finite() {
                    v.filter = Svf::default();
                    x = 0.0;
                }
                let t = v.track as usize;
                if self.track_audible[t] {
                    let x = finite_or_zero(x * v.amp * v.env * v.ctl_gain);
                    self.in_l[t] += x as f64;
                    self.in_r[t] += x as f64;
                    if !self.touched[t] {
                        self.touched[t] = true;
                        self.dirty.push(t as u16);
                    }
                }
            }
            self.sf_render();
            let (ml, mr) = self.mix_strips();
            l += ml;
            r += mr;
            if self.test_hz > 0.0 {
                self.test_phase += self.test_hz / self.sr;
                if self.test_phase >= 1.0 {
                    self.test_phase -= 1.0;
                }
                let t = (self.test_phase * std::f32::consts::TAU).sin() * self.test_gain;
                l += t as f64;
                r += t as f64;
            }
            for k in 0..self.click_pending.len() {
                let (left, freq) = self.click_pending[k];
                if left > 0 {
                    self.click_pending[k].0 = left - 1;
                    if left == 1 {
                        self.start_click(freq);
                    }
                }
            }
            if self.click_remaining > 0 {
                self.click_remaining -= 1;
                self.click_phase += self.click_freq / self.sr;
                let env = self.click_remaining as f32 / (0.03 * self.sr);
                let c = (self.click_phase * std::f32::consts::TAU).sin() * env * self.click_gain;
                l += c as f64;
                r += c as f64;
            }
            // The master effects: the whole mix goes through them, before the master fader.
            if let Some(chain) = self.master_chain.as_mut() {
                (l, r) = {
                    let tap = self
                        .fx_tap
                        .as_deref_mut()
                        .filter(|a| a.track == MASTER_TRACK);
                    let x = (finite_or_zero(l as f32), finite_or_zero(r as f32));
                    let (cl, cr) = run_chain(chain, tap, x, &self.key_l, &self.key_r);
                    (f64::from(cl), f64::from(cr))
                };
            }
            (l, r) = self.live_remix(l, r);
            (l, r) = self.preview_mix(l, r);
            pre_l = pre_l.max(finite_or_zero(l as f32).abs());
            pre_r = pre_r.max(finite_or_zero(r as f32).abs());
            let master = self.master.next() as f64;
            // `clamp` lets NaN through, so a non-finite sum becomes silence first.
            let l = finite_or_zero((l * master) as f32).clamp(-self.ceiling, self.ceiling);
            let r = finite_or_zero((r * master) as f32).clamp(-self.ceiling, self.ceiling);
            pk_l = pk_l.max(l.abs());
            pk_r = pk_r.max(r.abs());
            frame[0] = l;
            frame[1] = r;
            // A bounce gets exactly what is heard: the mix after the master effects and fader.
            if let Some(capture) = self.capture.as_mut() {
                if capture.frames.push([l, r]).is_err() {
                    capture.dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
            if let Some(tap) = self.tide_tap.as_mut() {
                if tap.frames.push([l, r]).is_err() {
                    tap.dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
            // Render events at the current sample position, then advance to the next one.
            if self.playing {
                let prev = self.beat;
                self.beat = self.tempo_map.advance(prev, frame_secs);
                if self.mtc.is_on() {
                    self.mtc_secs += frame_secs;
                    let frames = self.mtc_frames();
                    let tx = &mut self.mtc_out;
                    self.mtc.tick(frames, |m| {
                        let _ = tx.push(m);
                    });
                }
                if let Some((s, e)) = self.cycle {
                    if self.beat >= e {
                        let start = self.tempo_map.seconds_at(s);
                        let end = self.tempo_map.seconds_at(e);
                        let duration = end - start;
                        if duration > 0.0 {
                            let excess = self.tempo_map.seconds_at(self.beat) - end;
                            let wrapped =
                                self.tempo_map.beat_at(start + excess.rem_euclid(duration));
                            self.seek(wrapped);
                            self.cycle_wrapped = true;
                            // A fractional-sample wrap must still trigger notes at cycle start.
                            self.next_note = self.song.notes.partition_point(|n| n.start_beat < s);
                            self.next_control = self.song.controls.partition_point(|c| c.beat < s);
                        }
                    }
                }
                // MIDI Clock: a Timing Clock message for every 1/24 of a beat the playhead crosses
                // (a jump is resynced by `seek`).
                let now = tick_index(self.beat);
                let mut sent = 0;
                while self.clock_tick < now && sent < 24 {
                    self.clock_tick += 1;
                    sent += 1;
                    self.clock_send(ClockMessage::Tick);
                }
                if self.clock_tick < now {
                    self.clock_tick = now;
                }
                if self.metronome {
                    let (a, b) = (
                        self.tempo_map.position(prev),
                        self.tempo_map.position(self.beat),
                    );
                    if (a.bar, a.beat) != (b.bar, b.beat) {
                        let freq = if b.beat == 0 && self.click_accent {
                            1500.0
                        } else {
                            1000.0
                        };
                        self.click(freq);
                    }
                }
            }
        }
        let mut underruns = 0;
        for c in self.song.clips.iter_mut() {
            underruns += std::mem::take(&mut c.underruns).min(1);
        }
        if underruns > 0 {
            self.shared
                .underruns
                .fetch_add(underruns, Ordering::Relaxed);
        }
        let shown = &mut self.shown;
        shown.position_beats = self.beat;
        shown.playing = self.playing;
        // Peak with simple decay so the UI meter does not flicker between callbacks.
        let (ol, or) = shown.peaks;
        shown.peaks = (decayed_peak(pk_l, ol), decayed_peak(pk_r, or));
        for (t, (l, r)) in shown.track_peaks.iter_mut().enumerate() {
            *l = decayed_peak(self.track_pk_l[t], *l);
            *r = decayed_peak(self.track_pk_r[t], *r);
        }
        for (t, (l, r)) in shown.pre_peaks.iter_mut().enumerate() {
            *l = decayed_peak(self.pre_pk_l[t], *l);
            *r = decayed_peak(self.pre_pk_r[t], *r);
        }
        let (ol, or) = shown.master_pre_peaks;
        shown.master_pre_peaks = (decayed_peak(pre_l, ol), decayed_peak(pre_r, or));
        for &t in self
            .complex
            .iter()
            .chain(self.fed.iter())
            .chain(self.aux.iter())
        {
            let t = t as usize;
            shown.gain_reduction[t] = self.chains[t].as_ref().map_or(0.0, |c| c.reduction_db());
            shown.fx_input[t] = self.chains[t].as_ref().map_or(0.0, |c| c.input_level());
            shown.pitch[t] = self.chains[t]
                .as_ref()
                .map_or([f32::NAN; 3], |c| c.pitch_reading());
        }
        shown.master_reduction = self.master_chain.as_ref().map_or(0.0, |c| c.reduction_db());
        shown.master_fx_input = self.master_chain.as_ref().map_or(0.0, |c| c.input_level());
        *self.state.input() = *shown;
        self.state.publish();
    }
}

/// Treats the smallest floating-point numbers as zero on this thread. A decaying reverb or filter
/// tail would otherwise reach them, where every operation can take many times as long, and nobody
/// can hear them. Other processors keep their usual behaviour.
#[inline]
fn flush_denormals() {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: only sets the flush-to-zero and denormals-are-zero bits of this thread's control word.
    #[allow(deprecated)]
    unsafe {
        use std::arch::x86_64::{_mm_getcsr, _mm_setcsr};
        _mm_setcsr(_mm_getcsr() | 0x8040);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn denormals_become_zero_on_the_audio_thread() {
        use std::hint::black_box;
        // Its own thread: the setting belongs to the thread and stays on it.
        let thread = std::thread::spawn(|| {
            let tiny = black_box(1e-40f32);
            assert!(tiny * black_box(1.0) != 0.0, "a denormal before");
            flush_denormals();
            assert_eq!(tiny * black_box(1.0), 0.0, "zero after");
        });
        assert!(thread.join().is_ok());
    }

    fn rig() -> (EngineCore, Producer<Command>, StateReader) {
        let (tx, rx) = rtrb::RingBuffer::new(64);
        let (gtx, _grx) = rtrb::RingBuffer::new(8);
        let mut core = EngineCore::new(48_000, rx, gtx, Arc::new(Shared::new()));
        let Some(state) = core.take_state_reader() else {
            panic!("one reader");
        };
        (core, tx, state)
    }

    fn note(start: f64, end: f64) -> NoteEvent {
        NoteEvent {
            start_beat: start,
            end_beat: end,
            pitch: 69,
            vel: 100,
            track: 0,
        }
    }

    #[test]
    fn clip_fade_timing_refreshes_after_tempo_and_song_changes_without_allocating() {
        let (mut core, mut tx, _) = rig();
        let (mut producer, consumer) = rtrb::RingBuffer::new(8);
        let clip = AudioClip::new(
            0,
            4.0,
            48_000,
            ClipEdit {
                fade_out_beats: 1.0,
                fade_curve: FadeCurve::Linear,
                ..ClipEdit::default()
            },
            consumer,
            Arc::new(ClipShared::default()),
        );
        let song = Song::new(vec![], vec![TrackMix::default()]).with_clips(vec![clip]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());

        for (bpm, expected_end, expected_sample) in
            [(120.0, 6.0, 0.8), (60.0, 5.0, 0.4), (180.0, 7.0, 0.8)]
        {
            assert!(tx
                .push(Command::SetTempoMap(Box::new(TempoMap::constant(
                    bpm,
                    (4, 4)
                ))))
                .is_ok());
            assert!(tx.push(Command::SetPosition { beat: 4.5 }).is_ok());
            assert!(tx.push(Command::Play).is_ok());
            assert_no_alloc::assert_no_alloc(|| core.process(&mut []));
            let clip = &core.song.clips[0];
            assert!((clip.end_beat - expected_end).abs() < 1e-12);
            assert!(producer
                .push(Block {
                    gen: clip.gen,
                    start: clip.pos as u64,
                    frames: 1024,
                    data: [1.0; 2048],
                })
                .is_ok());
            let mut out = [0.0; 2];
            assert_no_alloc::assert_no_alloc(|| core.process(&mut out));
            assert!(out.iter().all(|s| (*s - expected_sample).abs() < 1e-6));
        }

        let (_producer, consumer) = rtrb::RingBuffer::new(8);
        let replacement = AudioClip::new(
            0,
            8.0,
            96_000,
            ClipEdit::default(),
            consumer,
            Arc::new(ClipShared::default()),
        );
        assert!(tx
            .push(Command::SetSong(Box::new(
                Song::default().with_clips(vec![replacement]),
            )))
            .is_ok());
        assert_no_alloc::assert_no_alloc(|| core.process(&mut []));
        assert!((core.song.clips[0].end_beat - 14.0).abs() < 1e-12);
    }

    #[test]
    fn fade_curves_preserve_reference_gain_inside_outside_and_overlapping_fades() {
        let (_producer, consumer) = rtrb::RingBuffer::new(8);
        let mut clip = AudioClip::new(
            0,
            0.0,
            96_000,
            ClipEdit::default(),
            consumer,
            Arc::new(ClipShared::default()),
        );
        for curve in [FadeCurve::Linear, FadeCurve::EqualPower, FadeCurve::SCurve] {
            for duration in [1.0, 3.0] {
                clip.edit.fade_curve = curve;
                clip.edit.fade_in_beats = duration;
                clip.edit.fade_out_beats = duration;
                for beat in [-1.0_f64, 0.0, 0.5, 1.0, 2.0, 3.0, 3.5, 4.0, 5.0] {
                    let reference = |x: f64| {
                        let x = x.clamp(0.0, 1.0);
                        match curve {
                            FadeCurve::Linear => x as f32,
                            FadeCurve::EqualPower => (x * std::f64::consts::FRAC_PI_2).sin() as f32,
                            FadeCurve::SCurve => (x * x * (3.0 - 2.0 * x)) as f32,
                        }
                    };
                    let expected = reference(beat / duration) * reference((4.0 - beat) / duration);
                    assert_eq!(clip.envelope(beat, 4.0), expected);
                }
            }
        }
    }

    #[test]
    fn single_channel_mix_updates_match_full_rebuild_without_allocating() {
        let (mut changed, mut changed_tx, _) = rig();
        let (mut reference, mut reference_tx, _) = rig();
        for tx in [&mut changed_tx, &mut reference_tx] {
            assert!(tx
                .push(Command::SetSong(Box::new(Song::new(
                    vec![],
                    vec![TrackMix::default(); 2],
                ))))
                .is_ok());
            for (track, pitch) in [(0, 60), (1, 67)] {
                assert!(tx
                    .push(Command::NoteOn {
                        track,
                        pitch,
                        vel: 80
                    })
                    .is_ok());
            }
        }
        let mut actual = [0.0; 128];
        let mut expected = [0.0; 128];
        changed.process(&mut actual);
        reference.process(&mut expected);
        assert_eq!(actual, expected);

        for (track, gain_db, pan, mute, solo) in [
            (0, -6.0, -0.5, false, false),
            (1, -9.0, 0.75, false, true),
            (0, -3.0, 0.5, true, false),
            (1, 0.0, 0.0, false, false),
        ] {
            let mix = TrackMix {
                gain_db,
                pan,
                mute,
                solo,
            };
            assert!(changed_tx.push(Command::SetTrackMix { track, mix }).is_ok());
            reference.song.tracks[track as usize] = mix;
            reference.rebuild_mix(true, None);
            // Retarget while earlier 240-sample ramps are still running.
            for _ in 0..2 {
                assert_no_alloc::assert_no_alloc(|| changed.process(&mut actual));
                assert_no_alloc::assert_no_alloc(|| reference.process(&mut expected));
                assert_eq!(actual, expected);
                assert_eq!(changed.track_audible, reference.track_audible);
            }
        }

        // A silent edit must still complete every pending ramp immediately.
        for core in [&mut changed, &mut reference] {
            for voice in &mut core.voices {
                voice.active = false;
            }
        }
        let mix = TrackMix::default();
        assert!(changed_tx
            .push(Command::SetTrackMix { track: 0, mix })
            .is_ok());
        reference.song.tracks[0] = mix;
        reference.rebuild_mix(false, None);
        assert_no_alloc::assert_no_alloc(|| changed.process(&mut []));
        assert_eq!(changed.track_gain_l, reference.track_gain_l);
        assert_eq!(changed.track_gain_r, reference.track_gain_r);
    }

    #[test]
    fn full_garbage_queue_defers_state_in_order_and_does_not_allocate() {
        let (mut tx, rx) = rtrb::RingBuffer::new(8);
        let (gtx, mut grx) = rtrb::RingBuffer::new(1);
        let shared = Arc::new(Shared::new());
        let mut e = EngineCore::new(48_000, rx, gtx, shared);
        let commands = [
            Command::SetSong(Box::new(Song::new(vec![note(0.0, 1.0)], vec![]))),
            Command::SetNotes(vec![note(2.0, 3.0)]),
            Command::SetTempoMap(Box::new(TempoMap::constant(90.0, (6, 8)))),
            Command::SetSong(Box::new(Song::new(vec![note(4.0, 5.0)], vec![]))),
            Command::Play,
        ];
        for cmd in commands {
            assert!(tx.push(cmd).is_ok());
        }
        let mut buf = [0.0; 256];
        for remaining in [4, 3, 2, 0] {
            assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
            assert_eq!(e.rx.slots(), remaining);
            assert!(buf.iter().all(|s| s.is_finite()));
            if remaining > 0 {
                // Repeated callbacks must neither consume nor destroy the blocked command.
                assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
                assert_eq!(e.rx.slots(), remaining);
                assert!(!e.playing);
            }
            assert!(grx.pop().is_ok()); // reclamation outside the audio callback
        }
        assert!(e.playing);
        assert_eq!(e.song.notes[0].start_beat, 4.0);
    }

    #[test]
    fn one_second_of_silence_is_finite_and_zero() {
        let (mut e, _tx, _s) = rig();
        let mut buf = vec![1.0f32; 48_000 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite() && *x == 0.0));
    }

    #[test]
    fn invalid_public_parameters_cannot_poison_the_mix_or_transport() {
        let (mut e, mut tx, _) = rig();
        let tracks = vec![
            TrackMix {
                gain_db: f32::NAN,
                pan: f32::INFINITY,
                ..TrackMix::default()
            },
            TrackMix::default(),
        ];
        let song = Song::new(
            vec![
                note(0.0, 1.0),
                NoteEvent {
                    track: 1,
                    ..note(0.0, 1.0)
                },
            ],
            tracks,
        );
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx
            .push(Command::SetTrackPatch {
                track: 0,
                patch: SynthPatch {
                    gain: f32::INFINITY,
                    semi_b: f32::MAX,
                    ..SynthPatch::default()
                },
            })
            .is_ok());
        assert!(tx
            .push(Command::SetTestTone {
                hz: f32::NAN,
                gain: f32::NAN
            })
            .is_ok());
        assert!(tx
            .push(Command::SetPosition {
                beat: f64::INFINITY
            })
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = [0.0; 1024];
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        assert!(buf.iter().all(|x| x.is_finite()));
        assert!(buf.iter().any(|x| x.abs() > 0.0));
        assert!(e.beat.is_finite());
    }

    #[test]
    fn transport_advances_one_beat_per_half_second_at_120() {
        let (mut e, mut tx, mut s) = rig();
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 24_000 * 2];
        e.process(&mut buf);
        assert!(
            (s.read().position_beats - 1.0).abs() < 1e-3,
            "{}",
            s.read().position_beats
        );
        assert!(s.read().playing);
    }

    #[test]
    fn stop_returns_to_start_position() {
        let (mut e, mut tx, mut s) = rig();
        assert!(tx.push(Command::SetPosition { beat: 8.0 }).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4800 * 2];
        e.process(&mut buf);
        assert!(s.read().position_beats > 8.0);
        assert!(tx.push(Command::Stop).is_ok());
        e.process(&mut buf);
        assert_eq!(s.read().position_beats, 8.0);
    }

    #[test]
    fn note_makes_sound_and_never_nan() {
        let (mut e, mut tx, _s) = rig();
        let song = Song::new(
            vec![note(0.0, 1.0), note(0.5, 2.0)],
            vec![TrackMix::default()],
        );
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 48_000 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
        assert!(buf.iter().any(|x| x.abs() > 0.01));
    }

    /// A core with a garbage queue the test can read (to see the instruments it retires).
    fn rig_with_garbage() -> (EngineCore, Producer<Command>, rtrb::Consumer<Garbage>) {
        let (tx, rx) = rtrb::RingBuffer::new(64);
        let (gtx, grx) = rtrb::RingBuffer::new(8);
        let core = EngineCore::new(48_000, rx, gtx, Arc::new(Shared::new()));
        (core, tx, grx)
    }

    fn sine_player(sr: f32) -> Box<SfPlayer> {
        let Ok(bank) =
            crate::soundfont::SoundFontBank::load(&crate::soundfont::test_font::sine_font())
        else {
            panic!("the test SoundFont loads");
        };
        let Some(preset) = bank.presets().first().cloned() else {
            panic!("a preset");
        };
        let Ok(player) = SfPlayer::new(&bank, &preset, sr) else {
            panic!("a player");
        };
        Box::new(player)
    }

    #[test]
    fn a_soundfont_track_plays_its_notes_through_its_strip_and_ends_them() {
        let (mut e, mut tx, mut s) = rig();
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(sine_player(48_000.0)),
            })
            .is_ok());
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![note(0.0, 1.0)],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        // 120 BPM: one beat is half a second. The note lasts one beat.
        let mut buf = vec![0.0f32; 48_000 * 2 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
        let first_half_second: f32 = buf[..48_000 * 2 / 2].iter().map(|x| x.abs()).sum();
        assert!(
            first_half_second > 1.0,
            "the note sounds: {first_half_second}"
        );
        assert!(s.read().track_peaks(0).0 > 0.01, "the track's meter moves");
    }

    #[test]
    fn a_deepwater_track_plays_a_low_note_and_takes_new_settings_while_playing() {
        use crate::deepwater::{Deepwater, DeepwaterSpec, DEEPWATER_LEVEL};
        let (mut e, mut tx, mut s) = rig();
        let (voice, problems) = Deepwater::new(&DeepwaterSpec::default(), 48_000);
        assert!(problems.is_empty());
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(Box::new(SfPlayer::deepwater(voice))),
            })
            .is_ok());
        assert!(tx
            .push(Command::NoteOn {
                pitch: 36,
                vel: 127,
                track: 0
            })
            .is_ok());
        let mut buf = vec![0.0f32; 24_000 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
        let loud: f32 = buf.iter().map(|x| x.abs()).sum();
        assert!(loud > 5.0, "the bass sounds: {loud}");
        assert!(s.read().track_peaks(0).0 > 0.01, "the track's meter moves");
        // The level drops 40 dB while it rings; a track with no Deepwater ignores the command.
        for track in [0, 7] {
            assert!(tx
                .push(Command::SetDeepwaterParam {
                    track,
                    index: DEEPWATER_LEVEL as u16,
                    value: -46.0,
                })
                .is_ok());
        }
        e.process(&mut buf);
        let quiet: f32 = buf.iter().map(|x| x.abs()).sum();
        assert!(quiet < loud * 0.1, "quieter: {quiet} vs {loud}");
    }

    /// A player for one of `prowave_instruments`, with its starting settings.
    fn instrument_player(kind: prowave_instruments::Kind) -> Box<SfPlayer> {
        let settings = prowave_instruments::defaults(kind);
        let instrument = prowave_instruments::create(kind, &settings, None, 48_000.0);
        Box::new(SfPlayer::instrument(instrument))
    }

    #[test]
    fn every_software_instrument_plays_on_its_track_without_allocating() {
        for kind in prowave_instruments::Kind::ALL {
            let (mut e, mut tx, mut s) = rig();
            assert!(tx
                .push(Command::SetTrackSoundFont {
                    track: 0,
                    player: Some(instrument_player(kind)),
                })
                .is_ok());
            assert!(tx
                .push(Command::SetSong(Box::new(Song::new(
                    vec![note(0.0, 2.0), note(0.5, 1.0)],
                    vec![TrackMix::default()]
                ))))
                .is_ok());
            assert!(tx.push(Command::Play).is_ok());
            assert!(tx
                .push(Command::NoteOn {
                    pitch: 48,
                    vel: 100,
                    track: 0
                })
                .is_ok());
            assert!(tx
                .push(Command::SetInstrumentParam {
                    track: 0,
                    index: 1,
                    value: 1.0,
                })
                .is_ok());
            // A track with another instrument ignores it.
            assert!(tx
                .push(Command::SetInstrumentParam {
                    track: 7,
                    index: 1,
                    value: 1.0,
                })
                .is_ok());
            let mut buf = vec![0.0f32; 24_000 * 2];
            assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
            assert!(buf.iter().all(|x| x.is_finite()), "{}", kind.name());
            assert!(
                s.read().track_peaks(0).0 > 0.005,
                "{} is heard",
                kind.name()
            );
        }
    }

    #[test]
    fn region_controllers_reach_a_software_instrument_before_the_note_they_start_with() {
        use prowave_instruments::{Kind, CHANNEL_CONTROL};
        // Studio Strings in channel mode: channel 5 is pizzicato, which dies away.
        let tail = |channel: Option<u16>| {
            let (mut e, mut tx, _s) = rig();
            let mut player = instrument_player(Kind::Strings);
            let mode = prowave_instruments::params(Kind::Strings)
                .iter()
                .position(|p| p.name == "Switching");
            player.set_instrument_param(mode.unwrap_or_default(), 1.0);
            assert!(tx
                .push(Command::SetTrackSoundFont {
                    track: 0,
                    player: Some(player),
                })
                .is_ok());
            assert!(tx
                .push(Command::SetSong(Box::new(Song::new(
                    vec![note(0.0, 8.0)],
                    vec![TrackMix::default()]
                ))))
                .is_ok());
            let controls = channel.map(|value| ControlEvent {
                beat: 0.0,
                track: 0,
                number: CHANNEL_CONTROL,
                value,
            });
            assert!(tx
                .push(Command::set_controls(controls.into_iter().collect()))
                .is_ok());
            assert!(tx.push(Command::Play).is_ok());
            let mut buf = vec![0.0f32; 48_000 * 2 * 2];
            assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
            buf[48_000 * 2..].iter().map(|x| x.abs()).sum::<f32>()
        };
        let sustained = tail(None);
        let plucked = tail(Some(4));
        assert!(plucked < sustained * 0.2, "{plucked} vs {sustained}");
    }

    #[test]
    fn a_drum_machine_track_plays_its_pads_and_takes_new_pad_settings_while_playing() {
        use crate::drum_machine::{default_kit, DrumMachine, PadKind};
        let (mut e, mut tx, mut s) = rig();
        let machine = DrumMachine::new(default_kit(), std::array::from_fn(|_| None), 48_000.0);
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(Box::new(SfPlayer::drum_machine(machine))),
            })
            .is_ok());
        // The test song's note is middle C (60): no pad. Live notes on the kick's key sound.
        assert!(tx
            .push(Command::NoteOn {
                pitch: 36,
                vel: 127,
                track: 0
            })
            .is_ok());
        let mut buf = vec![0.0f32; 24_000 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
        let heard: f32 = buf.iter().map(|x| x.abs()).sum();
        assert!(heard > 5.0, "the kick sounds: {heard}");
        assert!(s.read().track_peaks(0).0 > 0.01, "the track's meter moves");
        // A pad changes kind while it plays; a track with no drum machine ignores the command.
        let mut pad = PadKind::Clap.settings();
        pad.level_db = -3.0;
        assert!(tx
            .push(Command::SetDrumPad {
                track: 0,
                pad: 0,
                settings: pad
            })
            .is_ok());
        assert!(tx
            .push(Command::SetDrumPad {
                track: 7,
                pad: 0,
                settings: pad
            })
            .is_ok());
        assert!(tx
            .push(Command::NoteOn {
                pitch: 36,
                vel: 100,
                track: 0
            })
            .is_ok());
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn an_acoustic_kit_track_plays_and_its_microphones_move_while_it_plays() {
        use crate::drumkit::{AcousticKit, KitPreset, KitSettings};
        let (mut e, mut tx, mut s) = rig();
        let kit = AcousticKit::new(&KitSettings::default(), 48_000.0);
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(Box::new(SfPlayer::acoustic_kit(kit))),
            })
            .is_ok());
        assert!(tx
            .push(Command::NoteOn {
                pitch: 38,
                vel: 110,
                track: 0
            })
            .is_ok());
        let mut buf = vec![0.0f32; 4_800 * 2];
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        assert!(s.read().track_peaks(0).0 > 0.02);
        let rock = KitPreset::Rock.settings();
        let mut mics = rock.mics;
        mics.close_db = -60.0;
        mics.overhead_db = -60.0;
        mics.room_db = -60.0;
        mics.bleed_db = -60.0;
        assert!(tx.push(Command::SetKitMics { track: 0, mics }).is_ok());
        assert!(tx
            .push(Command::SetKitPiece {
                track: 0,
                piece: 1,
                settings: rock.pieces[1],
            })
            .is_ok());
        assert_no_alloc::assert_no_alloc(|| {
            e.process(&mut buf);
            e.process(&mut buf);
        });
        assert!(
            buf.iter().all(|x| x.abs() < 1e-4),
            "every mic down is silence"
        );
    }

    #[test]
    fn a_drum_pad_sends_from_its_own_strip_to_an_aux_and_its_inserts_take_new_settings() {
        use crate::drum_machine::{default_kit, DrumMachine, PadSend};
        use crate::fx::{Chain, Fx, FxKind};
        let play = |send: f32, track_muted: bool| {
            let (mut e, mut tx, mut s) = rig();
            let mut kit = default_kit();
            kit[0].sends[0] = PadSend {
                bus: 2,
                level: send,
            };
            let mut machine = DrumMachine::new(kit, std::array::from_fn(|_| None), 48_000.0);
            machine.set_chain(
                0,
                Some(Box::new(Chain::new(vec![Fx::new(
                    FxKind::ChannelEq,
                    FxKind::ChannelEq.defaults(),
                    false,
                    48_000.0,
                )]))),
            );
            let mut mixes = vec![TrackMix::default(), TrackMix::default()];
            mixes[0].mute = track_muted;
            let song = Song::new(vec![], mixes);
            assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
            assert!(tx
                .push(Command::SetTrackSoundFont {
                    track: 0,
                    player: Some(Box::new(SfPlayer::drum_machine(machine))),
                })
                .is_ok());
            let aux = Route {
                bus_in: 2,
                ..Route::default()
            };
            assert!(tx
                .push(Command::SetRoute {
                    track: 1,
                    route: aux
                })
                .is_ok());
            assert!(tx
                .push(Command::SetPadFx {
                    track: 0,
                    pad: 0,
                    slot: 0,
                    params: FxKind::ChannelEq.defaults(),
                    bypass: true,
                })
                .is_ok());
            assert!(tx
                .push(Command::NoteOn {
                    pitch: 36,
                    vel: 127,
                    track: 0
                })
                .is_ok());
            let mut buf = vec![0.0f32; 4_800 * 2];
            assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
            let (l, r) = s.read().track_peaks(1);
            l.max(r)
        };
        assert!(play(0.7, false) > 0.05, "the aux hears the pad");
        assert!(play(0.0, false) < 1e-6, "nothing without the send");
        assert!(play(0.7, true) < 1e-6, "a muted track sends nothing");
    }

    #[test]
    fn a_live_pitch_bend_changes_a_soundfont_note_and_other_controllers_are_accepted() {
        let crossings = |bend: Option<u16>| {
            let (mut e, mut tx, _s) = rig();
            assert!(tx
                .push(Command::SetSong(Box::new(Song::new(
                    vec![],
                    vec![TrackMix::default()]
                ))))
                .is_ok());
            assert!(tx
                .push(Command::SetTrackSoundFont {
                    track: 0,
                    player: Some(sine_player(48_000.0)),
                })
                .is_ok());
            if let Some(value) = bend {
                assert!(tx
                    .push(Command::LiveControl {
                        track: 0,
                        number: crate::PITCH_BEND_CONTROL,
                        value,
                    })
                    .is_ok());
            }
            // Modulation, the sustain pedal and a controller past the range are all accepted.
            for (number, value) in [(1u8, 100u16), (64, 127), (200, 5)] {
                assert!(tx
                    .push(Command::LiveControl {
                        track: 0,
                        number,
                        value
                    })
                    .is_ok());
            }
            assert!(tx
                .push(Command::NoteOn {
                    pitch: 69,
                    vel: 100,
                    track: 0
                })
                .is_ok());
            let mut buf = vec![0.0f32; 24_000 * 2];
            e.process(&mut buf);
            assert!(buf.iter().all(|x| x.is_finite()));
            let left: Vec<f32> = buf.chunks(2).map(|f| f[0]).collect();
            left[2_000..]
                .windows(2)
                .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
                .count()
        };
        let centre = crossings(None);
        let up = crossings(Some(16383));
        let down = crossings(Some(0));
        // A sine font's pitch bend range is two semitones: about 12 % up and 11 % down.
        assert!(up as f32 > centre as f32 * 1.08, "{up} vs {centre}");
        assert!((down as f32) < centre as f32 * 0.94, "{down} vs {centre}");
        // A track with no player, or one past the limit, ignores it.
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::LiveControl {
                track: 3,
                number: 1,
                value: 50
            })
            .is_ok());
        assert!(tx
            .push(Command::LiveControl {
                track: u16::MAX,
                number: 128,
                value: 9_000
            })
            .is_ok());
        let mut buf = vec![0.0f32; 512];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn a_live_controller_on_an_external_track_goes_out_as_midi() {
        let (mut e, mut tx, _s) = rig();
        let Some(mut out) = e.take_midi_out_reader() else {
            panic!("the MIDI out queue");
        };
        assert!(tx
            .push(Command::SetTrackExternal {
                track: 0,
                external: true
            })
            .is_ok());
        assert!(tx
            .push(Command::LiveControl {
                track: 0,
                number: crate::PITCH_BEND_CONTROL,
                value: 12_000
            })
            .is_ok());
        assert!(tx
            .push(Command::LiveControl {
                track: 0,
                number: 1,
                value: 90
            })
            .is_ok());
        assert!(tx
            .push(Command::LiveControl {
                track: 1,
                number: 1,
                value: 90
            })
            .is_ok());
        let mut buf = vec![0.0f32; 512];
        e.process(&mut buf);
        let Ok(first) = out.pop() else {
            panic!("the bend");
        };
        assert_eq!(
            (first.controller, first.pitch, first.value, first.track),
            (true, 128, 12_000, 0)
        );
        let Ok(second) = out.pop() else {
            panic!("the modulation");
        };
        assert_eq!(
            (second.controller, second.pitch, second.value),
            (true, 1, 90)
        );
        assert!(
            out.pop().is_err(),
            "track 1 is not external: nothing goes out"
        );
    }

    #[test]
    fn an_electric_piano_track_plays_its_notes_and_takes_new_dials_while_playing() {
        let (mut e, mut tx, mut s) = rig();
        let piano = SfPlayer::electric_piano(crate::epiano::defaults(), 48_000.0);
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(Box::new(piano)),
            })
            .is_ok());
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![note(0.0, 1.0)],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 48_000 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
        let first: f32 = buf[..48_000].iter().map(|x| x.abs()).sum();
        assert!(first > 1.0, "the piano sounds: {first}");
        assert!(s.read().track_peaks(0).0 > 0.01, "the track's meter moves");
        // New dials arrive while it plays; a track with no piano ignores them.
        let mut dials = crate::epiano::defaults();
        dials[crate::epiano::dial::BARK] = 1.0;
        assert!(tx
            .push(Command::SetPianoParams {
                track: 0,
                params: dials
            })
            .is_ok());
        assert!(tx
            .push(Command::SetPianoParams {
                track: 5,
                params: dials
            })
            .is_ok());
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn a_live_soundfont_note_sounds_while_stopped_and_stops_on_note_off() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(sine_player(48_000.0)),
            })
            .is_ok());
        assert!(tx
            .push(Command::NoteOn {
                pitch: 69,
                vel: 100,
                track: 0
            })
            .is_ok());
        let mut buf = vec![0.0f32; 4_800 * 2];
        e.process(&mut buf);
        // The test font is quiet (its peak is about 0.04 here); real banks are louder.
        assert!(
            buf.iter().any(|x| x.abs() > 0.02),
            "live note sounds while stopped"
        );
        assert!(tx.push(Command::NoteOff { pitch: 69 }).is_ok());
        // The note fades out after its NoteOff (the test sample alone would last a second).
        let mut peaks = [0f32; 8];
        for peak in peaks.iter_mut() {
            let mut tail = vec![0.0f32; 4_800 * 2];
            e.process(&mut tail);
            *peak = tail.iter().fold(0f32, |m, x| m.max(x.abs()));
        }
        assert!(peaks[3] < peaks[0] * 0.5, "the note fades: {peaks:?}");
        assert!(peaks[7] < 0.001, "the note is released: {peaks:?}");
    }

    #[test]
    fn replacing_a_soundfont_returns_the_old_player_and_stops_its_notes() {
        let (mut e, mut tx, mut garbage) = rig_with_garbage();
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 1,
                player: Some(sine_player(48_000.0)),
            })
            .is_ok());
        assert!(tx
            .push(Command::NoteOn {
                pitch: 60,
                vel: 100,
                track: 1
            })
            .is_ok());
        let mut buf = vec![0.0f32; 480 * 2];
        e.process(&mut buf);
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 1,
                player: None,
            })
            .is_ok());
        e.process(&mut buf);
        match garbage.pop() {
            Ok(Garbage::SoundFont(_)) => {}
            _ => panic!("the old player goes back to the UI thread"),
        }
        assert!(
            e.sf_notes.iter().all(|n| !(n.active && n.track == 1)),
            "its notes stopped"
        );
    }

    /// The General MIDI SoundFont named by `PROWAVE_TEST_SF2`, if set (it is not in the repo):
    /// a real piano note reaches the strip through the engine's own command path.
    #[test]
    fn a_general_midi_piano_plays_through_the_engine_if_a_soundfont_is_provided() {
        let Ok(path) = std::env::var("PROWAVE_TEST_SF2") else {
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            panic!("cannot read {path}");
        };
        let Ok(bank) = crate::soundfont::SoundFontBank::load(&bytes) else {
            panic!("the SoundFont loads");
        };
        let Some(piano) = bank.presets().first().cloned() else {
            panic!("a preset");
        };
        let Ok(player) = SfPlayer::new(&bank, &piano, 48_000.0) else {
            panic!("a player");
        };
        let (mut e, mut tx, mut s) = rig();
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(Box::new(player)),
            })
            .is_ok());
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![note(0.0, 2.0)],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 48_000 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite()));
        let peak = s.read().track_peaks(0).0;
        assert!(peak > 0.05, "the piano is heard on its track: {peak}");
    }

    #[test]
    fn soundfont_notes_do_not_allocate_on_the_audio_thread() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetTrackSoundFont {
                track: 0,
                player: Some(sine_player(48_000.0)),
            })
            .is_ok());
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![note(0.0, 2.0), note(0.5, 1.0)],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4_800 * 2];
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        assert!(buf.iter().any(|x| x.abs() > 0.01));
    }

    #[test]
    fn muted_track_is_silent() {
        let (mut e, mut tx, _s) = rig();
        let song = Song::new(
            vec![note(0.0, 1.0)],
            vec![TrackMix {
                gain_db: 0.0,
                mute: true,
                solo: false,
                pan: 0.0,
            }],
        );
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 24_000 * 2];
        e.process(&mut buf);
        assert!(buf.iter().all(|x| *x == 0.0));
    }

    #[test]
    fn a_count_in_clicks_each_beat_then_plays_from_the_same_place() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx.push(Command::SetPosition { beat: 8.0 }).is_ok());
        let (clicks, beats_per_click) = (2, 1.0);
        let cmd = Command::CountIn {
            clicks,
            beats_per_click,
        };
        assert!(tx.push(cmd).is_ok());
        // 120 BPM: 2 beats are 1 second at 48 kHz.
        let mut buf = vec![0.0f32; 47_000 * 2];
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        assert!(!e.playing && e.counting, "still counting");
        assert_eq!(e.beat, 8.0, "the playhead waits");
        assert!(buf[..960].iter().any(|x| x.abs() > 0.05), "first click");
        let second = 24_000 * 2;
        assert!(buf[second..second + 960].iter().any(|x| x.abs() > 0.05));
        let mut more = vec![0.0f32; 2_000 * 2];
        e.process(&mut more);
        assert!(e.playing && !e.counting);
        assert!(e.beat > 8.0 && e.beat < 8.1, "{}", e.beat);
    }

    #[test]
    fn stopping_cancels_a_count_in() {
        let (mut e, mut tx, _s) = rig();
        let cmd = Command::CountIn {
            clicks: 4,
            beats_per_click: 1.0,
        };
        assert!(tx.push(cmd).is_ok());
        let mut buf = vec![0.0f32; 256];
        e.process(&mut buf);
        assert!(tx.push(Command::Pause).is_ok());
        e.process(&mut buf);
        assert!(!e.counting && !e.playing);
    }

    #[test]
    fn a_monitored_track_hears_its_input_through_its_strip() {
        let (mut e, mut tx, mut s) = rig();
        let song = Song::new(Vec::new(), vec![TrackMix::default(), TrackMix::default()]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        let (mut input, rx) = rtrb::RingBuffer::new(8192);
        let feed = InputFeed::new(rx, 2, 48_000);
        assert!(tx.push(Command::SetInput(Some(Box::new(feed)))).is_ok());
        let mut tracks = [MonitorTrack::default(); MAX_MONITORS];
        tracks[0] = MonitorTrack {
            track: 1,
            channel: 1,
            stereo: false,
        };
        assert!(tx.push(Command::SetMonitors { tracks, count: 1 }).is_ok());
        let mut buf = vec![0.0f32; 512];
        e.process(&mut buf);
        for _ in 0..256 {
            assert!(input.push(0.0).is_ok());
            assert!(input.push(0.25).is_ok());
        }
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        let loudest = buf.iter().fold(0f32, |m, x| m.max(x.abs()));
        assert!(loudest > 0.1, "input 2 is heard: {loudest}");
        assert!(s.read().track_peaks(1).0 > 0.2 && s.read().track_peaks(0).0 == 0.0);
        // No more tracks listening: silence, and the input does not pile up.
        assert!(tx.push(Command::SetMonitors { tracks, count: 0 }).is_ok());
        for _ in 0..256 {
            assert!(input.push(0.5).is_ok());
        }
        e.process(&mut buf);
        assert!(buf.iter().all(|x| *x == 0.0));
    }

    #[test]
    fn a_strip_with_a_bus_output_is_heard_only_through_that_bus() {
        let play = |listen: bool| {
            let (mut e, mut tx, _s) = rig();
            let song = Song::new(
                vec![note(0.0, 4.0)],
                vec![TrackMix::default(), TrackMix::default()],
            );
            assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
            let route = Route {
                output: 2,
                ..Route::default()
            };
            assert!(tx.push(Command::SetRoute { track: 0, route }).is_ok());
            if listen {
                let route = Route {
                    bus_in: 2,
                    ..Route::default()
                };
                assert!(tx.push(Command::SetRoute { track: 1, route }).is_ok());
            }
            assert!(tx.push(Command::Play).is_ok());
            let mut buf = vec![0.0f32; 9_600];
            e.process(&mut buf);
            buf.iter().fold(0f32, |m, x| m.max(x.abs()))
        };
        assert!(play(false) < 1e-6, "nothing listens to the bus");
        assert!(play(true) > 0.01, "the Aux plays it");
    }

    #[test]
    fn metronome_clicks_on_beat() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx.push(Command::SetMetronome { on: true }).is_ok());
        assert!(tx.push(Command::SetPosition { beat: 0.99 }).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4_800 * 2];
        e.process(&mut buf);
        assert!(buf.iter().any(|x| x.abs() > 0.05));
    }

    /// Everything on the MIDI clock queue so far.
    fn drain_clock(clock: &mut Consumer<ClockMessage>) -> Vec<ClockMessage> {
        let mut out = Vec::new();
        while let Ok(m) = clock.pop() {
            out.push(m);
        }
        out
    }

    #[test]
    fn midi_clock_starts_at_the_beginning_ticks_24_per_beat_and_stops() {
        let (mut e, mut tx, _s) = rig();
        let Some(mut clock) = e.take_clock_reader() else {
            panic!("the clock reader");
        };
        assert!(tx.push(Command::Play).is_ok());
        // 120 BPM at 48 kHz: one second is two beats, so 48 ticks.
        let mut buf = vec![0.0f32; 48_000 * 2];
        e.process(&mut buf);
        let msgs = drain_clock(&mut clock);
        assert_eq!(msgs.first(), Some(&ClockMessage::Start));
        let ticks = msgs.iter().filter(|m| **m == ClockMessage::Tick).count();
        assert!((47..=49).contains(&ticks), "{ticks} ticks in two beats");
        assert!(tx.push(Command::Pause).is_ok());
        e.process(&mut buf[..2]);
        assert_eq!(drain_clock(&mut clock), vec![ClockMessage::Stop]);
    }

    #[test]
    fn midi_clock_from_the_middle_of_the_song_sends_the_position_then_continue() {
        let (mut e, mut tx, _s) = rig();
        let Some(mut clock) = e.take_clock_reader() else {
            panic!("the clock reader");
        };
        assert!(tx.push(Command::SetPosition { beat: 4.0 }).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 512];
        e.process(&mut buf);
        let msgs = drain_clock(&mut clock);
        assert_eq!(
            &msgs[..2],
            &[ClockMessage::SongPosition(16), ClockMessage::Continue],
            "bar 2 is sixteenth 16"
        );
        // The first tick comes after the first 1/24 of a beat, not before.
        assert!(msgs.iter().skip(2).all(|m| *m == ClockMessage::Tick));
    }

    #[test]
    fn midi_clock_resyncs_when_the_playhead_jumps_while_playing() {
        let (mut e, mut tx, _s) = rig();
        let Some(mut clock) = e.take_clock_reader() else {
            panic!("the clock reader");
        };
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 512];
        e.process(&mut buf);
        drain_clock(&mut clock);
        assert!(tx.push(Command::SetPosition { beat: 8.0 }).is_ok());
        e.process(&mut buf);
        let msgs = drain_clock(&mut clock);
        assert_eq!(msgs.first(), Some(&ClockMessage::SongPosition(32)));
        let ticks = msgs.iter().filter(|m| **m == ClockMessage::Tick).count();
        assert!(ticks <= 2, "no burst of ticks for the jump: {ticks}");
    }

    /// The loudest sample of one second of the click on a bar's first beat.
    fn click_peak(commands: Vec<Command>) -> f32 {
        let (mut e, mut tx, _s) = rig();
        assert!(tx.push(Command::SetMetronome { on: true }).is_ok());
        for c in commands {
            assert!(tx.push(c).is_ok());
        }
        assert!(tx.push(Command::SetPosition { beat: 0.99 }).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4_800 * 2];
        e.process(&mut buf);
        buf.iter().fold(0f32, |m, x| m.max(x.abs()))
    }

    #[test]
    fn click_volume_follows_the_setting() {
        let loud = click_peak(vec![]);
        let quiet = click_peak(vec![Command::SetClick {
            gain_db: -20.0,
            accent: true,
        }]);
        assert!(loud > 0.05, "{loud}");
        // The click starts at 0.3 (-10.5 dB), so -20 dB is a third of it.
        assert!((quiet / loud - 0.1 / 0.3).abs() < 0.03, "{quiet} / {loud}");
        // A level that is not a number leaves the last one.
        let kept = click_peak(vec![Command::SetClick {
            gain_db: f32::NAN,
            accent: true,
        }]);
        assert!((kept / loud - 1.0).abs() < 0.03, "{kept} / {loud}");
    }

    #[test]
    fn the_accent_can_be_switched_off() {
        for (accent, want) in [(true, 1500.0), (false, 1000.0)] {
            let (mut e, mut tx, _s) = rig();
            assert!(tx.push(Command::SetMetronome { on: true }).is_ok());
            assert!(tx
                .push(Command::SetClick {
                    gain_db: -10.0,
                    accent
                })
                .is_ok());
            // Just before the first beat of bar 2.
            assert!(tx.push(Command::SetPosition { beat: 3.999 }).is_ok());
            assert!(tx.push(Command::Play).is_ok());
            let mut buf = vec![0.0f32; 64 * 2];
            e.process(&mut buf);
            assert!(e.click_remaining > 0);
            assert_eq!(e.click_freq, want, "accent {accent}");
        }
    }

    /// Zero crossings of the left channel while an A4 note plays for half a second.
    fn crossings_of_a4(tuning: Option<f32>) -> usize {
        let (mut e, mut tx, _s) = rig();
        if let Some(a4_hz) = tuning {
            assert!(tx.push(Command::SetTuning { a4_hz }).is_ok());
        }
        let song = Song::new(vec![note(0.0, 4.0)], vec![TrackMix::default()]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 24_000 * 2];
        e.process(&mut buf);
        let left: Vec<f32> = buf.iter().step_by(2).copied().collect();
        left.windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
            .count()
    }

    #[test]
    fn tuning_moves_the_pitch_of_an_instrument() {
        let default = crossings_of_a4(None);
        assert!(default > 100, "{default}");
        assert_eq!(crossings_of_a4(Some(440.0)), default);
        let high = crossings_of_a4(Some(453.0)) as f32;
        let low = crossings_of_a4(Some(427.0)) as f32;
        // 453 Hz over 427 Hz is 6.1 % higher.
        let ratio = high / low;
        assert!((ratio - 453.0 / 427.0).abs() < 0.02, "ratio {ratio}");
        // Out of Logic's range it is held at the range's end; not a number is ignored.
        assert_eq!(crossings_of_a4(Some(1000.0)) as f32, high);
        assert_eq!(crossings_of_a4(Some(f32::NAN)), default);
    }

    #[test]
    fn hard_left_pan_silences_right_and_meters_track() {
        let (mut e, mut tx, mut s) = rig();
        let mix = TrackMix {
            pan: -1.0,
            ..TrackMix::default()
        };
        let song = Song::new(vec![note(0.0, 2.0)], vec![mix]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4800 * 2];
        e.process(&mut buf);
        let right = buf
            .iter()
            .skip(1)
            .step_by(2)
            .fold(0f32, |m, x| m.max(x.abs()));
        let left = buf.iter().step_by(2).fold(0f32, |m, x| m.max(x.abs()));
        assert!(right < 1e-6, "right {right}");
        assert!(left > 0.05, "left {left}");
        let (tl, tr) = s.read().track_peaks(0);
        assert!(tl > 0.05 && tr < 1e-6, "meters {tl} {tr}");
    }

    #[test]
    fn pre_fader_peaks_ignore_the_fader() {
        let (mut e, mut tx, mut s) = rig();
        let mix = TrackMix {
            gain_db: -40.0,
            ..TrackMix::default()
        };
        let song = Song::new(vec![note(0.0, 2.0)], vec![mix]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4800 * 2];
        e.process(&mut buf);
        let state = *s.read();
        let (pre, post) = (state.pre_peaks(0).0, state.track_peaks(0).0);
        assert!(pre > 0.05 && post < pre * 0.02, "pre {pre} post {post}");
        assert!(state.master_pre_peaks.0 >= post * 0.9);
    }

    #[test]
    fn live_note_sounds_while_stopped_and_stops_on_note_off() {
        let (mut e, mut tx, mut s) = rig();
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx
            .push(Command::NoteOn {
                pitch: 69,
                vel: 100,
                track: 0
            })
            .is_ok());
        let mut buf = vec![0.0f32; 4800 * 2];
        e.process(&mut buf);
        assert!(buf.iter().any(|x| x.abs() > 0.05), "no sound while stopped");
        assert!(!s.read().playing);
        // A seek must not cut a live note.
        assert!(tx.push(Command::SetPosition { beat: 1.0 }).is_ok());
        e.process(&mut buf);
        assert!(
            buf.iter().any(|x| x.abs() > 0.05),
            "seek killed the live note"
        );
        assert!(tx.push(Command::NoteOff { pitch: 69 }).is_ok());
        e.process(&mut buf); // 100 ms: release is 90 ms
        e.process(&mut buf);
        assert!(buf.iter().all(|x| x.abs() < 1e-4), "note did not release");
    }

    #[test]
    fn live_note_releases_by_itself_after_four_seconds() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::NoteOn {
                pitch: 60,
                vel: 100,
                track: 0
            })
            .is_ok());
        let mut buf = vec![0.0f32; 48_000 * 2];
        for _ in 0..3 {
            e.process(&mut buf);
        }
        assert!(
            buf.iter().any(|x| x.abs() > 0.05),
            "should still sound at 3 s"
        );
        // The safety release starts at 4.0 s and fades over 90 ms: silent from the 6th second.
        for _ in 0..3 {
            e.process(&mut buf);
        }
        assert!(
            buf.iter().all(|x| x.abs() < 1e-4),
            "should be silent after 6 s"
        );
    }

    #[test]
    fn live_note_marks_its_own_voice_and_preserves_timeline_voice() {
        let (mut e, _tx, _s) = rig();
        let timeline = e.trigger(note(0.0, 8.0));
        e.live_note_on(69, 100, 1);
        assert!(!e.voices[timeline].live);
        assert!(e.voices[1].live);
        assert_eq!(e.voices[1].track, 1);
        // Fill the remaining pool, then exercise the voice-stealing path.
        for _ in 2..MAX_VOICES {
            e.trigger(note(0.0, 8.0));
        }
        e.live_note_on(72, 100, 2);
        assert!(e.voices[0].live);
        assert_eq!((e.voices[0].pitch, e.voices[0].track), (72, 2));
        assert_eq!(e.voices.iter().filter(|v| v.active).count(), MAX_VOICES);
    }

    #[test]
    fn scoped_note_off_preserves_other_tracks_and_timeline_notes() {
        let (mut e, mut tx, _s) = rig();
        let timeline = e.trigger(note(0.0, 8.0));
        e.live_note_on(69, 100, 0);
        e.live_note_on(69, 100, 1);
        e.live_note_on(72, 100, 0);
        assert!(tx
            .push(Command::NoteOffTrack {
                pitch: 69,
                track: 0
            })
            .is_ok());
        assert_no_alloc::assert_no_alloc(|| e.process(&mut []));
        assert!(!e.voices[timeline].releasing);
        assert!(e.voices[1].releasing);
        assert!(!e.voices[2].releasing);
        assert!(!e.voices[3].releasing);
        assert!(tx
            .push(Command::NoteOffTrack {
                pitch: 69,
                track: 255
            })
            .is_ok());
        assert_no_alloc::assert_no_alloc(|| e.process(&mut []));
        assert!(!e.voices[2].releasing);
        // Existing callers retain the global-release behavior.
        assert!(tx.push(Command::NoteOff { pitch: 69 }).is_ok());
        assert_no_alloc::assert_no_alloc(|| e.process(&mut []));
        assert!(e.voices[2].releasing);
        assert!(!e.voices[timeline].releasing);
        assert!(!e.voices[3].releasing);
    }

    fn play_note_with(patch: SynthPatch, pitch: u8, frames: usize) -> Vec<f32> {
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetSong(Box::new(Song::new(
                vec![],
                vec![TrackMix::default()]
            ))))
            .is_ok());
        assert!(tx.push(Command::SetTrackPatch { track: 0, patch }).is_ok());
        assert!(tx
            .push(Command::NoteOn {
                pitch,
                vel: 110,
                track: 0
            })
            .is_ok());
        let mut buf = vec![0.0f32; frames * 2];
        e.process(&mut buf);
        buf.iter().step_by(2).copied().collect()
    }

    #[test]
    fn slow_attack_patch_starts_quieter_than_the_default() {
        let slow = SynthPatch {
            attack: 0.4,
            ..SynthPatch::default()
        };
        let early = |x: &[f32]| x[..480].iter().map(|v| v * v).sum::<f32>();
        let fast = play_note_with(SynthPatch::default(), 69, 4800);
        let slow = play_note_with(slow, 69, 4800);
        assert!(
            early(&slow) < early(&fast) * 0.05,
            "{} vs {}",
            early(&slow),
            early(&fast)
        );
    }

    /// A GitHub report: piano patches (no resonance, a filter envelope that opens the cutoff
    /// to its limit) made the filter diverge, and the track's peak meter stuck at `inf`.
    #[test]
    fn a_fully_opened_filter_without_resonance_stays_finite() {
        use crate::synth::Wave;
        let patch = SynthPatch {
            wave_a: Wave::Saw,
            cutoff: 4000.0,
            resonance: 0.0,
            filter_env: 1.0,
            ..SynthPatch::default()
        };
        for pitch in [48, 72, 96] {
            let out = play_note_with(patch, pitch, 48_000);
            assert!(out.iter().all(|x| x.is_finite()), "pitch {pitch}");
            assert!(out.iter().any(|x| x.abs() > 0.01), "pitch {pitch} silent");
        }
    }

    #[test]
    fn stuck_or_bad_peaks_fall_back_to_finite_values() {
        assert_eq!(decayed_peak(f32::INFINITY, 0.5), 0.0);
        assert_eq!(decayed_peak(0.2, f32::INFINITY), 0.0);
        assert_eq!(
            decayed_peak(f32::NAN, 0.5),
            0.5 * 0.85,
            "NaN is ignored by max"
        );
        assert_eq!(decayed_peak(0.0, 1.0), 0.85, "decays");
        assert_eq!(finite_or_zero(f32::NAN), 0.0);
        assert_eq!(finite_or_zero(-0.25), -0.25);
    }

    #[test]
    fn the_stability_limit_holds_for_every_resonance() {
        for r in [0.0, 0.05, 0.3, 1.0] {
            let d = Svf::damping(r);
            let f = Svf::max_coefficient(d);
            assert!(f * f + 2.0 * f * d < 4.0, "resonance {r}");
            assert!(f > 0.9, "the limit leaves the filter bright: {f}");
        }
    }

    #[test]
    fn a_dark_filtered_saw_is_smoother_than_a_bright_one() {
        use crate::synth::Wave;
        let base = SynthPatch {
            wave_a: Wave::Saw,
            level_b: 0.0,
            ..SynthPatch::default()
        };
        let dark = SynthPatch {
            cutoff: 400.0,
            ..base
        };
        let rough = |x: &[f32]| {
            x.windows(3)
                .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
                .sum::<f32>()
        };
        let a = play_note_with(base, 57, 9600);
        let b = play_note_with(dark, 57, 9600);
        assert!(rough(&b[2400..]) < rough(&a[2400..]) * 0.6);
        assert!(b.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn drum_kit_notes_sound_different_and_decay() {
        let kit = SynthPatch {
            kit: Kit::Acoustic,
            ..SynthPatch::default()
        };
        let kick = play_note_with(kit, 36, 24_000);
        let hat = play_note_with(kit, 42, 24_000);
        assert!(kick.iter().any(|x| x.abs() > 0.05), "kick silent");
        assert!(hat.iter().any(|x| x.abs() > 0.02), "hat silent");
        // Both are short: the last quarter second is quiet.
        let tail = |x: &[f32]| x[18_000..].iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!(tail(&kick) < 0.02 && tail(&hat) < 0.02);
        assert!(kick != hat);
    }

    /// Roadmap §5 acceptance: zero allocations/frees on the audio thread.
    #[test]
    fn process_does_not_allocate() {
        let (mut e, mut tx, _s) = rig();
        let notes = (0..64)
            .map(|i| note(i as f64 * 0.25, i as f64 * 0.25 + 0.5))
            .collect();
        let song = Song::new(notes, vec![TrackMix::default()]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        let mut buf = vec![0.0f32; 512 * 2];
        let cmds = [
            Command::SetMetronome { on: true },
            Command::SetCycle {
                on: true,
                start_beat: 0.0,
                end_beat: 4.0,
            },
            Command::SetTestTone {
                hz: 440.0,
                gain: 0.1,
            },
            Command::SetTrackMix {
                track: 0,
                mix: TrackMix {
                    gain_db: -6.0,
                    mute: false,
                    solo: true,
                    pan: 0.0,
                },
            },
            Command::SetTempoMap(Box::new(TempoMap::constant(140.0, (3, 4)))),
            Command::NoteOn {
                pitch: 64,
                vel: 90,
                track: 0,
            },
            Command::SetTrackPatch {
                track: 0,
                patch: SynthPatch {
                    kit: Kit::Acoustic,
                    ..SynthPatch::default()
                },
            },
            Command::NoteOn {
                pitch: 42,
                vel: 90,
                track: 0,
            },
            Command::Play,
        ];
        for c in cmds {
            assert!(tx.push(c).is_ok());
        }
        for i in 0..400 {
            if i == 200 {
                assert!(tx.push(Command::SetPosition { beat: 2.0 }).is_ok());
            }
            assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        }
        assert!(tx.push(Command::Stop).is_ok());
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        assert!(buf.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn playing_automation_and_stereo_pan_does_not_allocate() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 8.0)])))
            .is_ok());
        let lane = |target, a, b| AutoLane {
            track: 0,
            target,
            follow: true,
            offset: 0.0,
            points: vec![AutoPoint::new(0.0, a), AutoPoint::new(2.0, b)],
        };
        let mut fader = lane(AutoTarget::Volume, -20.0, 0.0);
        fader.points[0].handles = Some(crate::curve::Handles::LINE);
        let cmds = [
            Command::SetStereoPan {
                track: 0,
                width: Some(0.5),
            },
            Command::SetInserts {
                track: 0,
                chain: effect(crate::fx::FxKind::Limiter, &[]),
            },
            Command::SetPdc {
                track: 0,
                pdc: Box::new(Pdc::new(0, 0)),
            },
            Command::SetAutomation(vec![
                fader,
                lane(AutoTarget::Pan, -1.0, 1.0),
                lane(AutoTarget::Send { slot: 0 }, 0.0, 1.0),
                lane(AutoTarget::Fx { slot: 0, param: 0 }, 0.0, 1.0),
            ]),
            Command::SetMetronome { on: true },
            Command::SetCycle {
                on: true,
                start_beat: 0.0,
                end_beat: 1.0,
            },
            Command::Play,
        ];
        for c in cmds {
            assert!(tx.push(c).is_ok());
        }
        let mut buf = vec![0.0f32; 256 * 2];
        for _ in 0..300 {
            assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        }
        assert!(buf.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn cycle_loops_back() {
        let (mut e, mut tx, mut s) = rig();
        assert!(tx
            .push(Command::SetCycle {
                on: true,
                start_beat: 0.0,
                end_beat: 1.0
            })
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 48_000 * 2];
        e.process(&mut buf);
        assert!(s.read().position_beats < 1.0);
    }

    #[test]
    fn midi_note_does_not_start_one_sample_early() {
        let (mut e, mut tx, _s) = rig();
        let song = Song::new(vec![note(1.0 / 24_000.0, 1.0)], vec![TrackMix::default()]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut frame = [0.0; 2];
        e.process(&mut frame);
        assert_eq!(frame, [0.0; 2]);
        assert_eq!(e.next_note, 0);
        e.process(&mut frame);
        assert_eq!(e.next_note, 1);
        assert!(frame[0].abs() > 0.0);
    }

    #[test]
    fn fractional_cycle_wrap_retriggers_note_at_cycle_start() {
        let (mut e, mut tx, _s) = rig();
        let song = Song::new(vec![note(0.0, 1.0)], vec![TrackMix::default()]);
        for cmd in [
            Command::SetSong(Box::new(song)),
            Command::SetCycle {
                on: true,
                start_beat: 0.0,
                end_beat: 2.5 / 24_000.0,
            },
            Command::Play,
        ] {
            assert!(tx.push(cmd).is_ok());
        }
        e.process(&mut [0.0; 6]);
        assert!(e.beat > 0.0, "fractional remainder preserved");
        assert_eq!(e.next_note, 0, "cycle-start note must not be skipped");
        let mut frame = [0.0; 2];
        e.process(&mut frame);
        assert_eq!(e.next_note, 1);
        assert!(frame[0].abs() > 0.0);
    }

    #[test]
    fn invalid_cycle_bounds_are_ignored() {
        let (mut e, mut tx, _s) = rig();
        for (start, end) in [
            (0.0, f64::INFINITY),
            (f64::NAN, 1.0),
            (-1.0, 1.0),
            (1.0, 1.0),
        ] {
            assert!(tx
                .push(Command::SetCycle {
                    on: true,
                    start_beat: start,
                    end_beat: end
                })
                .is_ok());
            e.process(&mut []);
            assert!(e.cycle.is_none());
        }
    }

    #[test]
    fn dsp_load_is_busy_time_over_buffer_time() {
        use std::time::Duration;
        // 256 frames at 48 kHz play for 5.333 ms; 1.333 ms of work is a quarter of that.
        let load = dsp_load(Duration::from_micros(1_333), 256, 48_000);
        assert!((load - 0.25).abs() < 0.001, "{load}");
        assert_eq!(dsp_load(Duration::from_millis(1), 0, 48_000), 0.0);
    }

    #[test]
    fn dsp_load_meter_keeps_the_peak_until_read() {
        let s = Shared::new();
        for load in [0.2, 0.7, 0.3] {
            assert_no_alloc::assert_no_alloc(|| s.record_dsp_load(load));
        }
        assert_eq!(s.take_dsp_load(), 0.7);
        assert_eq!(s.take_dsp_load(), 0.0);
        s.record_dsp_load(1.5);
        assert_eq!(s.take_dsp_load(), 1.5, "overloads above 100% are reported");
    }

    #[test]
    fn transport_follows_tempo_changes() {
        use crate::tempo_map::TempoEvent;
        let (mut e, mut tx, mut s) = rig();
        // 120 BPM for the first beat (0.5 s), then 60 BPM.
        let map = TempoMap::new(
            vec![
                TempoEvent {
                    beat: 0.0,
                    bpm: 120.0,
                    curve: crate::tempo_map::TempoCurve::Step,
                },
                TempoEvent {
                    beat: 1.0,
                    bpm: 60.0,
                    curve: crate::tempo_map::TempoCurve::Step,
                },
            ],
            vec![],
        );
        assert!(tx.push(Command::SetTempoMap(Box::new(map))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 48_000 * 2];
        e.process(&mut buf);
        assert!(
            (s.read().position_beats - 1.5).abs() < 1e-6,
            "{}",
            s.read().position_beats
        );
    }

    #[test]
    fn metronome_accents_the_first_beat_of_each_bar_in_three_four() {
        let (mut e, mut tx, _s) = rig();
        let map = TempoMap::constant(120.0, (3, 4));
        assert!(tx.push(Command::SetTempoMap(Box::new(map))).is_ok());
        assert!(tx.push(Command::SetMetronome { on: true }).is_ok());
        let mut buf = vec![0.0f32; 64 * 2];
        let mut click_at = |e: &mut EngineCore, tx: &mut Producer<Command>, beat: f64| {
            assert!(tx.push(Command::SetPosition { beat: beat - 0.001 }).is_ok());
            assert!(tx.push(Command::Play).is_ok());
            e.process(&mut buf);
            assert!(e.click_remaining > 0, "no click at beat {beat}");
            e.click_freq
        };
        assert_eq!(click_at(&mut e, &mut tx, 2.0), 1000.0);
        assert_eq!(
            click_at(&mut e, &mut tx, 3.0),
            1500.0,
            "bar 2 starts at beat 3"
        );
        assert_eq!(click_at(&mut e, &mut tx, 4.0), 1000.0, "not a 4/4 downbeat");
    }

    #[test]
    fn set_notes_swaps_notes_without_cutting_voices() {
        let (mut e, mut tx, _s) = rig();
        let song = Song::new(vec![note(0.0, 8.0)], vec![TrackMix::default()]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4_800 * 2];
        e.process(&mut buf);
        assert_eq!(e.voices.iter().filter(|v| v.active).count(), 1);
        // Unsorted on purpose: `set_notes` sorts.
        let notes = vec![note(1.0, 2.0), note(0.05, 0.5), note(0.5, 1.0)];
        assert!(tx.push(Command::set_notes(notes)).is_ok());
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        assert_eq!(e.song.notes.len(), 3);
        assert!(e
            .song
            .notes
            .windows(2)
            .all(|w| w[0].start_beat <= w[1].start_beat));
        // The held note survives; the next note to play is the one at beat 0.5.
        assert!(e.voices.iter().any(|v| v.active && v.end_beat == 8.0));
        assert_eq!(e.song.notes[e.next_note].start_beat, 0.5);
    }

    #[test]
    fn solo_plays_only_soloed_tracks_until_released() {
        let (mut e, mut tx, mut s) = rig();
        let on = |track| NoteEvent {
            start_beat: 0.0,
            end_beat: 8.0,
            pitch: 60,
            vel: 100,
            track,
        };
        let soloed = TrackMix {
            solo: true,
            ..TrackMix::default()
        };
        let song = Song::new(vec![on(0), on(1)], vec![TrackMix::default(), soloed]);
        assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 4_800 * 2];
        e.process(&mut buf);
        assert_eq!(s.read().track_peaks(0), (0.0, 0.0), "not soloed: silent");
        assert!(s.read().track_peaks(1).0 > 0.0, "soloed: audible");

        // Releasing solo brings the other track back.
        let mix = TrackMix::default();
        assert!(tx.push(Command::SetTrackMix { track: 1, mix }).is_ok());
        e.process(&mut buf);
        assert!(s.read().track_peaks(0).0 > 0.0 && s.read().track_peaks(1).0 > 0.0);
    }

    fn two_tracks_song(notes: Vec<NoteEvent>) -> Box<Song> {
        Box::new(Song::new(
            notes,
            vec![TrackMix::default(), TrackMix::default()],
        ))
    }

    fn strip_note(track: u16, end: f64) -> NoteEvent {
        NoteEvent {
            track,
            ..note(0.0, end)
        }
    }

    fn render(e: &mut EngineCore, secs: f32) -> Vec<f32> {
        let mut buf = vec![0.0f32; (secs * 48_000.0) as usize * 2];
        for chunk in buf.chunks_mut(512 * 2) {
            e.process(chunk);
        }
        buf
    }

    fn energy(buf: &[f32], from: f32, to: f32) -> f32 {
        let (a, b) = ((from * 48_000.0) as usize * 2, (to * 48_000.0) as usize * 2);
        buf[a..b.min(buf.len())].iter().map(|x| x * x).sum()
    }

    fn effect(kind: crate::fx::FxKind, set: &[(usize, f32)]) -> Box<Chain> {
        let mut p = kind.defaults();
        for (i, v) in set {
            p[*i] = *v;
        }
        Box::new(Chain::new(vec![crate::fx::Fx::new(
            kind, p, false, 48_000.0,
        )]))
    }

    #[test]
    fn a_tap_hears_the_effect_it_listens_to_and_banks_arrive() {
        use crate::fx::FxKind;
        let (mut e, mut tx, _s) = rig();
        let song = two_tracks_song(vec![strip_note(0, 2.0)]);
        assert!(tx.push(Command::SetSong(song)).is_ok());
        let chain = effect(FxKind::DelayDesigner, &[]);
        assert!(tx.push(Command::SetInserts { track: 0, chain }).is_ok());
        let (frames, mut heard) = rtrb::RingBuffer::new(48_000);
        let sink = CaptureSink {
            frames,
            dropped: Default::default(),
        };
        let tap = Box::new(FxTap {
            track: 0,
            slot: 0,
            sink,
        });
        assert!(tx.push(Command::SetFxTap(Some(tap))).is_ok());
        let bank = vec![0.0; 16].into_boxed_slice();
        assert!(tx
            .push(Command::SetFxBank {
                track: 0,
                slot: 0,
                bank
            })
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut buf = vec![0.0f32; 24_000];
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
        let mut loudest = 0f32;
        while let Ok([input, _]) = heard.pop() {
            loudest = loudest.max(input.abs());
        }
        assert!(loudest > 0.01, "{loudest}");
        assert!(tx.push(Command::SetFxTap(None)).is_ok());
        assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
    }

    #[test]
    fn a_side_chain_ducks_one_strip_with_another() {
        use crate::fx::FxKind;
        // Strip 0 holds a long note; strip 1 sends a loud one to bus 3, which keys strip 0's
        // compressor.
        let play = |bus: f32| {
            let (mut e, mut tx, _s) = rig();
            let notes = vec![strip_note(0, 2.0), strip_note(1, 2.0)];
            assert!(tx.push(Command::SetSong(two_tracks_song(notes))).is_ok());
            let chain = effect(
                FxKind::Compressor,
                &[(0, -50.0), (1, 20.0), (2, 0.1), (8, bus)],
            );
            assert!(tx.push(Command::SetInserts { track: 0, chain }).is_ok());
            let route = Route {
                output: 3,
                ..Route::default()
            };
            assert!(tx.push(Command::SetRoute { track: 1, route }).is_ok());
            assert!(tx.push(Command::Play).is_ok());
            let mut buf = vec![0.0f32; 48_000];
            assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
            energy(&buf, 0.2, 0.5)
        };
        // Bus 4 is fed by nothing, so it never pushes the compressor over its threshold.
        let (ducked, quiet_key) = (play(3.0), play(4.0));
        assert!(ducked < quiet_key * 0.25, "{ducked} {quiet_key}");
    }

    #[test]
    fn an_effect_on_a_strip_changes_what_is_heard() {
        use crate::fx::FxKind;
        let play = |chain: Option<Box<Chain>>| {
            let (mut e, mut tx, _s) = rig();
            assert!(tx
                .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 0.25)])))
                .is_ok());
            if let Some(chain) = chain {
                assert!(tx.push(Command::SetInserts { track: 0, chain }).is_ok());
            }
            assert!(tx.push(Command::Play).is_ok());
            render(&mut e, 0.8)
        };
        let dry = play(None);
        // A 150 ms delay, all wet: the note comes back after it ended (0.125 s at 120 BPM).
        let wet = play(Some(effect(
            FxKind::Delay,
            &[(0, 150.0), (1, 0.0), (4, 1.0)],
        )));
        assert!(
            energy(&dry, 0.45, 0.8) < 1e-6,
            "{}",
            energy(&dry, 0.45, 0.8)
        );
        assert!(energy(&wet, 0.2, 0.5) > 0.05, "{}", energy(&wet, 0.2, 0.5));
        assert!(wet.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn the_last_bus_works_and_a_bus_past_it_is_no_bus() {
        // Logic has 256 buses; bus 256 does not fit in a byte, which is why they are `u16`.
        let play = |bus: u16| {
            let (mut e, mut tx, _s) = rig();
            let mut mixes = vec![TrackMix::default(), TrackMix::default()];
            mixes[0].gain_db = -96.0;
            let song = Song::new(vec![strip_note(0, 2.0)], mixes);
            assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
            let mut route = Route::default();
            route.sends[0] = SendSpec {
                bus,
                level: 0.7,
                pre: true,
                tap: Default::default(),
            };
            assert!(tx.push(Command::SetRoute { track: 0, route }).is_ok());
            let aux = Route {
                bus_in: bus,
                ..Route::default()
            };
            assert!(tx
                .push(Command::SetRoute {
                    track: 1,
                    route: aux
                })
                .is_ok());
            assert!(tx.push(Command::Play).is_ok());
            energy(&render(&mut e, 0.3), 0.0, 0.3)
        };
        assert!(play(MAX_BUSES as u16) > 0.01, "bus 256 carries the send");
        assert!(play(MAX_BUSES as u16 + 1) < 1e-6, "bus 257 is no bus");
        let mut route = Route::default();
        assert_eq!(route.top_bus(), 0);
        route.sends[3].bus = 40;
        route.output = 12;
        assert_eq!(route.top_bus(), 40);
    }

    #[test]
    fn a_send_feeds_the_aux_strip_that_listens_to_the_bus() {
        use crate::fx::FxKind;
        let play = |send_pre: bool, aux_muted: bool, level: f32| {
            let (mut e, mut tx, mut s) = rig();
            let mut mixes = vec![TrackMix::default(), TrackMix::default()];
            // The note's own fader is all the way down: only a pre-fader send is heard.
            mixes[0].gain_db = -96.0;
            mixes[1].mute = aux_muted;
            let song = Song::new(vec![strip_note(0, 2.0)], mixes);
            assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
            let mut route = Route::default();
            route.sends[0] = SendSpec {
                bus: 1,
                level,
                pre: send_pre,
                tap: Default::default(),
            };
            assert!(tx.push(Command::SetRoute { track: 0, route }).is_ok());
            let aux = Route {
                bus_in: 1,
                ..Route::default()
            };
            assert!(tx
                .push(Command::SetRoute {
                    track: 1,
                    route: aux
                })
                .is_ok());
            assert!(tx
                .push(Command::SetInserts {
                    track: 1,
                    chain: effect(FxKind::ChannelEq, &[]),
                })
                .is_ok());
            assert!(tx.push(Command::Play).is_ok());
            let buf = render(&mut e, 0.3);
            let (a0l, a0r) = s.read().track_peaks(0);
            let (a1l, a1r) = s.read().track_peaks(1);
            (energy(&buf, 0.0, 0.3), a0l.max(a0r), a1l.max(a1r))
        };
        let (pre, strip, aux) = play(true, false, 0.7);
        assert!(
            pre > 0.01 && strip < 1e-3 && aux > 0.05,
            "{pre} {strip} {aux}"
        );
        // After the fader the send carries nothing (the fader is down).
        let (post, _, aux_post) = play(false, false, 0.7);
        assert!(post < 1e-5 && aux_post < 1e-4, "{post} {aux_post}");
        // A muted Aux strip is silent; a send at zero sends nothing.
        assert!(play(true, true, 0.7).0 < 1e-5);
        assert!(play(true, false, 0.0).0 < 1e-5);
        // The send level counts: half the knob is about 6 dB under the top.
        let top = play(true, false, 1.0).0;
        let half = play(true, false, 0.5).0;
        assert!(half < top * 0.2 && half > top * 0.01, "{half} {top}");
    }

    #[test]
    fn a_bus_feeds_the_track_that_monitors_it_through_its_strip() {
        // Track 0's note reaches Bus 1 only through a pre-fader send (its own fader is down);
        // track 1 hears Bus `input_bus` and plays what it hears to Stereo Out.
        let play = |input_bus: u16| {
            let (mut e, mut tx, mut s) = rig();
            let mut mixes = vec![TrackMix::default(), TrackMix::default()];
            mixes[0].gain_db = -96.0;
            let song = Song::new(vec![strip_note(0, 2.0)], mixes);
            assert!(tx.push(Command::SetSong(Box::new(song))).is_ok());
            let mut send = Route::default();
            send.sends[0] = SendSpec {
                bus: 1,
                level: 0.7,
                pre: true,
                tap: Default::default(),
            };
            assert!(tx
                .push(Command::SetRoute {
                    track: 0,
                    route: send
                })
                .is_ok());
            let fed = Route {
                input_bus,
                ..Route::default()
            };
            assert!(tx
                .push(Command::SetRoute {
                    track: 1,
                    route: fed
                })
                .is_ok());
            assert!(tx.push(Command::Play).is_ok());
            let buf = render(&mut e, 0.3);
            let (peak, _) = s.read().track_peaks(1);
            (energy(&buf, 0.0, 0.3), peak)
        };
        let (heard, peak) = play(1);
        assert!(heard > 0.01 && peak > 0.05, "{heard} {peak}");
        // Another bus carries nothing, and no bus at all is silence.
        let (other, _) = play(2);
        assert!(other < 1e-5, "{other}");
        assert!(play(0).0 < 1e-5);
    }

    #[test]
    fn automation_plays_the_fader_and_stops_when_it_is_not_followed() {
        let level = |lane: Option<(bool, f32, f32)>| {
            let (mut e, mut tx, _s) = rig();
            assert!(tx
                .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
                .is_ok());
            if let Some((follow, db, offset)) = lane {
                let lane = AutoLane {
                    track: 0,
                    target: AutoTarget::Volume,
                    follow,
                    offset,
                    points: vec![AutoPoint::new(0.0, db), AutoPoint::new(100.0, db)],
                };
                assert!(tx.push(Command::SetAutomation(vec![lane])).is_ok());
            }
            assert!(tx.push(Command::Play).is_ok());
            let buf = render(&mut e, 0.4);
            energy(&buf, 0.2, 0.4)
        };
        let plain = level(None);
        let quiet = level(Some((true, -20.0, 0.0)));
        let ignored = level(Some((false, -20.0, 0.0)));
        // -20 dB is a tenth of the level, a hundredth of the energy.
        assert!((quiet / plain - 0.01).abs() < 0.004, "{}", quiet / plain);
        assert!((ignored / plain - 1.0).abs() < 1e-3);
        // The VCA's level is added to the lane's value.
        let with_vca = level(Some((true, -14.0, -6.0)));
        assert!(
            (with_vca / quiet - 1.0).abs() < 0.03,
            "{}",
            with_vca / quiet
        );
    }

    #[test]
    fn pan_automation_moves_the_sound_and_a_compressor_reports_its_reduction() {
        use crate::fx::FxKind;
        let (mut e, mut tx, mut s) = rig();
        assert!(tx
            .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
            .is_ok());
        let lane = AutoLane {
            track: 0,
            target: AutoTarget::Pan,
            follow: true,
            offset: 0.0,
            points: vec![AutoPoint::new(0.0, 1.0)],
        };
        assert!(tx.push(Command::SetAutomation(vec![lane])).is_ok());
        assert!(tx
            .push(Command::SetInserts {
                track: 0,
                chain: effect(FxKind::Compressor, &[(0, -40.0), (1, 10.0), (2, 1.0)]),
            })
            .is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let buf = render(&mut e, 0.3);
        let left: f32 = buf.iter().step_by(2).skip(2400).map(|x| x * x).sum();
        let right: f32 = buf
            .iter()
            .skip(1)
            .step_by(2)
            .skip(2400)
            .map(|x| x * x)
            .sum();
        assert!(left < right * 1e-4 && right > 0.01, "{left} {right}");
        assert!(
            s.read().gain_reduction(0) > 3.0,
            "{}",
            s.read().gain_reduction(0)
        );
        assert_eq!(s.read().gain_reduction(1), 0.0);
        // Taking the effects away clears the meter.
        assert!(tx
            .push(Command::SetInserts {
                track: 0,
                chain: Box::default(),
            })
            .is_ok());
        render(&mut e, 0.05);
        assert_eq!(s.read().gain_reduction(0), 0.0);
    }

    /// A hosted plug-in that writes down where the song was before each of its blocks.
    struct SongWatcher {
        told: Arc<std::sync::Mutex<Vec<crate::plugin::HostPosition>>>,
    }

    impl crate::plugin::BlockEffect for SongWatcher {
        fn set_param(&mut self, _index: usize, _norm: f32) {}
        fn set_position(&mut self, pos: &crate::plugin::HostPosition) {
            if let Ok(mut told) = self.told.lock() {
                told.push(*pos);
            }
        }
        fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
            out_l.copy_from_slice(in_l);
            out_r.copy_from_slice(in_r);
        }
        fn reset(&mut self) {}
    }

    #[test]
    fn a_hosted_plugin_is_told_the_tempo_map_s_tempo_bar_and_whether_it_plays() {
        use crate::fx::{Fx, FxKind};
        let told = Arc::new(std::sync::Mutex::new(Vec::new()));
        let run = |play: bool| {
            told.lock().map(|mut t| t.clear()).ok();
            let (mut e, mut tx, _s) = rig();
            assert!(tx
                .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
                .is_ok());
            assert!(tx
                .push(Command::SetTempoMap(Box::new(TempoMap::constant(
                    90.0,
                    (3, 4)
                ))))
                .is_ok());
            assert!(tx.push(Command::SetPosition { beat: 4.5 }).is_ok());
            let mut fx = Fx::new(FxKind::Plugin, FxKind::Plugin.defaults(), false, 48_000.0);
            fx.set_plugin(Box::new(SongWatcher { told: told.clone() }));
            assert!(tx
                .push(Command::SetInserts {
                    track: 0,
                    chain: Box::new(Chain::new(vec![fx])),
                })
                .is_ok());
            if play {
                assert!(tx.push(Command::Play).is_ok());
            }
            render(&mut e, 0.2);
            told.lock().map(|t| t.clone()).unwrap_or_default()
        };
        let playing = run(true);
        assert!(playing.len() > 20, "{} blocks", playing.len());
        let first = playing[0];
        assert!(first.playing && !first.recording);
        // 4.5 beats at 90 BPM is 3 seconds; in 3/4 beat 4.5 is in bar 1, which starts at beat 3.
        assert_eq!((first.tempo, first.sig_num, first.sig_den), (90.0, 3, 4));
        assert!((first.beat - 4.5).abs() < 0.02, "{}", first.beat);
        assert!((first.seconds - 3.0).abs() < 0.02, "{}", first.seconds);
        assert_eq!((first.bar_start, first.bar_number), (3.0, 1));
        // The song moves on: 0.2 s at 90 BPM is 0.3 beats.
        let last = playing[playing.len() - 1];
        assert!(
            last.beat > first.beat + 0.2 && last.beat < 4.5 + 0.35,
            "{}",
            last.beat
        );
        assert!(playing.windows(2).all(|w| w[1].beat >= w[0].beat));
        // Stopped, it stays at the start and says so.
        let stopped = run(false);
        assert!(!stopped.is_empty());
        assert!(stopped
            .iter()
            .all(|p| !p.playing && (p.beat - 4.5).abs() < 1e-9));
    }

    #[test]
    fn effects_sends_and_automation_do_not_allocate_and_survive_bad_commands() {
        use crate::fx::FxKind;
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 8.0)])))
            .is_ok());
        let aux = Route {
            bus_in: 2,
            ..Route::default()
        };
        let mut route = Route::default();
        route.sends[0] = SendSpec {
            bus: 2,
            level: 0.8,
            pre: false,
            tap: Default::default(),
        };
        let lane = AutoLane {
            track: 0,
            target: AutoTarget::Volume,
            follow: true,
            offset: 0.0,
            points: vec![AutoPoint::new(0.0, 0.0), AutoPoint::new(4.0, -12.0)],
        };
        let cmds = vec![
            Command::SetInserts {
                track: 0,
                chain: effect(FxKind::Reverb, &[]),
            },
            Command::SetInserts {
                track: 1,
                chain: effect(FxKind::Phaser, &[]),
            },
            Command::SetRoute { track: 0, route },
            Command::SetRoute {
                track: 1,
                route: aux,
            },
            Command::SetAutomation(vec![lane.clone()]),
            Command::SetFx {
                track: 0,
                slot: 0,
                params: [f32::NAN; MAX_FX_PARAMS],
                bypass: false,
            },
            Command::SetFx {
                track: 700,
                slot: 9,
                params: [1.0; MAX_FX_PARAMS],
                bypass: true,
            },
            Command::SetRoute {
                track: 5000,
                route: Route::default(),
            },
            Command::SetAutomation(vec![AutoLane {
                track: 4000,
                ..lane
            }]),
            Command::Play,
        ];
        for c in cmds {
            assert!(tx.push(c).is_ok());
        }
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..300 {
            assert_no_alloc::assert_no_alloc(|| e.process(&mut buf));
            assert!(buf.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
        }
    }

    #[test]
    fn an_effect_parameter_follows_its_lane_and_goes_back_when_the_lane_stops() {
        use crate::fx::FxKind;
        // A Channel EQ with its mid band at +12 dB: the lane (position 0 = -18 dB) pulls it
        // down while it is played.
        let level = |lane: Option<bool>| {
            let (mut e, mut tx, _s) = rig();
            assert!(tx
                .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
                .is_ok());
            let chain = effect(FxKind::MultiEq, &[(5, 440.0), (6, 12.0), (7, 0.5)]);
            assert!(tx.push(Command::SetInserts { track: 0, chain }).is_ok());
            if let Some(follow) = lane {
                let lane = AutoLane {
                    track: 0,
                    target: AutoTarget::Fx { slot: 0, param: 6 },
                    follow,
                    offset: 0.0,
                    points: vec![AutoPoint::new(0.0, 0.0)],
                };
                assert!(tx.push(Command::SetAutomation(vec![lane])).is_ok());
            }
            assert!(tx.push(Command::Play).is_ok());
            energy(&render(&mut e, 0.4), 0.2, 0.4)
        };
        let plain = level(None);
        let played = level(Some(true));
        let ignored = level(Some(false));
        assert!(played < plain * 0.5, "{played} {plain}");
        assert!((ignored / plain - 1.0).abs() < 1e-3, "{ignored} {plain}");

        // Stopping the lane puts the user's value back.
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 8.0)])))
            .is_ok());
        assert!(tx
            .push(Command::SetInserts {
                track: 0,
                chain: effect(FxKind::MultiEq, &[(6, 12.0)]),
            })
            .is_ok());
        let mut lane = AutoLane {
            track: 0,
            target: AutoTarget::Fx { slot: 0, param: 6 },
            follow: true,
            offset: 0.0,
            points: vec![AutoPoint::new(0.0, 0.0)],
        };
        assert!(tx.push(Command::SetAutomation(vec![lane.clone()])).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        render(&mut e, 0.1);
        let moved = e.chains[0].as_ref().map(|c| c.fx[0].current()[6]);
        assert_eq!(moved, Some(-18.0));
        lane.follow = false;
        assert!(tx.push(Command::SetAutomation(vec![lane])).is_ok());
        render(&mut e, 0.1);
        let back = e.chains[0].as_ref().map(|c| c.fx[0].current()[6]);
        assert_eq!(back, Some(12.0));
    }

    #[test]
    fn the_capture_ring_gets_the_master_output() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
            .is_ok());
        let (frames, mut received) = rtrb::RingBuffer::<[f32; 2]>::new(4096);
        let dropped = Arc::new(AtomicU64::new(0));
        let capture = CaptureSink {
            frames,
            dropped: dropped.clone(),
        };
        assert!(tx.push(Command::SetCapture(Some(capture))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut out = vec![0.0f32; 512 * 2];
        e.process(&mut out);
        let mut frames = Vec::new();
        while let Ok(frame) = received.pop() {
            frames.push(frame);
        }
        assert_eq!(frames.len(), 512);
        for (i, frame) in frames.iter().enumerate() {
            assert_eq!((frame[0], frame[1]), (out[2 * i], out[2 * i + 1]));
        }
        // Stopping the capture lets no more frames through.
        assert!(tx.push(Command::SetCapture(None)).is_ok());
        e.process(&mut out);
        let mut after = 0;
        while received.pop().is_ok() {
            after += 1;
        }
        assert_eq!(after, 0);
        assert_eq!(dropped.load(Ordering::Relaxed), 0, "nothing was lost");
    }

    #[test]
    fn the_tidegauge_tap_hears_the_master_beside_a_bounce() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx.push(Command::Play).is_ok());
        let (frames, mut heard) = rtrb::RingBuffer::<[f32; 2]>::new(4096);
        let sink = CaptureSink {
            frames,
            dropped: Arc::new(AtomicU64::new(0)),
        };
        assert!(tx.push(Command::SetTidegaugeTap(Some(sink))).is_ok());
        let (frames, mut bounced) = rtrb::RingBuffer::<[f32; 2]>::new(4096);
        let sink = CaptureSink {
            frames,
            dropped: Arc::new(AtomicU64::new(0)),
        };
        assert!(tx.push(Command::SetCapture(Some(sink))).is_ok());
        let mut out = vec![0.0; 2 * 256];
        e.process(&mut out);
        let (mut a, mut b) = (0, 0);
        while heard.pop().is_ok() {
            a += 1;
        }
        while bounced.pop().is_ok() {
            b += 1;
        }
        assert_eq!((a, b), (256, 256), "both hear every frame");
        assert!(tx.push(Command::SetTidegaugeTap(None)).is_ok());
        e.process(&mut out);
        assert!(heard.pop().is_err(), "a stopped tap hears no more");
    }

    #[test]
    fn a_full_capture_ring_counts_the_frames_it_loses() {
        let (mut e, mut tx, _s) = rig();
        assert!(tx
            .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
            .is_ok());
        let (frames, _received) = rtrb::RingBuffer::<[f32; 2]>::new(4);
        let dropped = Arc::new(AtomicU64::new(0));
        let capture = CaptureSink {
            frames,
            dropped: dropped.clone(),
        };
        assert!(tx.push(Command::SetCapture(Some(capture))).is_ok());
        assert!(tx.push(Command::Play).is_ok());
        let mut out = vec![0.0f32; 512 * 2];
        e.process(&mut out);
        assert_eq!(
            dropped.load(Ordering::Relaxed),
            512 - 4,
            "a ring of 4 keeps 4"
        );
    }

    #[test]
    fn a_send_level_follows_its_lane_and_goes_back_when_the_lane_stops() {
        // Track 0 sends to bus 2 at half its fader; track 1 is the Aux that plays bus 2.
        let level = |follow: bool| {
            let (mut e, mut tx, _s) = rig();
            assert!(tx
                .push(Command::SetSong(two_tracks_song(vec![strip_note(0, 4.0)])))
                .is_ok());
            let mut route = Route::default();
            route.sends[0] = SendSpec {
                bus: 2,
                level: 0.5,
                pre: false,
                tap: Default::default(),
            };
            assert!(tx.push(Command::SetRoute { track: 0, route }).is_ok());
            assert!(tx
                .push(Command::SetRoute {
                    track: 1,
                    route: Route {
                        bus_in: 2,
                        ..Route::default()
                    },
                })
                .is_ok());
            assert!(tx
                .push(Command::SetAutomation(vec![AutoLane {
                    track: 0,
                    target: AutoTarget::Send { slot: 0 },
                    follow,
                    offset: 0.0,
                    points: vec![AutoPoint::new(0.0, 1.0)],
                }]))
                .is_ok());
            assert!(tx.push(Command::Play).is_ok());
            energy(&render(&mut e, 0.4), 0.2, 0.4)
        };
        let played = level(true);
        let ignored = level(false);
        // The lane opens the send to 1.0 (twice the fader) instead of the knob's 0.5.
        assert!(played > ignored * 2.0, "{played} {ignored}");

        // A lane that stops following no longer moves the send.
        let (mut e, mut tx, _s) = rig();
        let mut lane = AutoLane {
            track: 0,
            target: AutoTarget::Send { slot: 0 },
            follow: true,
            offset: 0.0,
            points: vec![AutoPoint::new(0.0, 0.9)],
        };
        assert!(tx.push(Command::SetAutomation(vec![lane.clone()])).is_ok());
        e.drain_commands();
        e.automation_tick();
        assert_eq!(e.auto_send[0][0], Some(0.9));
        lane.follow = false;
        assert!(tx.push(Command::SetAutomation(vec![lane])).is_ok());
        e.drain_commands();
        assert_eq!(e.auto_send[0][0], None);
    }

    #[test]
    fn compensation_delays_a_strip_and_the_sum_keeps_quiet_signals() {
        // A strip delayed by 100 samples before its fader and 50 after.
        let (mut e, mut tx, _s) = rig();
        assert!(tx.push(Command::SetSong(two_tracks_song(vec![]))).is_ok());
        assert!(tx
            .push(Command::SetPdc {
                track: 0,
                pdc: Box::new(Pdc::new(100, 50)),
            })
            .is_ok());
        e.drain_commands();
        let mut first = None;
        for i in 0..400 {
            if i == 10 {
                e.in_l[0] = 0.5;
                e.in_r[0] = -0.5;
                e.touched[0] = true;
                e.dirty.push(0);
            }
            let (l, r) = e.mix_strips();
            if first.is_none() && l != 0.0 {
                assert!((l - 0.5).abs() < 1e-6 && (r + 0.5).abs() < 1e-6, "{l} {r}");
                first = Some(i);
            }
        }
        assert_eq!(first, Some(10 + 150));

        // 64-bit sums: 1000 and -1000 cancel and what was between them is still there (in
        // 32 bits the 0.00001 would be lost: the spacing of numbers near 1000 is 0.00006).
        let (mut e, _tx, _s) = rig();
        for (t, v) in [(0usize, 1000.0f64), (1, 0.00001), (2, -1000.0)] {
            e.in_l[t] = v;
            e.touched[t] = true;
            e.dirty.push(t as u16);
        }
        let (l, _) = e.mix_strips();
        assert!((l - 0.00001).abs() < 1e-12, "{l}");
        assert!(e.dirty.is_empty() && e.in_l[0] == 0.0);
        // Garbage: the old compensation comes back through the queue, and a track past the
        // end is ignored.
        let (mut e, mut tx, _s) = rig();
        for pdc in [Pdc::new(1, 1), Pdc::new(2, 2)] {
            assert!(tx
                .push(Command::SetPdc {
                    track: 3,
                    pdc: Box::new(pdc)
                })
                .is_ok());
        }
        assert!(tx
            .push(Command::SetPdc {
                track: 9000,
                pdc: Box::new(Pdc::new(5, 5))
            })
            .is_ok());
        render(&mut e, 0.01);
        assert_eq!(e.pdc[3].as_ref().map(|p| p.lengths()), Some((2, 2)));
    }

    /// One-bin DFT magnitude of `samples` at `hz` (the engine's 48 kHz rate).
    fn energy_at(samples: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (n, x) in samples.iter().enumerate() {
            let phase = std::f32::consts::TAU * hz * n as f32 / 48_000.0;
            re += x * phase.cos();
            im -= x * phase.sin();
        }
        (re * re + im * im).sqrt() / samples.len() as f32
    }

    /// Mean absolute first difference: grows with high-frequency content (key click, noise).
    fn roughness(samples: &[f32]) -> f32 {
        samples.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / samples.len() as f32
    }

    fn organ(drawbars: [u8; 9]) -> SynthPatch {
        SynthPatch {
            voice: VoiceKind::DrawbarOrgan,
            drawbars,
            ..SynthPatch::default()
        }
    }

    #[test]
    fn drawbar_organ_plays_the_selected_harmonics() {
        // A4: the 8' drawbar is the 440 Hz fundamental, the 16' drawbar the octave below.
        let eight = play_note_with(organ([0, 0, 8, 0, 0, 0, 0, 0, 0]), 69, 24_000);
        let base = energy_at(&eight, 440.0);
        assert!(base > 0.008, "fundamental {base}");
        assert!(energy_at(&eight, 220.0) < base * 0.1);
        assert!(energy_at(&eight, 880.0) < base * 0.1);

        let sixteen = play_note_with(organ([8, 0, 0, 0, 0, 0, 0, 0, 0]), 69, 24_000);
        let sub = energy_at(&sixteen, 220.0);
        assert!(sub > 0.008, "sub-octave {sub}");
        assert!(energy_at(&sixteen, 440.0) < sub * 0.1);
    }

    #[test]
    fn organ_percussion_decays_after_the_attack() {
        let patch = SynthPatch {
            percussion: 3,
            percussion_decay: 0.1,
            percussion_level: 1.0,
            ..organ([0, 0, 8, 0, 0, 0, 0, 0, 0])
        };
        let samples = play_note_with(patch, 69, 24_000);
        // The steady 8' drawbar has no third harmonic, so 1320 Hz is percussion only.
        let early = energy_at(&samples[..4_800], 1_320.0);
        let late = energy_at(&samples[19_200..], 1_320.0);
        assert!(early > late * 5.0, "early {early}, late {late}");
        assert!(late < early * 0.2);
    }

    #[test]
    fn organ_key_click_is_a_short_transient() {
        let without = play_note_with(organ([0, 0, 8, 0, 0, 0, 0, 0, 0]), 69, 24_000);
        let patch = SynthPatch {
            key_click: 1.0,
            ..organ([0, 0, 8, 0, 0, 0, 0, 0, 0])
        };
        let with = play_note_with(patch, 69, 24_000);
        // The click is high-frequency noise for a few milliseconds; the tone is a slow 440 Hz
        // sine. Compare the first two milliseconds with and without the click.
        let clicked = roughness(&with[..96]);
        let plain = roughness(&without[..96]);
        assert!(clicked > plain * 1.5, "clicked {clicked}, plain {plain}");
        // And it is gone by half a second.
        assert!(roughness(&with[19_200..]) < clicked * 0.5);
    }

    #[test]
    fn organ_leslie_modulates_the_amplitude() {
        fn swing(samples: &[f32]) -> f32 {
            // Ratio of the loudest 21 ms window to the quietest, over steady tone.
            let windows: Vec<f32> = samples[9_600..19_200]
                .chunks(1_024)
                .map(|w| (w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt())
                .collect();
            let loud = windows.iter().copied().fold(0.0f32, f32::max);
            let quiet = windows.iter().copied().fold(f32::MAX, f32::min);
            loud / quiet.max(1e-9)
        }

        let still = play_note_with(organ([0, 0, 8, 0, 0, 0, 0, 0, 0]), 69, 24_000);
        let moving = play_note_with(
            SynthPatch {
                leslie: 2,
                leslie_depth: 1.0,
                ..organ([0, 0, 8, 0, 0, 0, 0, 0, 0])
            },
            69,
            24_000,
        );
        assert!(swing(&still) < 1.1, "still {}", swing(&still));
        assert!(
            swing(&moving) > swing(&still) * 1.3,
            "moving {} still {}",
            swing(&moving),
            swing(&still)
        );
    }
}

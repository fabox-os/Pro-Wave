//! ProWave Studio real-time engine.
//!
//! Logic Pro equivalent: transport + software-instrument playback + metronome (Klopfgeist).
//! The UI talks to the engine only through [`Command`]s on a lock-free SPSC queue and reads
//! state back through a lock-free triple buffer ([`StateReader`]) and atomics ([`Shared`]); the audio callback never locks, allocates or does I/O.
#![deny(clippy::unwrap_used, clippy::expect_used)]

// Debug test builds abort if anything inside `assert_no_alloc(..)` allocates or frees.
#[cfg(all(test, debug_assertions))]
#[global_allocator]
static ALLOC_GUARD: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

mod analysis;
pub mod breakwater;
pub mod capstone;
#[cfg(not(target_arch = "wasm32"))]
mod capture;
mod clock;
mod convolver;
mod core;
pub mod deepwater;
mod disk;
pub mod drum_machine;
pub mod dustbowl;
pub mod epiano;
mod flac;
mod flex;
mod fx;
mod gain_smoothing;
pub mod hornet;
pub mod hydrogen;
mod instrument;
pub mod ir_file;
pub mod kestrel_eq;
mod live_input;
mod lookout;
#[cfg(not(target_arch = "wasm32"))]
mod mapped;
mod monitor;
pub mod mosaic;
mod mtc;
mod output;
mod pcm_export;
pub mod plugin;
pub mod plumbline;
mod preview;
pub mod pult_eq;
pub mod riptide;
mod routing;
pub mod sample_file;
pub mod sampler;
pub mod scale_tuning;
mod sf2;
pub mod skimmer;
#[cfg_attr(
    not(any(target_os = "macos", target_os = "linux", windows)),
    allow(dead_code)
)]
mod slipstream;
#[cfg(target_os = "linux")]
mod slipstream_alsa;
#[cfg(windows)]
mod slipstream_wasapi;
mod soundfont;
mod synth;
mod tempo_map;
pub mod tidegauge;
pub mod tideswing;
mod triple;
pub mod utility_fx;
pub mod vortex_pulse;
#[cfg(windows)]
mod wasapi;
pub mod whitecap;

pub use crate::analysis::{tempo_curve, Analysis, Analyzer, TempoEstimate, STRENGTH_RATE};
#[cfg(all(feature = "test-fixtures", not(target_arch = "wasm32")))]
pub use crate::capture::SyntheticInput;
#[cfg(not(target_arch = "wasm32"))]
pub use crate::capture::{
    input_devices, Capture, CaptureError, InputInfo, InputSource, Recorded, MAX_INPUT_CHANNELS,
};
pub use crate::clock::{song_position, tick_index, ClockMessage, TICKS_PER_BEAT};
pub use crate::convolver::{
    ir_preview, ir_preview_with, ir_samples, ir_samples_with, ir_seconds, sd, volume_env,
    Convolver, BLOCK as CONVOLVER_BLOCK, IR_NAMES, IR_PARAMS, MAX_IR_SECONDS,
};
pub use crate::core::{
    dsp_load, AudioClip, CaptureSink, ClipEdit, ClipSlot, Command, ControlEvent, EngineCore,
    EngineState, FadeCurve, Garbage, MidiOutEvent, NoteEvent, Shared, Song, StateReader, TrackMix,
    MASTER_TRACK, MAX_TRACKS,
};
pub use crate::disk::{
    ring_blocks_for, AudioError, AudioFile, DiskThread, FileSpan, RING_BLOCKS, RING_BLOCKS_MAX,
};
pub use crate::flac::{encode_flac, write_flac, write_flac_dithered};
pub use crate::flex::{
    detect_notes, hz_to_midi, pitch_track, shift_pitch, shift_pitch_keeping, warp, write_wav,
    DetectedNote, FlexMode, PitchShift, WarpPoint, MAX_POINTS as MAX_FLEX_POINTS,
};
pub use crate::fx::{
    eq_response_db, response_db, Chain, Fx, FxKind, ParamInfo, Pdc, AMP_CABS, AMP_MODELS,
    MAX_FX_PARAMS, MAX_INSERTS,
};
pub use crate::instrument::{
    BlockInstrument, InstrumentEvent, InstrumentSlot, INSTRUMENT_BLOCK, MAX_INSTRUMENT_EVENTS,
};
pub use crate::live_input::{clock_us, LiveEvent, LiveKind, LiveSender, LIVE_QUEUE};
pub use crate::lookout::{
    ink, lookout, Canvas, Fft, InkSettings, LookoutMap, PitchScale, INK_FFT, INK_HOP,
    MAX_INK_SECONDS,
};
pub use crate::monitor::{InputFeed, MonitorTrack, MAX_MONITORS};
pub use crate::mtc::{
    full_frame, quarter_frame_data, rate_code, rate_of_code, MtcDecoder, MtcEvent, MtcGenerator,
    MtcMessage,
};
pub use crate::output::{
    buffer_choices, buffer_range, output_devices, peak_of, Engine, EngineError, OutputDevice,
    BUFFER_CHOICES,
};
pub use crate::pcm_export::{write_pcm_wav, PcmDepth};
pub use crate::plugin::{BlockEffect, HostPosition, PLUGIN_BLOCK};
pub use crate::preview::{read_preview, MAX_PREVIEW_FRAMES, MAX_PREVIEW_SECONDS};
pub use crate::routing::{
    curve_shape, lane_value, send_gain, AutoLane, AutoPoint, AutoTarget, Route, SendSpec,
    MAX_AUTO_POINTS, MAX_BUSES, MAX_SENDS,
};
pub use crate::scale_tuning::ScaleTuning;
pub use crate::soundfont::{
    PresetInfo, SfPlayer, SoundFontBank, MAX_SOUNDFONT_BYTES, PITCH_BEND_CONTROL,
};
pub use crate::synth::{Kit, SynthPatch, VoiceKind, Wave};
pub use crate::tempo_map::{
    MusicalPosition, SignatureEvent, Smpte, SmpteRate, TempoCurve, TempoEvent, TempoMap, MAX_BPM,
    MIN_BPM,
};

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
mod capture;
mod capture_config;
mod clock;
mod convolver;
mod core;
mod curve;
pub mod deepwater;
mod disk;
pub mod drum_machine;
/// The synthesized acoustic drum kits of Drum Kit Designer.
pub use prowave_drumkit as drumkit;
pub mod dustbowl;
pub mod epiano;
mod flac;
mod flex;
mod flex_modes;
mod flex_shape;
mod fx;
mod gain_smoothing;
pub mod hornet;
pub mod hydrogen;
pub mod ir_file;
pub mod kestrel_eq;
mod key_delay;
#[cfg(target_os = "linux")]
pub mod linux_audio;
mod lookout;
mod loopback;
#[cfg(not(target_arch = "wasm32"))]
mod mapped;
pub mod mastering;
pub mod memfs;
mod monitor;
pub mod mosaic;
mod mtc;
mod output;
mod pan;
pub mod plugin;
pub mod plugin_instrument;
mod plugin_outputs;
pub mod plumbline;
pub mod pult_eq;
pub mod riptide;
mod routing;
pub mod sample_file;
pub mod sampler;
mod send_pdc;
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
pub mod stems;
mod synth;
mod tempo_map;
pub mod tidegauge;
pub mod tideswing;
mod triple;
pub mod vortex_pulse;
#[cfg(windows)]
mod wasapi;
pub mod whitecap;

/// Live Loops and the Remix FX: what [`Command::Live`] takes.
pub use prowave_live as live;
/// The Dolby Atmos room: what [`Command::Spatial`] takes.
pub use prowave_spatial as spatial;

pub use crate::analysis::{
    tempo_curve, transients, Analysis, Analyzer, TempoEstimate, STRENGTH_RATE,
};
pub use crate::capture::{
    input_devices, Capture, CaptureError, InputInfo, InputSource, Recorded, SyntheticInput,
    MAX_INPUT_CHANNELS,
};
pub use crate::clock::{song_position, tick_index, ClockMessage, TICKS_PER_BEAT};
pub use crate::convolver::{
    ir_preview, ir_preview_with, ir_samples, ir_samples_with, ir_seconds, sd, volume_env,
    Convolver, BLOCK as CONVOLVER_BLOCK, IR_NAMES, IR_PARAMS, MAX_IR_SECONDS,
};
pub use crate::core::{
    available_threads, dsp_load, AudioClip, CaptureSink, ClipEdit, Command, ControlEvent,
    EngineCore, EngineState, FadeCurve, FxTap, Garbage, MidiOutEvent, NoteEvent, Pool, Preview,
    Shared, Song, SpatialCapture, SpatialCommand, StateReader, TrackMix, CAPTURE_PER_OBJECT,
    MASTER_TRACK, MAX_THREADS, MAX_TRACKS,
};
pub use crate::curve::{curve_shape, Handles};
pub use crate::disk::{
    ring_blocks_for, AudioError, AudioFile, DiskThread, FileSpan, RING_BLOCKS, RING_BLOCKS_MAX,
};
pub use crate::flac::{encode_flac, encode_flac_int, write_flac, write_flac_int};
pub use crate::flex::{
    detect_notes, hz_to_midi, pitch_track, shift_pitch, shift_pitch_keeping, warp, wav_bytes,
    write_wav, DetectedNote, FlexMode, PitchShift, WarpPoint, MAX_POINTS as MAX_FLEX_POINTS,
};
pub use crate::flex_modes::{uses_transients, warp_with, FlexParams};
pub use crate::flex_shape::{render_pitch, NoteShape};
pub use crate::fx::{
    eq_response_db, response_db, Chain, Fx, FxKind, ParamInfo, Pdc, AMP_CABS, AMP_MODELS,
    MAX_FX_PARAMS, MAX_INSERTS,
};
pub use crate::lookout::{
    ink, lookout, Canvas, Fft, InkSettings, LookoutMap, PitchScale, INK_FFT, INK_HOP,
    MAX_INK_SECONDS,
};
pub use crate::loopback::{measure_loopback, LoopbackError, Measurement};
pub use crate::monitor::{InputFeed, MonitorTrack, MAX_MONITORS};
pub use crate::mtc::{
    full_frame, quarter_frame_data, rate_code, rate_of_code, MtcDecoder, MtcEvent, MtcGenerator,
    MtcMessage,
};
pub use crate::output::{
    buffer_choices, buffer_range, output_devices, peak_of, Engine, EngineError, OutputDevice,
    BUFFER_CHOICES,
};
pub use crate::output::{JACK_DEVICE, PIPEWIRE_DEVICE};
pub use crate::pan::pan_gains;
pub use crate::plugin::{BlockEffect, HostPosition, PLUGIN_BLOCK};
pub use crate::plugin_instrument::BlockInstrument;
pub use crate::routing::{
    lane_value, send_gain, AutoLane, AutoPoint, AutoTarget, Route, SendSpec, SendTap,
    MAX_AUTO_POINTS, MAX_BUSES, MAX_SENDS,
};
pub use crate::send_pdc::SendDelays;
pub use crate::soundfont::{
    PresetInfo, SfPlayer, SoundFontBank, MAX_SOUNDFONT_BYTES, PITCH_BEND_CONTROL,
};
pub use crate::synth::{Kit, SynthPatch, VoiceKind, Wave};
pub use crate::tempo_map::{
    MusicalPosition, SignatureEvent, Smpte, SmpteRate, TempoCurve, TempoEvent, TempoMap, MAX_BPM,
    MIN_BPM,
};

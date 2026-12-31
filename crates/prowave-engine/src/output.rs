//! cpal output: owns the stream, the command producer and the shared state.
use crate::core::{
    dsp_load, AudioClip, ClipEdit, Command, EngineCore, EngineState, Garbage, MidiOutEvent, Shared,
    StateReader,
};
use crate::disk::{AudioError, AudioFile, DiskThread, FileSpan};
use crate::mtc::MtcMessage;
use crate::preview::{preview_channel, PreviewMixer, PreviewQueue};
use crate::sample_file::SampleData;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, Error, ErrorKind, FromSample, OutputCallbackInfo, SampleFormat, SizedSample,
    Stream, StreamConfig, SupportedBufferSize,
};
use rtrb::{Producer, RingBuffer};
use std::fmt;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

const MAX_BLOCK_FRAMES: usize = 8192;
const GARBAGE_CAPACITY: usize = 32;

/// UI-side queue accounting: each accepted state replacement reserves one return slot.
struct CommandQueue {
    tx: Producer<Command>,
    garbage: rtrb::Consumer<Garbage>,
    credits: usize,
    snapshot: Option<(u64, Option<Box<crate::InstrumentSlot>>)>,
    snapshot_token: Option<u64>,
}

impl CommandQueue {
    fn collect(&mut self) {
        while let Ok(garbage) = self.garbage.pop() {
            self.credits += 1;
            if let Garbage::InstrumentSnapshot { token, slot } = garbage {
                if self.snapshot_token == Some(token) {
                    self.snapshot = Some((token, slot));
                }
            }
        }
    }
    fn send(&mut self, cmd: Command) -> bool {
        self.collect();
        let retires = cmd.retires_state();
        if retires && self.credits == 0 {
            return false;
        }
        if self.tx.push(cmd).is_err() {
            return false;
        }
        if retires {
            self.credits -= 1;
        }
        true
    }
}

#[cfg(test)]
mod queue_tests {
    use super::*;

    #[test]
    fn reserves_reclamation_capacity_and_recovers_after_collection() {
        let (tx, mut rx) = RingBuffer::new(8);
        let (mut gtx, garbage) = RingBuffer::new(1);
        let mut queue = CommandQueue {
            tx,
            garbage,
            credits: 1,
            snapshot: None,
            snapshot_token: None,
        };
        assert!(queue.send(Command::SetSong(Box::default())));
        assert!(!queue.send(Command::SetTempoMap(Box::default())));
        // Transport is still deliverable even when all reclamation credits are reserved.
        assert!(queue.send(Command::Stop));
        assert!(matches!(rx.pop(), Ok(Command::SetSong(_))));
        assert!(matches!(rx.pop(), Ok(Command::Stop)));
        assert!(gtx.push(Garbage::Song(Box::default())).is_ok());
        assert!(queue.send(Command::SetTempoMap(Box::default())));
        assert_eq!(queue.credits, 0);
        assert!(matches!(rx.pop(), Ok(Command::SetTempoMap(_))));
    }

    #[test]
    fn rejected_command_does_not_consume_a_reclamation_credit() {
        let (tx, mut rx) = RingBuffer::new(1);
        let (_gtx, garbage) = RingBuffer::new(1);
        let mut queue = CommandQueue {
            tx,
            garbage,
            credits: 1,
            snapshot: None,
            snapshot_token: None,
        };
        assert!(queue.send(Command::Play));
        assert!(!queue.send(Command::SetNotes(vec![])));
        assert_eq!(queue.credits, 1);
        assert!(rx.pop().is_ok());
        assert!(queue.send(Command::SetNotes(vec![])));
        assert_eq!(queue.credits, 0);
    }
}

#[cfg(test)]
mod buffer_tests {
    use super::*;

    #[test]
    fn choices_are_the_powers_of_two_the_device_supports() {
        assert_eq!(buffer_choices(None), vec![32, 64, 128, 256, 512, 1024]);
        assert_eq!(buffer_choices(Some((16, 512))), vec![32, 64, 128, 256, 512]);
        assert_eq!(buffer_choices(Some((2048, 4096))), Vec::<u32>::new());
        assert_eq!(buffer_choices(Some((32, 1024))), BUFFER_CHOICES.to_vec());
    }

    #[test]
    fn a_requested_buffer_is_limited_to_the_device_range() {
        assert_eq!(clamp_buffer(64, None), 64);
        assert_eq!(clamp_buffer(4, Some((16, 8192))), 16);
        assert_eq!(clamp_buffer(100_000, Some((16, 8192))), 8192);
        assert_eq!(clamp_buffer(0, None), 1, "never a zero-frame callback");
        // A broken range never panics; the upper end wins.
        assert_eq!(clamp_buffer(64, Some((512, 128))), 128);
    }

    #[test]
    fn an_unknown_output_device_is_an_error_not_a_panic() {
        assert!(Engine::start_on(Some("no such output device"), None).is_err());
    }

    #[test]
    fn listing_the_outputs_never_panics_and_ids_are_usable() {
        for device in output_devices() {
            assert!(!device.id.is_empty());
            assert!(device.id.len() <= MAX_DEVICE_ID_CHARS);
        }
    }
}

#[derive(Debug)]
pub enum EngineError {
    NoOutputDevice,
    UnsupportedSampleFormat(String),
    Backend(String),
    AudioFile(String),
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoOutputDevice => write!(f, "no audio output device available"),
            Self::UnsupportedSampleFormat(s) => write!(f, "unsupported sample format {s}"),
            Self::Backend(s) => write!(f, "audio backend error: {s}"),
            Self::AudioFile(s) => write!(f, "audio file error: {s}"),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<AudioError> for EngineError {
    fn from(error: AudioError) -> Self {
        Self::AudioFile(error.to_string())
    }
}

/// Decodes `file` off the audio thread and returns its maximum absolute sample value.
/// Use `20 * log10(peak)` to calculate the non-destructive gain for normalization.
pub fn peak_of(file: &AudioFile) -> Result<f32, EngineError> {
    file.peak().map_err(EngineError::from)
}

/// The I/O buffer sizes the app offers, in samples (Logic Pro: Settings > Audio).
pub const BUFFER_CHOICES: [u32; 6] = [32, 64, 128, 256, 512, 1024];

/// Longest device id the app accepts; a longer one is skipped rather than stored.
const MAX_DEVICE_ID_CHARS: usize = 256;

/// An audio output device of this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputDevice {
    /// Identifies the device to [`Engine::start_on`] (the system's own id).
    pub id: String,
    /// The name to show.
    pub name: String,
}

fn device_label(d: &cpal::Device) -> String {
    d.description()
        .map(|d| d.name().to_string())
        .or_else(|_| d.id().map(|i| i.to_string()))
        .unwrap_or_else(|_| "Output".into())
}

/// The output devices of the default audio system. Empty when there are none or the system
/// cannot be asked; never panics.
pub fn output_devices() -> Vec<OutputDevice> {
    let host = cpal::default_host();
    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    devices
        .filter_map(|d| {
            let id = d.id().ok()?.to_string();
            if id.is_empty() || id.len() > MAX_DEVICE_ID_CHARS {
                return None;
            }
            Some(OutputDevice {
                name: device_label(&d),
                id,
            })
        })
        .collect()
}

/// The default audio system's output device with this id, if it is still there.
fn find_output(id: &str) -> Option<cpal::Device> {
    let host = cpal::default_host();
    host.output_devices()
        .ok()?
        .find(|d| d.id().is_ok_and(|i| i.to_string() == id))
}

/// The buffer sizes `device_id` (`None`: the default output) can take, in frames, from its
/// default configuration. `None` when the device does not say (or is not there).
pub fn buffer_range(device_id: Option<&str>) -> Option<(u32, u32)> {
    let device = match device_id {
        Some(id) => find_output(id)?,
        None => cpal::default_host().default_output_device()?,
    };
    let config = device.default_output_config().ok()?;
    match config.buffer_size() {
        SupportedBufferSize::Range { min, max } => Some((*min, *max)),
        SupportedBufferSize::Unknown => None,
    }
}

/// The [`BUFFER_CHOICES`] a device with `range` supports. Without a known range, all of them.
pub fn buffer_choices(range: Option<(u32, u32)>) -> Vec<u32> {
    BUFFER_CHOICES
        .into_iter()
        .filter(|&n| match range {
            Some((lo, hi)) => (lo..=hi).contains(&n),
            None => true,
        })
        .collect()
}

/// `n` frames, limited to what the device supports when its range is known. Never panics,
/// even for a range whose ends are in the wrong order.
pub fn clamp_buffer(n: u32, range: Option<(u32, u32)>) -> u32 {
    let n = n.max(1);
    match range {
        Some((lo, hi)) => n.max(lo).min(hi),
        None => n,
    }
}

/// The running audio output. Dropping it stops the sound.
enum Output {
    Cpal(#[allow(dead_code)] Stream),
    /// Windows: our own WASAPI stream with the smallest period the audio engine allows.
    #[cfg(windows)]
    Wasapi(#[allow(dead_code)] crate::wasapi::LowLatencyStream),
    /// macOS: Slipstream, one Core Audio callback for the default output and its input. Holds
    /// the monitoring feed until the app takes it.
    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    Slipstream(
        #[allow(dead_code)] crate::slipstream::Stream,
        Option<Box<crate::monitor::InputFeed>>,
    ),
    /// No device: the engine is driven by [`Engine::render_offline`].
    Offline,
}

/// UI-thread handle. Not `Send` on some platforms (cpal `Stream`); keep it on the UI thread.
pub struct Engine {
    /// The sending end of the live note queue, until the interface takes it.
    live_in: Option<crate::live_input::LiveSender>,
    commands: CommandQueue,
    preview: Option<PreviewQueue>,
    shared: Arc<Shared>,
    state: StateReader,
    midi_out: Option<rtrb::Consumer<MidiOutEvent>>,
    mtc_out: Option<rtrb::Consumer<MtcMessage>>,
    clock_out: Option<rtrb::Consumer<crate::clock::ClockMessage>>,
    sample_rate: u32,
    device_name: String,
    /// The id the engine was opened with, `None` for the system's default output.
    device_id: Option<String>,
    /// The buffer size asked for (clamped to the device), `None` for the device's default.
    buffer_frames: Option<u32>,
    _output: Output,
    disk: DiskThread,
    /// The core of an offline engine (see [`Engine::offline`]), which nothing else runs.
    offline: Option<Box<EngineCore>>,
}

/// Renders the engine into a device buffer of any sample format and channel count. Lives on
/// the audio thread; never allocates after it is made.
pub(crate) struct Renderer {
    core: EngineCore,
    shared: Arc<Shared>,
    preview: PreviewMixer,
    scratch: Vec<f32>,
    channels: usize,
    sample_rate: u32,
}

impl Renderer {
    pub(crate) fn new(
        core: EngineCore,
        shared: Arc<Shared>,
        channels: usize,
        sample_rate: u32,
        preview: PreviewMixer,
    ) -> Self {
        Self {
            core,
            shared,
            preview,
            // Pre-allocated once, before the stream starts; the callback never allocates.
            scratch: vec![0f32; MAX_BLOCK_FRAMES * 2],
            channels: channels.max(1),
            sample_rate,
        }
    }

    /// Fills `data` (interleaved, `channels` per frame). `output_latency_us` is the delay from
    /// now until the first frame is heard, if the device says.
    pub(crate) fn fill<T: SizedSample + FromSample<f32>>(
        &mut self,
        data: &mut [T],
        output_latency_us: u32,
    ) {
        // `Instant::now` reads the OS monotonic clock (no lock, no allocation).
        let started = Instant::now();
        let channels = self.channels;
        self.core
            .set_device_info((data.len() / channels) as u32, output_latency_us);
        for chunk in data.chunks_mut(MAX_BLOCK_FRAMES * channels) {
            let frames = chunk.len() / channels;
            let buf = &mut self.scratch[..frames * 2];
            let core = &mut self.core;
            let preview = &mut self.preview;
            let rate = self.sample_rate;
            assert_no_alloc::assert_no_alloc(|| {
                core.process(buf);
                // The core already sent bounce/capture and meter frames. Browser audition is
                // heard only by the output device, never in the project or its exports.
                preview.mix(buf, rate);
            });
            for (i, frame) in chunk.chunks_exact_mut(channels).enumerate() {
                let (l, r) = (buf[i * 2], buf[i * 2 + 1]);
                for (c, s) in frame.iter_mut().enumerate() {
                    *s = T::from_sample(match c {
                        0 => l,
                        1 => r,
                        _ => 0.0,
                    });
                }
            }
        }
        let load = dsp_load(started.elapsed(), data.len() / channels, self.sample_rate);
        self.shared.record_dsp_load(load);
    }
}

impl Engine {
    /// The queue live notes go straight to the engine by (see [`crate::live_input`]); there is
    /// one, `None` once taken.
    pub fn take_live_input(&mut self) -> Option<crate::live_input::LiveSender> {
        self.live_in.take()
    }

    /// macOS, Linux and Windows: starts Slipstream on the system's default output (see `slipstream.rs`): the
    /// output and the same device's input in one callback, so monitoring has no drift. An
    /// error means the caller should start the usual way.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub fn start_slipstream(buffer_frames: Option<u32>) -> Result<Self, EngineError> {
        let (device, format) =
            crate::slipstream::probe(buffer_frames).map_err(EngineError::Backend)?;
        let (tx, rx) = RingBuffer::<Command>::new(1024);
        let (gtx, grx) = RingBuffer::<Garbage>::new(GARBAGE_CAPACITY);
        let shared = Arc::new(Shared::new());
        let mut core = EngineCore::new(format.rate, rx, gtx, shared.clone());
        let readers = core.take_readers();
        let state = readers
            .state
            .ok_or_else(|| EngineError::Backend("no state reader".into()))?;
        let (preview, preview_rt) = preview_channel();
        let renderer = Renderer::new(
            core,
            shared.clone(),
            format.out_channels,
            format.rate,
            preview_rt,
        );
        let (bridge, feed) = crate::slipstream::Bridge::new(renderer, &format);
        let stream = crate::slipstream::Stream::start(device, bridge, &format)
            .map_err(EngineError::Backend)?;
        Ok(Self {
            commands: CommandQueue {
                tx,
                garbage: grx,
                credits: GARBAGE_CAPACITY,
                snapshot: None,
                snapshot_token: None,
            },
            shared,
            state,
            midi_out: readers.midi,
            mtc_out: readers.mtc,
            clock_out: readers.clock,
            live_in: readers.live,
            sample_rate: format.rate,
            device_name: "Slipstream (system default output)".into(),
            device_id: None,
            buffer_frames: Some(format.buffer),
            _output: Output::Slipstream(stream, feed),
            disk: DiskThread::spawn(),
            preview: Some(preview),
            offline: None,
        })
    }

    /// Whether this engine runs on Slipstream, which monitors the input of its own device.
    pub fn is_slipstream(&self) -> bool {
        #[cfg(any(target_os = "macos", target_os = "linux", windows))]
        {
            matches!(self._output, Output::Slipstream(..))
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
        {
            false
        }
    }

    /// Slipstream's monitoring feed, once; send it with `Command::SetInput`. `None` on any
    /// other engine, when the device has no input, or when it was taken.
    pub fn take_slipstream_feed(&mut self) -> Option<Box<crate::monitor::InputFeed>> {
        #[cfg(any(target_os = "macos", target_os = "linux", windows))]
        if let Output::Slipstream(_, feed) = &mut self._output {
            return feed.take();
        }
        None
    }

    /// Starts on the default output device with the device's default buffer size.
    pub fn start() -> Result<Self, EngineError> {
        Self::start_with(None)
    }

    /// Starts on the output device `device_id` (an [`OutputDevice::id`]), or on the system's
    /// default output when it is `None`, which is exactly [`Engine::start_with`]. An id that is
    /// not there is an error, so the caller can fall back to the default. The Windows
    /// low-latency path is used for the default output only.
    pub fn start_on(
        device_id: Option<&str>,
        buffer_frames: Option<u32>,
    ) -> Result<Self, EngineError> {
        let Some(id) = device_id else {
            return Self::start_with(buffer_frames);
        };
        let device = find_output(id)
            .ok_or_else(|| EngineError::Backend(format!("output device {id} is not there")))?;
        Self::start_on_device(&device, buffer_frames).map(|mut engine| {
            engine.device_id = Some(id.to_string());
            engine
        })
    }

    /// The buffer size asked for, clamped to the device, in frames. `None` when the device's
    /// default was used. The size the callbacks actually get is `EngineState::block_frames`.
    pub fn buffer_frames(&self) -> Option<u32> {
        self.buffer_frames
    }

    /// The id the engine was opened on, `None` for the system's default output.
    pub fn device_id(&self) -> Option<&str> {
        self.device_id.as_deref()
    }

    /// Like [`Engine::start`], but asks for `buffer_frames` per callback (clamped to what the
    /// device supports). Smaller buffers lower latency (Logic: I/O Buffer Size).
    pub fn start_with(buffer_frames: Option<u32>) -> Result<Self, EngineError> {
        // Windows: the shared-mode audio engine's smallest period (often 2-3 ms instead of
        // 10 ms) without taking the device away from other programs. cpal below otherwise.
        #[cfg(windows)]
        if std::env::var_os("PROWAVE_NO_LOW_LATENCY").is_none() {
            match Self::start_wasapi(buffer_frames) {
                Ok(engine) => return Ok(engine),
                Err(e) => tracing::info!("low-latency output not available ({e}); using cpal"),
            }
        }
        let mut last = EngineError::NoOutputDevice;
        // The platform's default audio system first, then any other one that is available
        // (e.g. ALSA when a sound daemon is broken).
        let default_id = cpal::default_host().id();
        let mut ids = vec![default_id];
        ids.extend(
            cpal::available_hosts()
                .into_iter()
                .filter(|id| *id != default_id),
        );
        for id in ids {
            let Ok(host) = cpal::host_from_id(id) else {
                continue;
            };
            match Self::start_on_host(&host, buffer_frames) {
                Ok(engine) => return Ok(engine),
                Err(e) => {
                    tracing::warn!("audio system {id} failed: {e}");
                    last = e;
                }
            }
        }
        Err(last)
    }

    /// An engine with no sound card, for offline rendering: [`Engine::render_offline`] makes
    /// its audio as fast as the processor allows, with the same commands, streams and readers as
    /// a device engine. Nothing plays. It can be made on any thread, and needs no device.
    pub fn offline(sample_rate: u32) -> Result<Self, EngineError> {
        let (tx, rx) = RingBuffer::<Command>::new(1024);
        let (gtx, grx) = RingBuffer::<Garbage>::new(GARBAGE_CAPACITY);
        let shared = Arc::new(Shared::new());
        let mut core = EngineCore::new(sample_rate, rx, gtx, shared.clone());
        core.set_offline(true);
        let readers = core.take_readers();
        let state = readers
            .state
            .ok_or_else(|| EngineError::Backend("no state reader".into()))?;
        Ok(Self {
            commands: CommandQueue {
                tx,
                garbage: grx,
                credits: GARBAGE_CAPACITY,
                snapshot: None,
                snapshot_token: None,
            },
            shared,
            state,
            midi_out: readers.midi,
            mtc_out: readers.mtc,
            clock_out: readers.clock,
            live_in: readers.live,
            sample_rate,
            device_name: "offline".to_string(),
            device_id: None,
            buffer_frames: None,
            _output: Output::Offline,
            preview: None,
            disk: DiskThread::spawn(),
            offline: Some(Box::new(core)),
        })
    }

    /// Makes the next `out.len() / 2` frames of stereo audio on an [`Engine::offline`] engine
    /// (interleaved, left then right), with every command sent so far applied. Not in real time:
    /// the frames are as fast as the processor makes them, and a streamed region or a plug-in
    /// that runs in its own process waits for its data rather than letting silence through.
    /// Errors on an engine that plays on a device.
    pub fn render_offline(&mut self, out: &mut [f32]) -> Result<(), EngineError> {
        let core = self
            .offline
            .as_mut()
            .ok_or_else(|| EngineError::Backend("this engine plays on a device".into()))?;
        core.set_device_info((out.len() / 2) as u32, 0);
        assert_no_alloc::assert_no_alloc(|| core.process(out));
        Ok(())
    }

    /// Starts on the ASIO host (Windows builds with the `asio` feature only).
    /// Use this to avoid shared-mode WASAPI buffering when a native ASIO driver is available.
    #[cfg(all(windows, feature = "asio"))]
    pub fn start_asio_with(buffer_frames: Option<u32>) -> Result<Self, EngineError> {
        let host = cpal::host_from_id(cpal::HostId::Asio)
            .map_err(|error| EngineError::Backend(error.to_string()))?;
        Self::start_on_host(&host, buffer_frames)
    }

    /// Windows: starts Slipstream on the default output and input (see
    /// `slipstream_wasapi.rs`). An error means the caller should start the usual way.
    #[cfg(windows)]
    pub fn start_slipstream(buffer_frames: Option<u32>) -> Result<Self, EngineError> {
        let (tx, rx) = RingBuffer::<Command>::new(1024);
        let (gtx, grx) = RingBuffer::<Garbage>::new(GARBAGE_CAPACITY);
        let shared = Arc::new(Shared::new());
        let (preview, preview_rt) = preview_channel();
        let shared_rt = shared.clone();
        let make = move |sample_rate: u32, channels: usize| {
            let mut core = EngineCore::new(sample_rate, rx, gtx, shared_rt.clone());
            let readers = core.take_readers();
            (
                Renderer::new(core, shared_rt, channels, sample_rate, preview_rt),
                readers,
            )
        };
        let (stream, format, feed, readers) =
            crate::slipstream::start(buffer_frames, make).map_err(EngineError::Backend)?;
        let state = readers
            .state
            .ok_or_else(|| EngineError::Backend("no state reader".into()))?;
        Ok(Self {
            commands: CommandQueue {
                tx,
                garbage: grx,
                credits: GARBAGE_CAPACITY,
                snapshot: None,
                snapshot_token: None,
            },
            shared,
            state,
            midi_out: readers.midi,
            mtc_out: readers.mtc,
            clock_out: readers.clock,
            live_in: readers.live,
            sample_rate: format.rate,
            device_name: "Slipstream (system default output and input)".into(),
            device_id: None,
            buffer_frames: Some(format.buffer),
            _output: Output::Slipstream(stream, feed),
            disk: DiskThread::spawn(),
            preview: Some(preview),
            offline: None,
        })
    }

    #[cfg(windows)]
    fn start_wasapi(buffer_frames: Option<u32>) -> Result<Self, EngineError> {
        let (tx, rx) = RingBuffer::<Command>::new(1024);
        let (gtx, grx) = RingBuffer::<Garbage>::new(GARBAGE_CAPACITY);
        let shared = Arc::new(Shared::new());
        let shared_rt = shared.clone();
        let (preview, preview_rt) = preview_channel();
        let make = move |sample_rate: u32, channels: usize| {
            let mut core = EngineCore::new(sample_rate, rx, gtx, shared_rt.clone());
            let readers = core.take_readers();
            (
                Renderer::new(core, shared_rt, channels, sample_rate, preview_rt),
                readers,
            )
        };
        let (stream, info, readers) = crate::wasapi::LowLatencyStream::start(buffer_frames, make)
            .map_err(EngineError::Backend)?;
        let state = readers
            .state
            .ok_or_else(|| EngineError::Backend("no state reader".into()))?;
        tracing::info!(
            "audio output {} (WASAPI low latency, {} frames at {} Hz)",
            info.device_name,
            info.period_frames,
            info.sample_rate
        );
        Ok(Self {
            commands: CommandQueue {
                tx,
                garbage: grx,
                credits: GARBAGE_CAPACITY,
                snapshot: None,
                snapshot_token: None,
            },
            shared,
            state,
            midi_out: readers.midi,
            mtc_out: readers.mtc,
            clock_out: readers.clock,
            live_in: readers.live,
            sample_rate: info.sample_rate,
            device_name: info.device_name,
            device_id: None,
            buffer_frames: Some(info.period_frames),
            _output: Output::Wasapi(stream),
            preview: Some(preview),
            disk: DiskThread::spawn(),
            offline: None,
        })
    }

    fn start_on_host(host: &cpal::Host, buffer_frames: Option<u32>) -> Result<Self, EngineError> {
        let mut last = EngineError::NoOutputDevice;
        if let Some(device) = host.default_output_device() {
            match Self::start_on_device(&device, buffer_frames) {
                Ok(engine) => return Ok(engine),
                Err(e) => {
                    tracing::warn!("default audio output failed: {e}");
                    last = e;
                }
            }
        }
        // The default device can be missing or busy (common with raw ALSA on Linux): try
        // every other output device before giving up.
        if let Ok(devices) = host.output_devices() {
            for device in devices {
                let name = device.id().map(|i| i.to_string()).unwrap_or_default();
                match Self::start_on_device(&device, buffer_frames) {
                    Ok(engine) => {
                        tracing::info!("using audio output {name}");
                        return Ok(engine);
                    }
                    Err(e) => {
                        tracing::debug!("audio output {name} failed: {e}");
                        last = e;
                    }
                }
            }
        }
        Err(last)
    }

    /// Starts on `device`. If the requested buffer size is refused, retries with its default.
    fn start_on_device(
        device: &cpal::Device,
        buffer_frames: Option<u32>,
    ) -> Result<Self, EngineError> {
        match Self::start_device(device, buffer_frames) {
            Err(e) if buffer_frames.is_some() => {
                tracing::warn!("buffer size {buffer_frames:?} refused ({e}); using the default");
                Self::start_device(device, None)
            }
            other => other,
        }
    }

    fn start_device(
        device: &cpal::Device,
        buffer_frames: Option<u32>,
    ) -> Result<Self, EngineError> {
        let device_name = device
            .id()
            .map(|i| i.to_string())
            .unwrap_or_else(|_| "default".into());
        let supported = device
            .default_output_config()
            .map_err(|e| EngineError::Backend(e.to_string()))?;
        let format = supported.sample_format();
        let range = match supported.buffer_size() {
            SupportedBufferSize::Range { min, max } => Some((*min, *max)),
            SupportedBufferSize::Unknown => None,
        };
        let mut config: StreamConfig = supported.into();
        let buffer_frames = buffer_frames.map(|n| clamp_buffer(n, range));
        if let Some(n) = buffer_frames {
            config.buffer_size = BufferSize::Fixed(n);
        }
        let sample_rate = config.sample_rate;

        let (tx, rx) = RingBuffer::<Command>::new(1024);
        let (gtx, grx) = RingBuffer::<Garbage>::new(GARBAGE_CAPACITY);
        let shared = Arc::new(Shared::new());
        let mut core = EngineCore::new(sample_rate, rx, gtx, shared.clone());
        let readers = core.take_readers();
        let state = readers
            .state
            .ok_or_else(|| EngineError::Backend("no state reader".into()))?;
        let (preview, preview_rt) = preview_channel();
        let renderer = Renderer::new(
            core,
            shared.clone(),
            config.channels as usize,
            sample_rate,
            preview_rt,
        );

        let stream = match format {
            SampleFormat::F32 => build::<f32>(device, config, renderer),
            SampleFormat::I16 => build::<i16>(device, config, renderer),
            SampleFormat::U16 => build::<u16>(device, config, renderer),
            SampleFormat::I32 => build::<i32>(device, config, renderer),
            SampleFormat::U32 => build::<u32>(device, config, renderer),
            SampleFormat::I8 => build::<i8>(device, config, renderer),
            SampleFormat::U8 => build::<u8>(device, config, renderer),
            SampleFormat::F64 => build::<f64>(device, config, renderer),
            other => return Err(EngineError::UnsupportedSampleFormat(other.to_string())),
        }?;
        stream
            .play()
            .map_err(|e| EngineError::Backend(e.to_string()))?;
        Ok(Self {
            commands: CommandQueue {
                tx,
                garbage: grx,
                credits: GARBAGE_CAPACITY,
                snapshot: None,
                snapshot_token: None,
            },
            shared,
            state,
            midi_out: readers.midi,
            mtc_out: readers.mtc,
            clock_out: readers.clock,
            live_in: readers.live,
            sample_rate,
            device_name,
            device_id: None,
            buffer_frames,
            _output: Output::Cpal(stream),
            preview: Some(preview),
            disk: DiskThread::spawn(),
            offline: None,
        })
    }

    /// Queue a command (Logic: transport or project edit). Returns `false` if command or
    /// state-reclamation capacity is exhausted. The rejected command is freed here on the
    /// UI thread; callers must retry their desired change before marking it synchronized.
    pub fn send(&mut self, cmd: Command) -> bool {
        let ok = self.commands.send(cmd);
        if !ok {
            tracing::error!("engine command or reclamation queue full; command dropped");
        }
        ok
    }

    /// One pending stopped-transport snapshot at a time; the returned slot is exclusively UI-owned.
    pub fn request_instrument_snapshot(&mut self, track: u16, token: u64) -> bool {
        self.commands.collect();
        if self.commands.snapshot_token.is_some() {
            return false;
        }
        if !self.send(Command::TakeTrackInstrument { track, token }) {
            return false;
        }
        self.commands.snapshot_token = Some(token);
        true
    }
    pub fn take_instrument_snapshot(
        &mut self,
        token: u64,
    ) -> Option<Option<Box<crate::InstrumentSlot>>> {
        self.commands.collect();
        if self
            .commands
            .snapshot
            .as_ref()
            .is_some_and(|(t, _)| *t == token)
        {
            self.commands.snapshot_token = None;
            return self.commands.snapshot.take().map(|(_, slot)| slot);
        }
        None
    }
    /// Cancel interest; any already transferred slot is reclaimed on the UI thread.
    pub fn cancel_instrument_snapshot(&mut self, token: u64) {
        if self.commands.snapshot_token == Some(token) {
            self.commands.snapshot_token = None;
            self.commands.snapshot = None;
            self.commands.collect();
        }
    }

    /// Play a bounded, already decoded sample through the current output device. Does not
    /// start/stop transport, modify the project, or become part of a captured/offline bounce.
    /// Call on the UI thread after decoding with [`crate::read_preview`] in a background task.
    /// Busy queue, invalid sample and no-device (offline) errors are returned to the caller.
    pub fn preview(&mut self, sample: SampleData, gain: f32) -> Result<(), EngineError> {
        let preview = self.preview.as_mut().ok_or(EngineError::NoOutputDevice)?;
        preview.start(sample, gain).map_err(EngineError::Backend)
    }

    /// Stop browser audition (not the transport). Returns false if offline or queue is busy.
    pub fn stop_preview(&mut self) -> bool {
        self.preview.as_mut().is_some_and(PreviewQueue::stop)
    }

    /// Set linear audition gain, clamped to 0..1. Returns false if invalid, offline or busy.
    pub fn set_preview_gain(&mut self, gain: f32) -> bool {
        self.preview.as_mut().is_some_and(|p| p.gain(gain))
    }

    /// True for a queued/playing preview until it completes or Stop is accepted.
    pub fn preview_active(&self) -> bool {
        self.preview.as_ref().is_some_and(PreviewQueue::active)
    }

    /// The MIDI the engine sends to external instruments, once: the app plays it out on the
    /// tracks' ports. `None` after the first call.
    pub fn take_midi_out(&mut self) -> Option<rtrb::Consumer<MidiOutEvent>> {
        self.midi_out.take()
    }

    /// The MIDI Time Code the engine sends while [`Command::SetMtc`] has it on, once: the app
    /// plays it out on the project's MTC port. `None` after the first call.
    pub fn take_mtc_out(&mut self) -> Option<rtrb::Consumer<MtcMessage>> {
        self.mtc_out.take()
    }

    /// The MIDI Clock the engine sends while the song plays, once: the app plays it out on the
    /// project's clock port. `None` after the first call.
    pub fn take_clock_out(&mut self) -> Option<rtrb::Consumer<crate::clock::ClockMessage>> {
        self.clock_out.take()
    }

    pub fn shared(&self) -> &Shared {
        &self.shared
    }
    /// The playhead, transport and meters after the newest audio block, all from that block.
    pub fn state(&mut self) -> &EngineState {
        self.state.read()
    }
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    /// How busy the disk streaming thread has been lately, 0 to 1 (the app's HD meter): zero
    /// when the project has no audio regions.
    pub fn disk_load(&self) -> f32 {
        self.disk.load()
    }

    /// Streams `file` from disk as an audio region on `track` starting at `start_beat`.
    /// Put the result in [`crate::Song::with_clips`] and send it with `Command::SetSong`.
    pub fn stream_clip(&self, file: &AudioFile, track: u16, start_beat: f64) -> AudioClip {
        self.stream_clip_with(file, track, start_beat, ClipEdit::default())
    }

    /// [`Engine::stream_clip_with`] for a song with `clips_in_song` streamed regions in all:
    /// every clip buffers ahead as much as the song's 8 MiB prefetch budget allows
    /// (between 170 ms and 0.68 s), so a few regions stay safe against a held-up disk and
    /// hundreds of regions stay light. Pass the same count for every clip of the song.
    pub fn stream_clip_in(
        &self,
        file: &AudioFile,
        track: u16,
        start_beat: f64,
        edit: ClipEdit,
        clips_in_song: usize,
    ) -> AudioClip {
        self.stream_span_in(
            file,
            track,
            start_beat,
            edit,
            clips_in_song,
            FileSpan::default(),
        )
    }

    /// [`Engine::stream_clip_in`] for the part of `file` that `span` says: the clip starts
    /// `span.start` frames into the file and plays `span.len` of them (see [`FileSpan`]).
    pub fn stream_span_in(
        &self,
        file: &AudioFile,
        track: u16,
        start_beat: f64,
        edit: ClipEdit,
        clips_in_song: usize,
        span: FileSpan,
    ) -> AudioClip {
        self.disk.stream_span_with_ring(
            file,
            self.sample_rate,
            track,
            start_beat,
            edit,
            crate::disk::ring_blocks_for(clips_in_song),
            span,
        )
    }

    /// Streams an audio region with non-destructive gain, beat-based fades, and reverse.
    /// It buffers the most ahead; for a song with many regions use [`Engine::stream_clip_in`].
    pub fn stream_clip_with(
        &self,
        file: &AudioFile,
        track: u16,
        start_beat: f64,
        edit: ClipEdit,
    ) -> AudioClip {
        self.disk
            .stream_with(file, self.sample_rate, track, start_beat, edit)
    }
}

fn build<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut renderer: Renderer,
) -> Result<Stream, EngineError>
where
    T: SizedSample + FromSample<f32>,
{
    let shared = renderer.shared.clone();
    let err_fn = move |err: Error| match err.kind() {
        ErrorKind::Xrun => {
            shared.xruns.fetch_add(1, Ordering::Relaxed);
        }
        _ => tracing::error!("audio stream error: {err}"),
    };
    device
        .build_output_stream(
            config,
            move |data: &mut [T], info: &OutputCallbackInfo| {
                let ts = info.timestamp();
                let lat = ts
                    .playback
                    .duration_since(ts.callback)
                    .as_micros()
                    .min(u32::MAX as u128) as u32;
                renderer.fill(data, lat);
            },
            err_fn,
            None,
        )
        .map_err(|e| EngineError::Backend(e.to_string()))
}

#[cfg(test)]
mod offline_tests {
    use super::*;
    use crate::core::{
        AudioClip, CaptureSink, ClipEdit, EngineCore, NoteEvent, Shared, Song, TrackMix,
    };
    use crate::fx::{Chain, Fx, FxKind, MAX_FX_PARAMS};
    use crate::plugin::{BlockEffect, PLUGIN_BLOCK};
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;

    /// Frames of stereo audio rendered per call in these tests.
    const BLOCK: usize = 512;

    fn render(engine: &mut Engine, frames: usize) -> Vec<f32> {
        let mut out = vec![0f32; frames * 2];
        for block in out.chunks_mut(BLOCK * 2) {
            engine
                .render_offline(block)
                .unwrap_or_else(|e| panic!("an offline engine renders: {e}"));
        }
        out
    }

    /// Plays `commands` on a new offline engine at `sample_rate` and renders `frames`.
    fn run(sample_rate: u32, commands: Vec<Command>, frames: usize) -> (Vec<f32>, Engine) {
        let mut engine =
            Engine::offline(sample_rate).unwrap_or_else(|e| panic!("offline engine: {e}"));
        for c in commands {
            assert!(engine.send(c), "the command queue takes the commands");
        }
        let out = render(&mut engine, frames);
        (out, engine)
    }

    /// The commands that make a song from `notes` play from the start.
    fn song_play(notes: Vec<NoteEvent>, clips: Vec<AudioClip>) -> Vec<Command> {
        vec![
            Command::SetTempoMap(Box::default()),
            Command::SetSong(Box::new(
                Song::new(notes, vec![TrackMix::default()]).with_clips(clips),
            )),
            Command::SetPosition { beat: 0.0 },
            Command::Play,
        ]
    }

    fn note(start: f64, len: f64, pitch: u8) -> NoteEvent {
        NoteEvent {
            start_beat: start,
            end_beat: start + len,
            pitch,
            vel: 100,
            track: 0,
        }
    }

    fn temp_wav(name: &str, sample_rate: u32, frames: usize, f: impl Fn(usize) -> f32) -> PathBuf {
        let stereo: Vec<f32> = (0..frames)
            .flat_map(|n| {
                let s = f(n);
                [s, s]
            })
            .collect();
        let path =
            std::env::temp_dir().join(format!("prowave-offline-{}-{name}.wav", std::process::id()));
        crate::write_wav(&path, &stereo, sample_rate)
            .unwrap_or_else(|e| panic!("write the test WAV: {e}"));
        path
    }

    #[test]
    fn an_empty_song_renders_silence() {
        let (out, _engine) = run(48_000, song_play(Vec::new(), Vec::new()), 9_600);
        assert_eq!(out.len(), 9_600 * 2);
        assert!(out.iter().all(|s| *s == 0.0), "nothing plays");
    }

    #[test]
    fn a_note_renders_sound() {
        let (out, _engine) = run(
            48_000,
            song_play(vec![note(0.0, 4.0, 69)], Vec::new()),
            24_000,
        );
        let peak = out.iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.01, "an A4 for two beats is heard (peak {peak})");
        assert!(out.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn the_same_commands_render_the_same_frames() {
        let notes = || vec![note(0.0, 2.0, 60), note(1.0, 2.0, 64), note(2.5, 1.0, 67)];
        let (a, _) = run(48_000, song_play(notes(), Vec::new()), 48_000);
        let (b, _) = run(48_000, song_play(notes(), Vec::new()), 48_000);
        assert!(a.iter().any(|s| *s != 0.0));
        assert!(
            a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()),
            "two offline renders are bit-identical"
        );
    }

    #[test]
    fn a_streamed_region_comes_out_as_its_file_without_underruns() {
        // One second of a 440 Hz sine at the engine's rate, through the disk thread.
        let frames = 48_000;
        let path = temp_wav("same-rate", 48_000, frames, |n| {
            0.5 * (std::f32::consts::TAU * 440.0 * n as f32 / 48_000.0).sin()
        });
        let file = AudioFile::open(&path).unwrap_or_else(|e| panic!("open the test WAV: {e:?}"));
        let mut engine = Engine::offline(48_000).unwrap_or_else(|e| panic!("offline engine: {e}"));
        let clip = engine.stream_clip_in(&file, 0, 0.0, ClipEdit::default(), 1);
        for c in song_play(Vec::new(), vec![clip]) {
            assert!(engine.send(c));
        }
        let out = render(&mut engine, frames);
        let _ = std::fs::remove_file(&path);

        assert_eq!(
            engine.shared().underruns.load(Ordering::Relaxed),
            0,
            "no gaps"
        );
        // The master fader's level is the only gain between the file and the output.
        let gain = 0.8f32;
        let worst = (0..frames)
            .map(|n| {
                let source = 0.5 * (std::f32::consts::TAU * 440.0 * n as f32 / 48_000.0).sin();
                (out[2 * n] - gain * source).abs()
            })
            .fold(0f32, f32::max);
        assert!(
            worst < 1e-4,
            "every frame is the file's frame (worst error {worst})"
        );
    }

    #[test]
    fn a_region_from_a_file_at_another_rate_is_resampled_closely() {
        let frames = 44_100;
        let path = temp_wav("other-rate", 44_100, frames, |n| {
            0.5 * (std::f32::consts::TAU * 440.0 * n as f32 / 44_100.0).sin()
        });
        let file = AudioFile::open(&path).unwrap_or_else(|e| panic!("open the test WAV: {e:?}"));
        let mut engine = Engine::offline(48_000).unwrap_or_else(|e| panic!("offline engine: {e}"));
        let clip = engine.stream_clip_in(&file, 0, 0.0, ClipEdit::default(), 1);
        for c in song_play(Vec::new(), vec![clip]) {
            assert!(engine.send(c));
        }
        let out = render(&mut engine, 44_000);
        let _ = std::fs::remove_file(&path);

        assert_eq!(engine.shared().underruns.load(Ordering::Relaxed), 0);
        let worst = (0..44_000)
            .map(|m| {
                let t = m as f32 / 48_000.0;
                let want = 0.8 * 0.5 * (std::f32::consts::TAU * 440.0 * t).sin();
                (out[2 * m] - want).abs()
            })
            .fold(0f32, f32::max);
        assert!(
            worst < 5e-3,
            "linear resampling stays close (worst error {worst})"
        );
    }

    /// A plug-in that only records whether the engine told it about offline rendering.
    struct Recorder(Arc<AtomicBool>);

    impl BlockEffect for Recorder {
        fn set_param(&mut self, _index: usize, _norm: f32) {}
        fn process(
            &mut self,
            _in_l: &[f32],
            _in_r: &[f32],
            _out_l: &mut [f32],
            _out_r: &mut [f32],
        ) {
        }
        fn reset(&mut self) {}
        fn boxed_clone(&self) -> Option<Box<dyn BlockEffect>> {
            Some(Box::new(Recorder(Arc::clone(&self.0))))
        }
        fn set_offline(&mut self, offline: bool) {
            self.0.store(offline, Ordering::Relaxed);
        }
    }

    #[test]
    fn a_plug_in_in_a_track_is_told_about_offline_rendering() {
        let told = Arc::new(AtomicBool::new(false));
        let mut fx = Fx::new(FxKind::Plugin, [0.0; MAX_FX_PARAMS], false, 48_000.0);
        fx.set_plugin(Box::new(Recorder(Arc::clone(&told))));
        let chain = Chain::new(vec![fx]);
        let mut commands = song_play(Vec::new(), Vec::new());
        commands.push(Command::SetInserts {
            track: 0,
            chain: Box::new(chain),
        });
        let (_out, _engine) = run(48_000, commands, PLUGIN_BLOCK * 4);
        assert!(
            told.load(Ordering::Relaxed),
            "the plug-in waits for its blocks"
        );
    }

    /// The real-time path (a core that is not offline, handing its frames over with
    /// `Command::SetCapture`) hears exactly what the offline render makes: offline changes how
    /// the core waits for data, not what it plays.
    #[test]
    fn the_live_capture_is_bit_for_bit_the_offline_render() {
        let notes = || vec![note(0.0, 4.0, 60), note(1.0, 2.0, 67), note(2.5, 1.0, 72)];
        let frames = 24_000;
        let (offline, _) = run(48_000, song_play(notes(), Vec::new()), frames);

        let (mut tx, rx) = RingBuffer::<Command>::new(1024);
        let (trash_tx, _trash_rx) = RingBuffer::new(64);
        let mut core = EngineCore::new(48_000, rx, trash_tx, Arc::new(Shared::new()));
        let (captured_tx, mut captured) = RingBuffer::<[f32; 2]>::new(frames * 2);
        let sink = CaptureSink {
            frames: captured_tx,
            dropped: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        };
        assert!(tx.push(Command::SetCapture(Some(sink))).is_ok());
        for c in song_play(notes(), Vec::new()) {
            assert!(tx.push(c).is_ok());
        }
        let mut out = vec![0f32; frames * 2];
        for block in out.chunks_mut(BLOCK * 2) {
            core.process(block);
        }
        let mut heard = Vec::with_capacity(frames * 2);
        while let Ok(frame) = captured.pop() {
            heard.extend_from_slice(&frame);
        }
        assert_eq!(heard.len(), offline.len());
        assert!(
            heard
                .iter()
                .zip(&offline)
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "the capture and the offline render are identical"
        );
    }

    #[test]
    fn device_preview_plays_while_transport_is_stopped_and_never_reaches_capture_or_meters() {
        let (mut tx, rx) = RingBuffer::<Command>::new(16);
        let (trash_tx, _trash_rx) = RingBuffer::new(16);
        let shared = Arc::new(Shared::new());
        let mut core = EngineCore::new(48_000, rx, trash_tx, shared.clone());
        let mut state = core
            .take_readers()
            .state
            .unwrap_or_else(|| panic!("state reader"));
        let (capture_tx, mut capture) = RingBuffer::new(16);
        assert!(tx
            .push(Command::SetCapture(Some(CaptureSink {
                frames: capture_tx,
                dropped: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            })))
            .is_ok());
        let (mut ui, rt) = preview_channel();
        assert!(ui
            .start(SampleData::new(vec![[0.25, -0.5]; 4], 48_000), 1.0)
            .is_ok());
        let mut renderer = Renderer::new(core, shared, 2, 48_000, rt);
        let mut sound = [0.0f32; 8];
        assert_no_alloc::assert_no_alloc(|| renderer.fill(&mut sound, 0));
        assert_eq!(sound, [0.25, -0.5, 0.25, -0.5, 0.25, -0.5, 0.25, -0.5]);
        for _ in 0..4 {
            assert_eq!(capture.pop().ok(), Some([0.0, 0.0]));
        }
        let s = state.read();
        assert!(!s.playing);
        assert_eq!(s.position_beats, 0.0);
        assert_eq!(s.peaks, (0.0, 0.0));
        assert!(!ui.active());
    }

    #[test]
    fn preview_is_unavailable_to_offline_engine() {
        let mut engine = Engine::offline(48_000).unwrap_or_else(|e| panic!("offline: {e}"));
        let buffer = SampleData::new(vec![[0.5, -0.5]; 8], 48_000);
        assert!(matches!(
            engine.preview(buffer, 1.0),
            Err(EngineError::NoOutputDevice)
        ));
        assert!(!engine.preview_active());
        assert!(!engine.stop_preview());
        assert!(!engine.set_preview_gain(0.5));
        assert_eq!(render(&mut engine, 8), vec![0.0; 16]);
    }
}

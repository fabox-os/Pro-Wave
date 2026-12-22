//! The engine on our own JACK and PipeWire clients (see `crate::linux_audio`), offered as
//! output devices beside the ones cpal finds.

use super::{CommandQueue, Engine, EngineError, Output, OutputDevice, Renderer, GARBAGE_CAPACITY};
use crate::core::{Command, EngineCore, Garbage, Shared};
use crate::disk::DiskThread;
use crate::linux_audio::{jack, pipewire};
use crate::monitor::InputFeed;
use crate::slipstream::{Bridge, Format};
use rtrb::RingBuffer;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// The device ids of the two, as the app keeps them.
pub const JACK_DEVICE: &str = "native:jack";
pub const PIPEWIRE_DEVICE: &str = "native:pipewire";

/// A running client of ours.
pub(super) enum Running {
    Jack(#[allow(dead_code)] jack::Stream),
    PipeWire(#[allow(dead_code)] pipewire::Stream),
}

impl Running {
    /// Whether the callback carries the input too, so that the engine monitors it itself.
    pub(super) fn monitors(&self) -> bool {
        matches!(self, Running::Jack(_))
    }
}

/// The ones whose library is here and whose server answers.
pub(super) fn devices() -> Vec<OutputDevice> {
    let device = |id: &str, name: &str| OutputDevice {
        id: id.into(),
        name: name.into(),
    };
    let mut found = Vec::new();
    if jack::available() {
        found.push(device(JACK_DEVICE, "JACK"));
    }
    if pipewire::available() {
        found.push(device(PIPEWIRE_DEVICE, "PipeWire"));
    }
    found
}

/// An engine at `rate` and the renderer its callback will own; nothing calls it yet.
fn parts(rate: u32, name: &str) -> Result<(Engine, Renderer), EngineError> {
    let (tx, rx) = RingBuffer::<Command>::new(1024);
    let (gtx, grx) = RingBuffer::<Garbage>::new(GARBAGE_CAPACITY);
    let shared = Arc::new(Shared::new());
    let mut core = EngineCore::new(rate, rx, gtx, shared.clone());
    let readers = core.take_readers();
    let state = readers
        .state
        .ok_or_else(|| EngineError::Backend("no state reader".into()))?;
    let renderer = Renderer::new(core, shared.clone(), 2, rate);
    let engine = Engine {
        commands: CommandQueue {
            tx,
            garbage: grx,
            credits: GARBAGE_CAPACITY,
        },
        shared,
        state,
        midi_out: readers.midi,
        mtc_out: readers.mtc,
        clock_out: readers.clock,
        sample_rate: rate,
        device_name: name.into(),
        device_id: None,
        buffer_frames: None,
        _output: Output::Offline,
        disk: DiskThread::spawn(),
        offline: None,
    };
    Ok((engine, renderer))
}

fn running(
    mut engine: Engine,
    client: Running,
    feed: Option<Box<InputFeed>>,
    id: &str,
    buffer: u32,
) -> Engine {
    engine._output = Output::Native(client, feed);
    engine.device_id = Some(id.into());
    engine.buffer_frames = Some(buffer);
    engine
}

fn start_jack(buffer_frames: Option<u32>) -> Result<Engine, EngineError> {
    let (client, server) =
        jack::Client::open("ProWave", buffer_frames).map_err(EngineError::Backend)?;
    let (engine, renderer) = parts(server.rate, "JACK")?;
    let format = Format {
        rate: server.rate,
        in_rate: server.rate,
        out_channels: 2,
        in_channels: 2,
        buffer: server.buffer,
        latency_us: (f64::from(server.output_latency) / f64::from(server.rate) * 1e6) as u32,
    };
    let (bridge, feed) = Bridge::new(renderer, &format);
    let shared = engine.shared.clone();
    let stream = client
        .start(
            Box::new(bridge),
            Box::new(move || {
                shared.xruns.fetch_add(1, Ordering::Relaxed);
            }),
            &jack::Wiring::Physical,
        )
        .map_err(EngineError::Backend)?;
    Ok(running(
        engine,
        Running::Jack(stream),
        feed,
        JACK_DEVICE,
        server.buffer,
    ))
}

fn start_pipewire(buffer_frames: Option<u32>) -> Result<Engine, EngineError> {
    let (engine, renderer) = parts(pipewire::RATE, "PipeWire")?;
    let buffer = buffer_frames.unwrap_or(pipewire::DEFAULT_BUFFER);
    let format = Format {
        rate: pipewire::RATE,
        in_rate: pipewire::RATE,
        out_channels: 2,
        in_channels: 0,
        buffer,
        // The device behind the graph adds its own, which the stream is not told.
        latency_us: (f64::from(buffer) / f64::from(pipewire::RATE) * 1e6) as u32,
    };
    let (bridge, feed) = Bridge::new(renderer, &format);
    let stream =
        pipewire::Stream::start(Box::new(bridge), Some(buffer)).map_err(EngineError::Backend)?;
    Ok(running(
        engine,
        Running::PipeWire(stream),
        feed,
        PIPEWIRE_DEVICE,
        buffer,
    ))
}

/// Starts on [`JACK_DEVICE`] or [`PIPEWIRE_DEVICE`]; `None` for any other id.
pub(super) fn start(
    device_id: &str,
    buffer_frames: Option<u32>,
) -> Option<Result<Engine, EngineError>> {
    match device_id {
        JACK_DEVICE => Some(start_jack(buffer_frames)),
        PIPEWIRE_DEVICE => Some(start_pipewire(buffer_frames)),
        _ => None,
    }
}

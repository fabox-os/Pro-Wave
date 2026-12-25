//! Recording through our own JACK and PipeWire clients (see `crate::linux_audio`), listed as
//! inputs beside the ones cpal finds. Their callbacks fill the same rings as a device's, so
//! meters, files and monitoring work the same way.

use super::{push, push_monitor, Capture, CaptureError, InputInfo, Shared, MAX_INPUT_CHANNELS};
use crate::linux_audio::{jack, pipewire, pipewire_sources, Duplex};
use crate::output::{JACK_DEVICE, PIPEWIRE_DEVICE};
use rtrb::Producer;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// What a client's callback does with the input.
struct Tap {
    producer: Producer<f32>,
    monitor: Producer<f32>,
    shared: Arc<Shared>,
    channels: usize,
}

impl Duplex for Tap {
    fn block(&mut self, input: Option<&[f32]>, output: &mut [f32]) {
        output.fill(0.0);
        let Some(input) = input else { return };
        assert_no_alloc::assert_no_alloc(|| {
            push(input, self.channels, &mut self.producer, &self.shared);
            push_monitor(input, &mut self.monitor);
        });
    }

    fn set_latency(&mut self, microseconds: u32) {
        let lag = super::plausible_latency(u64::from(microseconds));
        self.shared.latency_us.store(lag as u32, Ordering::Relaxed);
    }
}

/// A capture and the callback that fills it, with `channels` channels at `rate`.
fn parts(channels: u16, rate: u32, id: &str, name: &str) -> (Capture, Box<Tap>) {
    let (mut capture, (producer, monitor)) = Capture::with_monitor(channels, rate);
    capture.device_id = id.into();
    capture.device_name = name.into();
    let tap = Box::new(Tap {
        producer,
        monitor,
        shared: capture.shared.clone(),
        channels: usize::from(channels.max(1)),
    });
    (capture, tap)
}

fn open_jack() -> Result<Capture, CaptureError> {
    let most = MAX_INPUT_CHANNELS;
    let (client, server) =
        jack::Client::open("ProWave input", None, 0, |captures| captures.clamp(1, most))
            .map_err(CaptureError::Backend)?;
    let channels = client.inputs() as u16;
    let (mut capture, mut tap) = parts(channels, server.rate, JACK_DEVICE, "JACK");
    let lag = u64::from(server.input_latency) * 1_000_000 / u64::from(server.rate.max(1));
    tap.set_latency(lag.min(u64::from(u32::MAX)) as u32);
    let shared = capture.shared.clone();
    let events = jack::Events {
        xrun: Box::new(move || {
            shared.xruns.fetch_add(1, Ordering::Relaxed);
        }),
        lost: capture.shared.failed.clone(),
    };
    let stream = client
        .start(tap, events, &jack::Wiring::Physical)
        .map_err(CaptureError::Backend)?;
    capture._stream = Some(Box::new(stream));
    Ok(capture)
}

fn open_pipewire(needs: u16) -> Result<Capture, CaptureError> {
    let has = pipewire_sources::source_channels().unwrap_or(2);
    let channels = has.max(needs).clamp(1, MAX_INPUT_CHANNELS as u16);
    let (mut capture, tap) = parts(channels, pipewire::RATE, PIPEWIRE_DEVICE, "PipeWire");
    let stream = pipewire::Stream::start(
        tap,
        None,
        pipewire::Direction::Capture {
            channels: u32::from(channels),
        },
        capture.shared.failed.clone(),
    )
    .map_err(CaptureError::Backend)?;
    capture._stream = Some(Box::new(stream));
    Ok(capture)
}

/// Opens [`JACK_DEVICE`] or [`PIPEWIRE_DEVICE`]; `None` for any other id.
pub(super) fn open(id: &str, needs: u16) -> Option<Result<Capture, CaptureError>> {
    match id {
        JACK_DEVICE => Some(open_jack()),
        PIPEWIRE_DEVICE => Some(open_pipewire(needs)),
        _ => None,
    }
}

/// The ones whose library is here and whose server answers, with the channels they have.
pub(super) fn devices() -> Vec<InputInfo> {
    let device = |id: &str, name: &str, channels: usize| InputInfo {
        id: id.into(),
        name: name.into(),
        channels: channels.min(MAX_INPUT_CHANNELS) as u16,
        is_default: false,
    };
    let mut found = Vec::new();
    if let Some(ports) = jack::capture_ports().filter(|&n| n > 0) {
        found.push(device(JACK_DEVICE, "JACK", ports));
    }
    if pipewire::available() {
        let channels = pipewire_sources::source_channels().unwrap_or(2);
        found.push(device(PIPEWIRE_DEVICE, "PipeWire", usize::from(channels)));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_client_callback_does_not_allocate() {
        let (mut capture, mut tap) = parts(2, 48_000, JACK_DEVICE, "JACK");
        let mut feed = capture.take_monitor_feed();
        let input = [0.25f32; 512];
        let mut output = [1.0f32; 512];
        // `block` asserts that nothing is allocated.
        tap.block(Some(&input), &mut output);
        tap.set_latency(5_000);
        tap.block(None, &mut []);
        assert!(
            output.iter().all(|&s| s == 0.0),
            "a capture client plays nothing"
        );
        assert_eq!(capture.frames_received(), 256);
        let mut peaks = Vec::new();
        capture.take_peaks(&mut peaks);
        assert_eq!(peaks, [0.25, 0.25]);
        assert!(feed.as_mut().is_some());
    }
}

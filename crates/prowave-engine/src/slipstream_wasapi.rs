//! Slipstream on Windows: the low-latency WASAPI output (`wasapi.rs`) with the default
//! microphone or line input read in the same loop.
//!
//! Each time the output asks for a block, this thread first drains what the capture client has
//! collected since the last time, then renders the block with it (`slipstream::Bridge`). The
//! input is therefore heard one render period after it was recorded and never waits for a
//! callback of its own. Windows runs a shared-mode input and output as two streams of the audio
//! engine, so on two different devices their clocks are the audio engine's and a device's own;
//! when the rates differ the feed converts (`Format::in_rate`).
//!
//! If the input cannot be opened (no input device, a format that is not 32-bit float) the
//! caller falls back to the usual output.

use crate::core::Readers;
use crate::monitor::InputFeed;
use crate::output::Renderer;
use crate::slipstream::{Bridge, Format};
use crate::wasapi::{is_float32, open, Opened};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    eCapture, eConsole, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, WAVEFORMATEX,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, WaitForSingleObject,
};

/// Seconds of input the capture client's own buffer holds (the shared-mode default is fine).
const CAPTURE_BUFFER_HNS: i64 = 1_000_000;
/// The most input frames kept between two blocks: more is dropped.
const MAX_BLOCKS: usize = 4;

/// The running thread. Dropping it stops the sound.
pub(crate) struct Stream {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// What starting gives back: the stream, what it ended up with, the feed of the input (when
/// there is one) and the engine's readers.
pub(crate) type Started = (Stream, Format, Option<Box<InputFeed>>, Readers);

/// What the input side ended up with.
struct Capture {
    client: IAudioClient,
    reader: IAudioCaptureClient,
    channels: usize,
    rate: u32,
}

/// Opens the default input in shared mode in the engine's mix format, which must be 32-bit
/// float.
fn open_capture() -> Result<Capture, String> {
    // SAFETY: plain COM calls on interfaces created here; every pointer comes from WASAPI.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .map_err(|e| format!("no input device: {e}"))?;
        let client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| e.to_string())?;
        let format_ptr: *mut WAVEFORMATEX = client.GetMixFormat().map_err(|e| e.to_string())?;
        let result = (|| {
            let format = &*format_ptr;
            if !is_float32(format) {
                return Err("the input's mix format is not 32-bit float".to_string());
            }
            let (channels, rate) = ({ format.nChannels } as usize, { format.nSamplesPerSec });
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    0,
                    CAPTURE_BUFFER_HNS,
                    0,
                    format_ptr,
                    None,
                )
                .map_err(|e| format!("input Initialize: {e}"))?;
            let reader: IAudioCaptureClient = client.GetService().map_err(|e| e.to_string())?;
            Ok(Capture {
                client: client.clone(),
                reader,
                channels,
                rate,
            })
        })();
        windows::Win32::System::Com::CoTaskMemFree(Some(format_ptr.cast()));
        result
    }
}

/// Starts the default output and input; `make(rate, out_channels)` builds what renders (on the
/// audio thread's behalf, as the plain WASAPI stream does).
pub(crate) fn start<F>(buffer_frames: Option<u32>, make: F) -> Result<Started, String>
where
    F: FnOnce(u32, usize) -> (Renderer, Readers) + Send + 'static,
{
    let stop = Arc::new(AtomicBool::new(false));
    let (ready_tx, ready_rx) = mpsc::channel();
    let flag = stop.clone();
    let thread = std::thread::Builder::new()
        .name("prowave-slipstream".into())
        .spawn(move || {
            // SAFETY: COM is initialised for this thread and released when it ends.
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            run(buffer_frames, make, &flag, &ready_tx);
            if com.is_ok() {
                unsafe { CoUninitialize() };
            }
        })
        .map_err(|e| e.to_string())?;
    match ready_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok((format, feed, readers))) => Ok((
            Stream {
                stop,
                thread: Some(thread),
            },
            format,
            feed,
            readers,
        )),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            stop.store(true, Ordering::Release);
            Err("the audio device did not start in time".into())
        }
    }
}

type Ready = Result<(Format, Option<Box<InputFeed>>, Readers), String>;

fn run<F>(buffer_frames: Option<u32>, make: F, stop: &AtomicBool, ready: &mpsc::Sender<Ready>)
where
    F: FnOnce(u32, usize) -> (Renderer, Readers),
{
    let (out, capture) = match open(buffer_frames).and_then(|o| Ok((o, open_capture()?))) {
        Ok(both) => both,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let format = Format {
        rate: out.sample_rate,
        in_rate: capture.rate,
        out_channels: out.channels,
        in_channels: capture.channels,
        buffer: out.period_frames,
        latency_us: (u64::from(out.period_frames) * 2 * 1_000_000
            / u64::from(out.sample_rate.max(1))) as u32,
    };
    let (renderer, readers) = make(out.sample_rate, out.channels);
    let (bridge, feed) = Bridge::new(renderer, &format);
    let _ = ready.send(Ok((format, feed, readers)));
    duplex_loop(out, capture, bridge, stop);
}

/// Drains the input into `scratch` (interleaved, `channels` per frame); how many frames.
///
/// # Safety
/// `c.reader` is a capture client of a started stream.
unsafe fn drain(c: &Capture, scratch: &mut [f32]) -> usize {
    let mut got = 0usize;
    let room = scratch.len() / c.channels.max(1);
    while let Ok(packet) = c.reader.GetNextPacketSize() {
        if packet == 0 {
            break;
        }
        let (mut data, mut frames, mut flags) = (std::ptr::null_mut::<u8>(), 0u32, 0u32);
        if c.reader
            .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
            .is_err()
        {
            break;
        }
        let n = (frames as usize).min(room.saturating_sub(got));
        let dst = &mut scratch[got * c.channels..(got + n) * c.channels];
        if flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data.is_null() {
            dst.fill(0.0);
        } else {
            dst.copy_from_slice(std::slice::from_raw_parts(
                data.cast::<f32>(),
                n * c.channels,
            ));
        }
        got += n;
        if c.reader.ReleaseBuffer(frames).is_err() {
            break;
        }
    }
    got
}

fn duplex_loop(o: Opened, c: Capture, mut bridge: Bridge, stop: &AtomicBool) {
    // SAFETY: the clients and the event belong to this thread until it returns.
    unsafe {
        let mut task_index = 0u32;
        let mmcss =
            AvSetMmThreadCharacteristicsW(windows::core::w!("Pro Audio"), &mut task_index).ok();
        // Silence first so the first period is never late; the input starts with the output.
        if let Ok(p) = o.render.GetBuffer(o.buffer_frames) {
            std::ptr::write_bytes(p, 0, o.buffer_frames as usize * o.channels * 4);
            let _ = o.render.ReleaseBuffer(o.buffer_frames, 0);
        }
        let mut scratch = vec![0f32; o.buffer_frames as usize * MAX_BLOCKS * c.channels.max(1)];
        let _ = c.client.Start();
        if o.client.Start().is_ok() {
            while !stop.load(Ordering::Acquire) {
                if WaitForSingleObject(o.event, 100) != WAIT_OBJECT_0 {
                    continue;
                }
                let Ok(padding) = o.client.GetCurrentPadding() else {
                    break;
                };
                let frames = o.buffer_frames.saturating_sub(padding);
                if frames == 0 {
                    continue;
                }
                let got = drain(&c, &mut scratch);
                let Ok(p) = o.render.GetBuffer(frames) else {
                    break;
                };
                let data =
                    std::slice::from_raw_parts_mut(p.cast::<f32>(), frames as usize * o.channels);
                let input = (got > 0).then(|| &scratch[..got * c.channels]);
                bridge.block(input, data);
                if o.render.ReleaseBuffer(frames, 0).is_err() {
                    break;
                }
            }
            let _ = o.client.Stop();
        }
        let _ = c.client.Stop();
        if let Some(h) = mmcss {
            let _ = AvRevertMmThreadCharacteristics(h);
        }
        let _ = CloseHandle(o.event);
    }
}

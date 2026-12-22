//! Slipstream on Linux: one thread that plays and records through ALSA.
//!
//! The playback and the capture of one sound card run on one clock, so a thread that writes a
//! block of output and reads the input that arrived meanwhile hears the input at the output's
//! own rate: no drift for the monitoring to absorb. The two PCMs are opened together, linked
//! when ALSA lets them be (so they start on the same sample), and driven from this thread: the
//! blocking write of the output block paces the loop, the capture is read without waiting.
//!
//! `default` is tried first: with PipeWire or PulseAudio it is the sound server's own pair of
//! streams, driven by one graph clock, and with plain ALSA it is the card's mixing devices. If
//! it cannot do both, the first hardware card that can is used.

use crate::slipstream::{Bridge, Format};
use alsa::pcm::{Access, Format as SampleFormat, HwParams, State};
use alsa::{Direction, ValueOr, PCM};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

/// Frames per callback when nothing else is asked for (about 5 ms at 48 kHz).
const DEFAULT_PERIOD: u32 = 256;
/// Periods the playback buffer holds.
const PERIODS: u32 = 3;
/// The most channels read or written.
const MAX_CHANNELS: usize = 32;

/// How the card takes its samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sample {
    F32,
    S32,
    S16,
}

impl Sample {
    const TRY: [(Sample, SampleFormat); 3] = [
        (Sample::F32, SampleFormat::FloatLE),
        (Sample::S32, SampleFormat::S32LE),
        (Sample::S16, SampleFormat::S16LE),
    ];
}

/// One opened side: the PCM and what it was set to.
struct Side {
    pcm: PCM,
    sample: Sample,
    channels: usize,
    period: u32,
    rate: u32,
}

/// The sound card, opened for playing and recording and not started.
pub(crate) struct Device {
    play: Side,
    capture: Option<Side>,
    name: String,
}

fn setup(
    name: &str,
    dir: Direction,
    rate: Option<u32>,
    period: u32,
    nonblock: bool,
) -> Result<Side, String> {
    let pcm = PCM::new(name, dir, nonblock).map_err(|e| format!("{name}: {e}"))?;
    let (sample, channels, period, rate) = {
        let hwp = HwParams::any(&pcm).map_err(|e| e.to_string())?;
        hwp.set_access(Access::RWInterleaved)
            .map_err(|e| e.to_string())?;
        let sample = Sample::TRY
            .iter()
            .find(|(_, f)| hwp.set_format(*f).is_ok())
            .map(|(s, _)| *s)
            .ok_or_else(|| format!("{name}: no usable sample format"))?;
        // Two channels where the device has them, else what it has (at most MAX_CHANNELS).
        let max = hwp.get_channels_max().unwrap_or(2).max(1) as usize;
        let channels = 2.min(max).min(MAX_CHANNELS);
        hwp.set_channels(channels as u32)
            .map_err(|e| e.to_string())?;
        let rate = hwp
            .set_rate_near(rate.unwrap_or(48_000), ValueOr::Nearest)
            .map_err(|e| e.to_string())?;
        let got = hwp
            .set_period_size_near(i64::from(period), ValueOr::Nearest)
            .map_err(|e| e.to_string())?;
        hwp.set_buffer_size_near(got * i64::from(PERIODS))
            .map_err(|e| e.to_string())?;
        pcm.hw_params(&hwp).map_err(|e| format!("{name}: {e}"))?;
        (sample, channels, got.max(16) as u32, rate)
    };
    if dir == Direction::Playback {
        let sw = pcm.sw_params_current().map_err(|e| e.to_string())?;
        // Start by hand, once the first blocks are written.
        let buffer = pcm
            .hw_params_current()
            .and_then(|h| h.get_buffer_size())
            .unwrap_or(0);
        sw.set_start_threshold(buffer).map_err(|e| e.to_string())?;
        pcm.sw_params(&sw).map_err(|e| e.to_string())?;
    }
    Ok(Side {
        pcm,
        sample,
        channels,
        period,
        rate,
    })
}

fn open_pair(name: &str, buffer_frames: Option<u32>) -> Result<Device, String> {
    let period = buffer_frames.unwrap_or(DEFAULT_PERIOD).clamp(32, 8192);
    let play = setup(name, Direction::Playback, None, period, false)?;
    // The capture follows the output's rate and period; one that cannot is simply not there.
    let capture = setup(name, Direction::Capture, Some(play.rate), play.period, true)
        .ok()
        .filter(|c| c.rate == play.rate);
    if let Some(c) = &capture {
        // Linked, the two start on the same sample; plugin devices refuse, which is fine.
        let _ = play.pcm.link(&c.pcm);
    }
    Ok(Device {
        play,
        capture,
        name: name.to_string(),
    })
}

/// The hardware cards, as `hw:N,0`.
fn hardware() -> Vec<String> {
    alsa::card::Iter::new()
        .flatten()
        .map(|c| format!("hw:{},0", c.get_index()))
        .collect()
}

/// Opens the sound card for Slipstream; `buffer_frames` is the callback size asked for.
pub(crate) fn probe(buffer_frames: Option<u32>) -> Result<(Device, Format), String> {
    let mut last = String::from("no sound card");
    let mut names = vec!["default".to_string()];
    names.extend(hardware());
    for name in names {
        match open_pair(&name, buffer_frames) {
            Ok(d) => {
                let format = Format {
                    rate: d.play.rate,
                    in_rate: d.play.rate,
                    out_channels: d.play.channels,
                    in_channels: d.capture.as_ref().map_or(0, |c| c.channels),
                    buffer: d.play.period,
                    latency_us: (u64::from(d.play.period) * u64::from(PERIODS) * 1_000_000
                        / u64::from(d.play.rate.max(1))) as u32,
                };
                tracing::info!(
                    "Slipstream on ALSA {} ({} Hz, {} frames, {} in)",
                    d.name,
                    format.rate,
                    format.buffer,
                    format.in_channels
                );
                return Ok((d, format));
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// The running thread. Dropping it stops the sound.
pub(crate) struct Stream {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Stream {
    pub(crate) fn start(device: Device, bridge: Bridge, format: &Format) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let (rate, period) = (format.rate, format.buffer);
        let thread = std::thread::Builder::new()
            .name("prowave-slipstream".into())
            .spawn(move || run(device, bridge, &flag, rate, period))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Samples as the card takes them, converted from and to the engine's `f32`.
trait Frames: Copy + Default + alsa::pcm::IoFormat {
    fn from_f32(x: f32) -> Self;
    fn to_f32(self) -> f32;
}

impl Frames for f32 {
    fn from_f32(x: f32) -> Self {
        x.clamp(-1.0, 1.0)
    }
    fn to_f32(self) -> f32 {
        self
    }
}

impl Frames for i32 {
    fn from_f32(x: f32) -> Self {
        (f64::from(x.clamp(-1.0, 1.0)) * f64::from(i32::MAX)) as i32
    }
    fn to_f32(self) -> f32 {
        (f64::from(self) / f64::from(i32::MAX)) as f32
    }
}

impl Frames for i16 {
    fn from_f32(x: f32) -> Self {
        (x.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16
    }
    fn to_f32(self) -> f32 {
        f32::from(self) / f32::from(i16::MAX)
    }
}

fn run(device: Device, bridge: Bridge, stop: &AtomicBool, rate: u32, period: u32) {
    let (play, capture) = (device.play, device.capture);
    // Real-time priority where the system allows it; normal priority otherwise.
    let _priority = audio_thread_priority::promote_current_thread_to_real_time(period, rate).ok();
    let in_sample = capture.as_ref().map(|c| c.sample);
    match (play.sample, in_sample) {
        (Sample::F32, Some(Sample::F32)) | (Sample::F32, None) => {
            drive::<f32, f32>(play, capture, bridge, stop)
        }
        (Sample::F32, Some(Sample::S32)) => drive::<f32, i32>(play, capture, bridge, stop),
        (Sample::F32, Some(Sample::S16)) => drive::<f32, i16>(play, capture, bridge, stop),
        (Sample::S32, Some(Sample::F32)) => drive::<i32, f32>(play, capture, bridge, stop),
        (Sample::S32, Some(Sample::S32)) | (Sample::S32, None) => {
            drive::<i32, i32>(play, capture, bridge, stop)
        }
        (Sample::S32, Some(Sample::S16)) => drive::<i32, i16>(play, capture, bridge, stop),
        (Sample::S16, Some(Sample::F32)) => drive::<i16, f32>(play, capture, bridge, stop),
        (Sample::S16, Some(Sample::S32)) => drive::<i16, i32>(play, capture, bridge, stop),
        (Sample::S16, Some(Sample::S16)) | (Sample::S16, None) => {
            drive::<i16, i16>(play, capture, bridge, stop)
        }
    }
}

/// The loop: record what is there, render a block with it, play the block. `P` is the card's
/// playback sample type, `C` its capture one.
fn drive<P: Frames, C: Frames>(
    play: Side,
    capture: Option<Side>,
    mut bridge: Bridge,
    stop: &AtomicBool,
) {
    let Ok(out_io) = play.pcm.io_checked::<P>() else {
        return;
    };
    let in_io = capture.as_ref().and_then(|c| c.pcm.io_checked::<C>().ok());
    let frames = play.period as usize;
    let out_ch = play.channels;
    let in_ch = capture.as_ref().map_or(0, |c| c.channels);
    // Everything the thread uses is made here, before the first block.
    let mut out_f = vec![0f32; frames * out_ch];
    let mut out_p = vec![P::default(); frames * out_ch];
    let mut in_p = vec![C::default(); frames * 4 * in_ch.max(1)];
    let mut in_f = vec![0f32; frames * 4 * in_ch.max(1)];
    // The first blocks are silence so the device has something to play from the start.
    for _ in 0..PERIODS {
        let _ = out_io.writei(&out_p);
    }
    if play.pcm.state() != State::Running {
        let _ = play.pcm.start();
    }
    if let Some(c) = &capture {
        if c.pcm.state() != State::Running {
            let _ = c.pcm.start();
        }
    }
    while !stop.load(Ordering::Relaxed) {
        // What arrived since the last block (at most four blocks: more is dropped).
        let mut got = 0usize;
        if let (Some(io), Some(c)) = (in_io.as_ref(), capture.as_ref()) {
            loop {
                let room = (in_p.len() / in_ch.max(1)).saturating_sub(got);
                if room == 0 {
                    break;
                }
                match io.readi(&mut in_p[got * in_ch..(got + room) * in_ch]) {
                    Ok(0) => break,
                    Ok(n) => got += n,
                    Err(e) => {
                        // Nothing there yet is not an error; an overrun is put right.
                        if e.errno() != libc_eagain() {
                            let _ = c.pcm.try_recover(e, true);
                        }
                        break;
                    }
                }
            }
            for (f, p) in in_f.iter_mut().zip(&in_p).take(got * in_ch) {
                *f = p.to_f32();
            }
        }
        let input = (got > 0).then(|| &in_f[..got * in_ch]);
        bridge.block(input, &mut out_f);
        for (p, f) in out_p.iter_mut().zip(&out_f) {
            *p = P::from_f32(*f);
        }
        // The write waits for room in the buffer: that is what paces the loop.
        if let Err(e) = out_io.writei(&out_p) {
            if play.pcm.try_recover(e, true).is_err() {
                break;
            }
        }
    }
    let _ = play.pcm.drop();
    if let Some(c) = &capture {
        let _ = c.pcm.drop();
    }
}

/// `EAGAIN`: a non-blocking read with nothing to read.
fn libc_eagain() -> i32 {
    11
}

#[cfg(test)]
mod tests {
    use crate::Engine;
    use std::time::Duration;

    /// On a machine with a sound card: Slipstream plays and records on one thread for a second,
    /// at the block size asked for, and hands the engine a feed of what it recorded. Without a
    /// sound card (a build server) the test has nothing to run on and says so.
    #[test]
    fn slipstream_runs_on_this_machines_sound_card_if_it_has_one() {
        let mut engine = match Engine::start_slipstream(Some(256)) {
            Ok(e) => e,
            Err(e) => {
                eprintln!("skipped: no sound card for Slipstream here ({e})");
                return;
            }
        };
        assert!(engine.is_slipstream());
        std::thread::sleep(Duration::from_millis(1200));
        let blocks = engine.state().block_frames;
        let feed = engine.take_slipstream_feed();
        // Nothing listens to the feed here, so what was recorded waits in its ring (which
        // holds a tenth of a second): a card that records has filled it.
        let waiting = feed.as_ref().map_or(0, |f| f.waiting_frames());
        eprintln!(
            "Slipstream ran: {} Hz, {} frames a block, {} recorded frames waiting",
            engine.sample_rate(),
            blocks,
            waiting
        );
        if feed.is_some() {
            assert!(waiting > 1000, "the card gave no input: {waiting} frames");
        }
        assert!(blocks > 0, "the device thread never ran a block");
        assert_eq!(
            engine
                .shared()
                .xruns
                .load(std::sync::atomic::Ordering::Relaxed),
            0
        );
        drop(engine);
    }
}

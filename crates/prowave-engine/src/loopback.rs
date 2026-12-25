//! Measuring how well recordings line up, with a cable from an output back to an input (Logic
//! Pro's I/O plug-in calls it Ping).
//!
//! A recording is moved back by the delays the audio system reports for its output and its
//! input. Converters and drivers often have more (or claim more) than they say. Short chirps
//! are played and listened for; how much later they arrive than the reported delays predict is
//! what the Recording Delay setting has to add.
//!
//! The two streams have clocks of their own, so each callback notes when its first frame is
//! heard (or was captured) on the program's clock; the median over all callbacks places each
//! stream on that clock.

use std::f64::consts::TAU;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};

const LOW_HZ: f64 = 500.0;
const HIGH_HZ: f64 = 6_000.0;
const CHIRP_SECONDS: f64 = 0.1;
const FADE_SECONDS: f64 = 0.005;
const LEVEL: f64 = 0.5;
/// When each chirp starts in the output, in seconds.
const STARTS: [f64; 3] = [0.3, 0.9, 1.5];
const TOTAL_SECONDS: f64 = 2.1;
/// How much earlier or later than the reported delays say a chirp is looked for.
const EARLIEST: f64 = -0.1;
const LATEST: f64 = 0.45;
/// The least normalized correlation that counts as the chirp.
const FOUND: f32 = 0.25;
const MOST_CALLBACKS: usize = 4096;

/// What a measurement found. Frames are frames of the input.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measurement {
    pub sample_rate: u32,
    /// The round trip the audio system reports: its output delay plus its input delay.
    pub reported_frames: i64,
    /// What there is beyond that (negative when the system reports more than there is).
    pub offset_frames: i64,
    /// How clearly the chirps were found, 0 to 1.
    pub confidence: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoopbackError {
    NoOutput,
    NoInput,
    /// The input has fewer channels than the one asked for.
    NoChannel,
    /// The chirps did not come back: no cable, the wrong input, or the level is too low.
    NotHeard,
    Backend(String),
}

/// The chirp at `rate`, faded in and out.
fn chirp(rate: u32) -> Vec<f32> {
    let rate = f64::from(rate);
    let len = (CHIRP_SECONDS * rate) as usize;
    (0..len)
        .map(|i| {
            let t = i as f64 / rate;
            let phase = TAU * (LOW_HZ * t + (HIGH_HZ - LOW_HZ) * t * t / (2.0 * CHIRP_SECONDS));
            let edge = t.min(CHIRP_SECONDS - t) / FADE_SECONDS;
            (LEVEL * edge.clamp(0.0, 1.0) * phase.sin()) as f32
        })
        .collect()
}

/// The test signal the output plays.
fn signal(rate: u32) -> Vec<f32> {
    let mut out = vec![0.0; (TOTAL_SECONDS * f64::from(rate)) as usize];
    let chirp = chirp(rate);
    for start in STARTS {
        let at = (start * f64::from(rate)) as usize;
        for (slot, s) in out.iter_mut().skip(at).zip(&chirp) {
            *slot = *s;
        }
    }
    out
}

/// Where `template` is best found in `heard`, among the starts `from..=to`, and how well (the
/// normalized correlation, whatever the sign: a loop may turn the signal over).
fn find(heard: &[f32], template: &[f32], from: i64, to: i64) -> Option<(usize, f32)> {
    let last = heard.len().checked_sub(template.len())? as i64;
    let (from, to) = (from.max(0), to.min(last));
    if from > to {
        return None;
    }
    let norm: f64 = template.iter().map(|s| f64::from(*s).powi(2)).sum();
    let mut best = None;
    for at in from as usize..=to as usize {
        let part = &heard[at..at + template.len()];
        let (mut dot, mut power) = (0.0f64, 0.0f64);
        for (a, b) in part.iter().zip(template) {
            dot += f64::from(*a) * f64::from(*b);
            power += f64::from(*a) * f64::from(*a);
        }
        if power <= 1e-9 {
            continue;
        }
        let score = (dot.abs() / (power * norm).sqrt()) as f32;
        if best.is_none_or(|(_, b)| score > b) {
            best = Some((at, score));
        }
    }
    best
}

fn median(values: &[f64]) -> Option<f64> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    sorted.sort_by(f64::total_cmp);
    sorted.get(sorted.len() / 2).copied()
}

/// What the input heard, and where both streams are on the program's clock.
struct Taken {
    heard: Vec<f32>,
    rate: u32,
    /// When the output's first frame is heard, and the input's first frame was captured, in
    /// seconds, going by the delays the system reports.
    out_origin: f64,
    in_origin: f64,
    reported_seconds: f64,
}

fn analyse(taken: &Taken) -> Result<Measurement, LoopbackError> {
    let rate = f64::from(taken.rate);
    let template = chirp(taken.rate);
    let mut offsets = Vec::new();
    let mut confidence = 0.0f32;
    for start in STARTS {
        // Where the chirp would be if the reported delays were all there is.
        let expected = (taken.out_origin + start - taken.in_origin) * rate;
        let from = (expected + EARLIEST * rate).round() as i64;
        let to = (expected + LATEST * rate).round() as i64;
        match find(&taken.heard, &template, from, to) {
            Some((at, score)) if score >= FOUND => {
                offsets.push(at as f64 - expected);
                confidence += score;
            }
            _ => {}
        }
    }
    // Most of the chirps have to be there, and they have to agree (within a millisecond).
    let offset = median(&offsets).ok_or(LoopbackError::NotHeard)?;
    let agree = offsets
        .iter()
        .filter(|o| (**o - offset).abs() <= rate / 1000.0)
        .count();
    if agree * 2 <= STARTS.len() {
        return Err(LoopbackError::NotHeard);
    }
    Ok(Measurement {
        sample_rate: taken.rate,
        reported_frames: (taken.reported_seconds * rate).round() as i64,
        offset_frames: offset.round() as i64,
        confidence: confidence / offsets.len() as f32,
    })
}

/// What one stream's callback keeps. The lock is only shared with the measuring thread, which
/// takes it once the stream is over.
#[derive(Default)]
struct Stream1 {
    frames: usize,
    origins: Vec<f64>,
    delays: Vec<f64>,
    heard: Vec<f32>,
}

impl Stream1 {
    fn new(heard: usize) -> Self {
        Self {
            frames: 0,
            origins: Vec::with_capacity(MOST_CALLBACKS),
            delays: Vec::with_capacity(MOST_CALLBACKS),
            heard: Vec::with_capacity(heard),
        }
    }

    /// Notes a callback that came `now` seconds in, whose first frame is `delay` seconds away
    /// from it (ahead for the output, behind for the input: the sign says which).
    fn note(&mut self, now: f64, delay: f64, rate: f64) {
        if self.origins.len() < MOST_CALLBACKS {
            self.origins.push(now + delay - self.frames as f64 / rate);
            self.delays.push(delay.abs());
        }
    }
}

fn backend(e: impl std::fmt::Display) -> LoopbackError {
    LoopbackError::Backend(e.to_string())
}

fn output_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    state: Arc<Mutex<Stream1>>,
    start: Instant,
) -> Result<Stream, LoopbackError>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let channels = usize::from(config.channels.max(1));
    let rate = f64::from(config.sample_rate);
    let signal = signal(config.sample_rate);
    device
        .build_output_stream(
            config,
            move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
                let now = start.elapsed().as_secs_f64();
                let ts = info.timestamp();
                let ahead = ts.playback.duration_since(ts.callback).as_secs_f64();
                let Ok(mut state) = state.try_lock() else {
                    data.fill(T::from_sample_(0.0));
                    return;
                };
                state.note(now, if ahead < 0.5 { ahead } else { 0.0 }, rate);
                for frame in data.chunks_mut(channels) {
                    let s = signal.get(state.frames).copied().unwrap_or(0.0);
                    for (c, slot) in frame.iter_mut().enumerate() {
                        *slot = T::from_sample_(if c < 2 { s } else { 0.0 });
                    }
                    state.frames += 1;
                }
            },
            |e| tracing::warn!("loopback output: {e}"),
            None,
        )
        .map_err(backend)
}

fn input_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    channel: usize,
    state: Arc<Mutex<Stream1>>,
    start: Instant,
) -> Result<Stream, LoopbackError>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels.max(1));
    let rate = f64::from(config.sample_rate);
    device
        .build_input_stream(
            config,
            move |data: &[T], info: &cpal::InputCallbackInfo| {
                let now = start.elapsed().as_secs_f64();
                let ts = info.timestamp();
                let behind = ts.callback.duration_since(ts.capture).as_secs_f64();
                let Ok(mut state) = state.try_lock() else {
                    return;
                };
                state.note(now, if behind < 0.5 { -behind } else { 0.0 }, rate);
                for frame in data.chunks_exact(channels) {
                    let s = frame.get(channel).map_or(0.0, |s| f32::from_sample_(*s));
                    if state.heard.len() < state.heard.capacity() {
                        state.heard.push(s);
                    }
                    state.frames += 1;
                }
            },
            |e| tracing::warn!("loopback input: {e}"),
            None,
        )
        .map_err(backend)
}

macro_rules! by_format {
    ($format:expr, $build:ident ( $($arg:expr),* )) => {
        match $format {
            SampleFormat::F32 => $build::<f32>($($arg),*),
            SampleFormat::I16 => $build::<i16>($($arg),*),
            SampleFormat::U16 => $build::<u16>($($arg),*),
            SampleFormat::I32 => $build::<i32>($($arg),*),
            SampleFormat::F64 => $build::<f64>($($arg),*),
            other => Err(LoopbackError::Backend(format!("unsupported sample format {other}"))),
        }
    };
}

/// Plays the chirps on the output `output` (`None`: the default) and listens on `channel`
/// (from 0) of the input `input`, with `buffer` frames for both when given. Takes a little over
/// two seconds: call it off the UI thread.
pub fn measure_loopback(
    output: Option<&str>,
    input: Option<&str>,
    channel: u16,
    buffer: Option<u32>,
) -> Result<Measurement, LoopbackError> {
    // Our own JACK and PipeWire clients are not cpal devices.
    #[cfg(target_os = "linux")]
    if let Some(found) = crate::linux_audio::loopback(output, input, channel) {
        return found;
    }
    let host = cpal::default_host();
    let out_device = match output {
        Some(id) => crate::output::find_output(id),
        None => host.default_output_device(),
    }
    .ok_or(LoopbackError::NoOutput)?;
    let in_device = crate::capture::find_device(input).ok_or(LoopbackError::NoInput)?;
    let out_format = out_device.default_output_config().map_err(backend)?;
    let in_format = crate::capture_config::input_config(&in_device, channel.saturating_add(1))
        .map_err(backend)?;
    if channel >= in_format.channels() {
        return Err(LoopbackError::NoChannel);
    }
    let config = |format: &cpal::SupportedStreamConfig| {
        let mut config: StreamConfig = (*format).into();
        config.buffer_size = buffer.map_or(BufferSize::Default, BufferSize::Fixed);
        config
    };
    let (out_config, in_config) = (config(&out_format), config(&in_format));
    let in_rate = in_config.sample_rate;
    let start = Instant::now();
    let played = Arc::new(Mutex::new(Stream1::new(0)));
    let heard = Arc::new(Mutex::new(Stream1::new(
        ((TOTAL_SECONDS + LATEST) * f64::from(in_rate)) as usize,
    )));
    let input = by_format!(
        in_format.sample_format(),
        input_stream(
            &in_device,
            in_config,
            usize::from(channel),
            heard.clone(),
            start
        )
    )?;
    let output = by_format!(
        out_format.sample_format(),
        output_stream(&out_device, out_config, played.clone(), start)
    )?;
    input.play().map_err(backend)?;
    output.play().map_err(backend)?;
    std::thread::sleep(Duration::from_secs_f64(TOTAL_SECONDS + LATEST + 0.2));
    drop(output);
    drop(input);
    let played = played.lock().map_err(|_| backend("the output failed"))?;
    let mut heard = heard.lock().map_err(|_| backend("the input failed"))?;
    let silent = || LoopbackError::Backend("a device delivered no audio".into());
    let taken = Taken {
        out_origin: median(&played.origins).ok_or_else(silent)?,
        in_origin: median(&heard.origins).ok_or_else(silent)?,
        reported_seconds: median(&played.delays).ok_or_else(silent)?
            + median(&heard.delays).ok_or_else(silent)?,
        rate: in_rate,
        heard: std::mem::take(&mut heard.heard),
    };
    analyse(&taken)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// What an input hears when the loop is `delay` seconds longer than reported.
    fn looped(rate: u32, delay: f64, gain: f32, noise: f32) -> Taken {
        let out = signal(rate);
        let (out_origin, in_origin, reported) = (0.050, 0.020, 0.012);
        // The input's frame j was captured at in_origin + j / rate; it holds what left the
        // output at that time less the unreported delay.
        let shift = ((in_origin - out_origin - delay) * f64::from(rate)).round() as i64;
        let mut seed = 7u32;
        let heard = (0..(2.5 * f64::from(rate)) as i64)
            .map(|j| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let hiss = (seed >> 16) as f32 / 32_768.0 - 1.0;
                let from = usize::try_from(j + shift).ok();
                from.and_then(|i| out.get(i)).copied().unwrap_or(0.0) * gain + hiss * noise
            })
            .collect();
        Taken {
            heard,
            rate,
            out_origin,
            in_origin,
            reported_seconds: reported,
        }
    }

    #[test]
    fn the_unreported_delay_of_the_loop_is_measured_to_the_frame() {
        for (rate, delay) in [(48_000, 0.0031), (22_050, -0.0017), (16_000, 0.12)] {
            let m = analyse(&looped(rate, delay, 0.3, 0.005)).unwrap();
            let expected = delay * f64::from(rate);
            assert!(
                (m.offset_frames as f64 - expected).abs() <= 1.0,
                "{} {expected}",
                m.offset_frames
            );
            assert_eq!(m.reported_frames, (0.012 * f64::from(rate)).round() as i64);
            assert!(m.confidence > 0.9, "{}", m.confidence);
        }
    }

    #[test]
    fn a_turned_over_and_noisy_loop_is_still_found() {
        let m = analyse(&looped(16_000, 0.005, -0.1, 0.05)).unwrap();
        assert!((m.offset_frames - 80).abs() <= 1, "{}", m.offset_frames);
    }

    #[test]
    fn silence_and_noise_are_not_taken_for_the_chirp() {
        assert_eq!(
            analyse(&looped(16_000, 0.0, 0.0, 0.0)),
            Err(LoopbackError::NotHeard)
        );
        assert_eq!(
            analyse(&looped(16_000, 0.0, 0.0, 0.3)),
            Err(LoopbackError::NotHeard)
        );
    }

    #[test]
    fn callbacks_place_a_stream_on_the_clock_despite_jitter() {
        let mut stream = Stream1::new(0);
        for (k, jitter) in [0.0, 0.0004, 0.0, 0.003, 0.0].into_iter().enumerate() {
            // 480 frames every 10 ms, each heard 20 ms after its callback.
            stream.note(1.0 + k as f64 * 0.01 + jitter, 0.02, 48_000.0);
            stream.frames += 480;
        }
        assert!((median(&stream.origins).unwrap() - 1.02).abs() < 1e-9);
    }
}

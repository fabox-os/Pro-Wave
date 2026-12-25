//! A round-trip latency measurement through JACK (`prowave-latency`): a burst of noise goes
//! out on one port and the delay at which it comes back on another is found by correlation.
//! On PipeWire it runs through PipeWire's JACK library (`pw-jack prowave-latency`).

use super::jack::{Client, Events, Wiring};
use super::Duplex;
use crate::loopback::LoopbackError;
use crate::output::{JACK_DEVICE, PIPEWIRE_DEVICE};
use rtrb::{Producer, RingBuffer};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Samples of the burst.
const BURST: usize = 4096;
/// The longest round trip looked for, in seconds.
const LONGEST: f32 = 0.5;
const NOT_BACK: &str = "the signal did not come back";
/// Silence before the burst, in seconds: the ports are being connected.
const SETTLE: f32 = 0.5;
/// The least normalised correlation that counts as the burst coming back.
const FOUND: f32 = 0.5;

/// Where the measurement's ports go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// The first physical playback and capture ports (join them with a cable).
    Physical,
    /// The client's own output back into its input: the delay of the graph alone (`jackd` only).
    Loopback,
    /// A port to play into and a port to listen to.
    Ports { playback: String, capture: String },
}

/// What was measured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measurement {
    pub sample_rate: u32,
    /// Frames per callback.
    pub buffer: u32,
    /// Samples from writing a sample to reading it back.
    pub round_trip: usize,
    /// How alike what came back is to what went out, 0.5 to 1.
    pub correlation: f32,
    /// Late periods while measuring.
    pub xruns: u32,
}

impl Measurement {
    pub fn round_trip_ms(&self) -> f64 {
        self.round_trip as f64 * 1000.0 / f64::from(self.sample_rate.max(1))
    }
}

/// White noise from a fixed seed: it matches itself at one delay only.
fn burst() -> Vec<f32> {
    let mut x = 0x9e37_79b9_u32;
    (0..BURST)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            if x & 1 == 0 {
                0.25
            } else {
                -0.25
            }
        })
        .collect()
}

/// The delay of `sent` in `heard` and how well it matches there, if it is in it at all. The
/// sign of the signal does not matter (some interfaces invert).
fn find_delay(sent: &[f32], heard: &[f32]) -> Option<(usize, f32)> {
    let energy = |part: &[f32]| {
        part.iter()
            .map(|&s| f64::from(s) * f64::from(s))
            .sum::<f64>()
    };
    let lags = heard.len().checked_sub(sent.len())?;
    let sent_energy = energy(sent);
    let mut heard_energy = energy(&heard[..sent.len()]);
    let mut best = (0, 0.0f64);
    for lag in 0..=lags {
        if heard_energy > 1e-9 {
            let dot: f64 = sent
                .iter()
                .zip(&heard[lag..])
                .map(|(&a, &b)| f64::from(a) * f64::from(b))
                .sum();
            let alike = dot.abs() / (sent_energy * heard_energy).sqrt();
            if alike > best.1 {
                best = (lag, alike);
            }
        }
        if lag < lags {
            let (leaving, coming) = (f64::from(heard[lag]), f64::from(heard[lag + sent.len()]));
            heard_energy = (heard_energy - leaving * leaving + coming * coming).max(0.0);
        }
    }
    let alike = best.1.min(1.0) as f32;
    (alike >= FOUND).then_some((best.0, alike))
}

/// The callback: after `settle` samples it sends the burst and records what arrives.
struct Probe {
    burst: Vec<f32>,
    settle: usize,
    at: usize,
    heard: Producer<f32>,
    /// Samples still to record.
    left: usize,
    done: Arc<AtomicBool>,
    /// Frames of the last callback: PipeWire may run another period than it first said.
    period: Arc<AtomicU32>,
    /// The input listened to, and how many there are.
    channel: usize,
    inputs: usize,
}

impl Duplex for Probe {
    fn block(&mut self, input: Option<&[f32]>, output: &mut [f32]) {
        self.period
            .store((output.len() / 2) as u32, Ordering::Relaxed);
        for (i, frame) in output.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let since = self.at.checked_sub(self.settle);
            let sent = since.and_then(|n| self.burst.get(n)).copied();
            frame[0] = sent.unwrap_or(0.0);
            frame[1] = 0.0;
            if since.is_some() && self.left > 0 {
                let at = i * self.inputs + self.channel;
                let arrived = input.and_then(|s| s.get(at)).copied().unwrap_or(0.0);
                // The ring holds the whole recording: it never refuses.
                let _ = self.heard.push(arrived);
                self.left -= 1;
                if self.left == 0 {
                    self.done.store(true, Ordering::Release);
                }
            }
            self.at = self.at.saturating_add(1);
        }
    }
}

/// Measures the round trip of `route` with `buffer` frames a callback (`None`: as the server
/// runs). Needs a JACK server.
pub fn measure(buffer: Option<u32>, route: &Route) -> Result<Measurement, String> {
    run(buffer, route, 0).map(|(found, _)| found)
}

/// [`measure`] listening to input `channel`, also giving the round trip the server reports.
fn run(buffer: Option<u32>, route: &Route, channel: usize) -> Result<(Measurement, usize), String> {
    let inputs = (channel + 1).max(2);
    let (client, server) = Client::open("prowave-latency", buffer, 2, |_| inputs)?;
    let reported = server.output_latency as usize + server.input_latency as usize;
    let record = (server.rate as f32 * LONGEST) as usize + BURST;
    let (tx, mut rx) = RingBuffer::<f32>::new(record);
    let done = Arc::new(AtomicBool::new(false));
    let xruns = Arc::new(AtomicU32::new(0));
    let period = Arc::new(AtomicU32::new(server.buffer));
    let probe = Probe {
        burst: burst(),
        settle: (server.rate as f32 * SETTLE) as usize,
        at: 0,
        heard: tx,
        left: record,
        done: Arc::clone(&done),
        period: Arc::clone(&period),
        channel,
        inputs,
    };
    let counted = Arc::clone(&xruns);
    let wiring = match route {
        Route::Physical => Wiring::Physical,
        Route::Loopback => Wiring::Loopback,
        Route::Ports { playback, capture } => Wiring::Named {
            playback: playback.clone(),
            capture: capture.clone(),
        },
    };
    let events = Events {
        xrun: Box::new(move || {
            counted.fetch_add(1, Ordering::Relaxed);
        }),
        lost: Arc::new(AtomicBool::new(false)),
    };
    let stream = client.start(Box::new(probe), events, &wiring)?;
    let until = Instant::now() + Duration::from_secs(10);
    while !done.load(Ordering::Acquire) {
        if Instant::now() > until {
            return Err("the JACK server stopped calling before the measurement ended".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(stream);
    let heard: Vec<f32> = std::iter::from_fn(|| rx.pop().ok()).collect();
    let (round_trip, correlation) = find_delay(&burst(), &heard)
        .ok_or_else(|| format!("{NOT_BACK}: is the output joined to the input?"))?;
    let found = Measurement {
        sample_rate: server.rate,
        buffer: period.load(Ordering::Relaxed),
        round_trip,
        correlation,
        xruns: xruns.load(Ordering::Relaxed),
    };
    Ok((found, reported))
}

/// The recording-delay measurement ([`crate::measure_loopback`]) when the output or the input
/// is one of our own clients: through JACK when both are (input `None` follows the output),
/// and refused otherwise. `None` when neither is.
pub(crate) fn loopback(
    output: Option<&str>,
    input: Option<&str>,
    channel: u16,
) -> Option<Result<crate::loopback::Measurement, LoopbackError>> {
    let native = |id| matches!(id, Some(JACK_DEVICE | PIPEWIRE_DEVICE));
    if !native(output) && !native(input) {
        return None;
    }
    let jack = output == Some(JACK_DEVICE) && matches!(input, None | Some(JACK_DEVICE));
    if !jack {
        return Some(Err(LoopbackError::Backend(
            "only JACK to JACK can be measured; on PipeWire run `pw-jack prowave-latency`".into(),
        )));
    }
    let channel = usize::from(channel);
    if super::jack::capture_ports().is_some_and(|ports| channel >= ports) {
        return Some(Err(LoopbackError::NoChannel));
    }
    Some(match run(None, &Route::Physical, channel) {
        Ok((found, reported)) => Ok(crate::loopback::Measurement {
            sample_rate: found.sample_rate,
            reported_frames: reported as i64,
            offset_frames: found.round_trip as i64 - reported as i64,
            confidence: found.correlation,
        }),
        // Nothing came back: no cable, or the wrong input.
        Err(e) if e.starts_with(NOT_BACK) => Err(LoopbackError::NotHeard),
        Err(e) => Err(LoopbackError::Backend(e)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn delayed(delay: usize, gain: f32) -> Vec<f32> {
        let mut heard = vec![0.0; BURST + 6_000];
        for (i, s) in burst().into_iter().enumerate() {
            heard[i + delay] += s * gain;
        }
        heard
    }

    #[test]
    fn the_delay_is_found_to_the_sample_at_any_level_and_sign() {
        for (delay, gain) in [(0, 1.0), (1, 0.01), (257, -0.5), (6_000, 2.0)] {
            let found = find_delay(&burst(), &delayed(delay, gain));
            assert!(
                matches!(found, Some((at, alike)) if at == delay && alike > 0.99),
                "gain {gain}: {found:?}"
            );
        }
    }

    #[test]
    fn noise_and_silence_are_not_taken_for_the_burst() {
        assert_eq!(find_delay(&burst(), &vec![0.0; 10_000]), None);
        let hum: Vec<f32> = (0..10_000).map(|i| (i as f32 * 0.05).sin()).collect();
        assert_eq!(find_delay(&burst(), &hum), None);
        assert_eq!(find_delay(&burst(), &[0.0; 16]), None);
    }

    #[test]
    fn a_looped_back_probe_measures_the_loop() {
        let record = 3_000 + BURST;
        let (tx, mut rx) = RingBuffer::<f32>::new(record);
        let done = Arc::new(AtomicBool::new(false));
        let mut probe = Probe {
            burst: burst(),
            settle: 1_000,
            at: 0,
            heard: tx,
            left: record,
            done: Arc::clone(&done),
            period: Arc::new(AtomicU32::new(0)),
            channel: 0,
            inputs: 2,
        };
        // A cable that takes 777 samples.
        let mut cable = std::collections::VecDeque::from(vec![0.0f32; 777]);
        let mut input = [0.0f32; 128];
        while !done.load(Ordering::Acquire) {
            let mut output = [0.0f32; 128];
            assert_no_alloc::assert_no_alloc(|| probe.block(Some(&input), &mut output));
            let (frames, rest) = (output.as_chunks::<2>().0, input.as_chunks_mut::<2>().0);
            for (frame, heard) in frames.iter().zip(rest) {
                cable.push_back(frame[0]);
                heard[0] = cable.pop_front().unwrap_or(0.0);
            }
        }
        let heard: Vec<f32> = std::iter::from_fn(|| rx.pop().ok()).collect();
        // The cable's samples and the block it takes the input to come round.
        assert_eq!(find_delay(&burst(), &heard).map(|f| f.0), Some(777 + 64));
    }
}

//! Tideway: an [`Undertow`] engine that pulls its input from a source and returns stretched,
//! pitch-shifted audio aligned with it, as a region or a clip plays (Logic: Flex Time
//! Polyphonic and Flex Pitch on a region, Varispeed with pitch kept).
//!
//! The frame size follows the sample rate so a frame lasts about 93 ms (4096 at 44.1 kHz),
//! or 46 ms with formants kept (2048), which suits the envelope estimate. The latency is taken
//! off when the stream starts, so the first frame out is the first frame in. With no stretch
//! and no pitch change the source is copied straight through.
//!
//! Derived from Audacity's `lib-time-and-pitch` (GPL-2.0-or-later), ported to Rust and
//! modified for Pro Wave in November 2026; used here under GPL-3.0-or-later.

use crate::undertow::Undertow;
use crate::vowel_anchor::{VowelAnchor, CUTOFF_QUEFRENCY};

/// The block size the stream feeds and drains the engine in.
const MAX_BLOCK: usize = 1024;
/// Where a [`Tideway`] reads from: fills each channel of `out` with the next `frames`
/// frames (silence past the end).
pub trait TidewaySource {
    fn pull(&mut self, out: &mut [&mut [f32]], frames: usize);
}

/// How a [`Tideway`] moves the sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TidewaySettings {
    /// Output length over input length: 2 plays twice as long.
    pub time_ratio: f64,
    /// Frequency factor: 2 is an octave up.
    pub pitch_ratio: f64,
    /// Keep the spectral envelope (formants) in place when the pitch moves.
    pub keep_formants: bool,
}

impl Default for TidewaySettings {
    fn default() -> Self {
        TidewaySettings {
            time_ratio: 1.0,
            pitch_ratio: 1.0,
            keep_formants: false,
        }
    }
}

impl TidewaySettings {
    /// The furthest [`Tideway::set_cents`] moves the pitch: an octave either way.
    pub const MAX_CENTS: i32 = 1200;

    /// Whether these settings change nothing, so the source is copied straight through: the
    /// time ratio within a millionth of 1 and the pitch ratio exactly 1.
    pub fn passes_through(&self) -> bool {
        (self.time_ratio - 1.0).abs() < 1e-6 && self.pitch_ratio == 1.0
    }

    /// The engine's frame size at `sample_rate`: 4096 at 44.1 and 48 kHz (2048 with
    /// formants kept), doubling per octave of sample rate (kept between 256 and 65536).
    pub fn frame_size(&self, sample_rate: u32) -> usize {
        let octaves = (f64::from(sample_rate.max(1)) / 44_100.0).log2().round() as i32;
        let exponent = (if self.keep_formants { 11 } else { 12 } + octaves).clamp(8, 16);
        1 << exponent
    }
}

/// A stretching, pitch-shifting stream over a [`TidewaySource`].
///
/// [`Tideway::render`] allocates nothing and can run on the audio thread. Building the
/// engine does allocate: [`Tideway::new`], [`Tideway::set_keep_formants`] while it
/// runs, and the first [`Tideway::set_cents`] of a stream that was passing through.
pub struct Tideway<S: TidewaySource> {
    sample_rate: u32,
    channels: usize,
    settings: TidewaySettings,
    engine: Option<Undertow>,
    source: S,
    buf: Vec<Vec<f32>>,
}

impl<S: TidewaySource> Tideway<S> {
    /// A stream of `channels` channels (1 or 2) at `sample_rate` reading from `source`.
    pub fn new(sample_rate: u32, channels: usize, source: S, settings: TidewaySettings) -> Self {
        let channels = channels.clamp(1, 2);
        let mut s = Tideway {
            sample_rate,
            channels,
            settings,
            engine: None,
            source,
            buf: vec![vec![0.0; MAX_BLOCK]; channels],
        };
        if !settings.passes_through() {
            s.start_engine();
        }
        s
    }

    pub fn settings(&self) -> TidewaySettings {
        self.settings
    }

    pub fn source(&self) -> &S {
        &self.source
    }

    pub fn source_mut(&mut self) -> &mut S {
        &mut self.source
    }

    /// Fills each channel of `out` with the next `frames` frames.
    pub fn render(&mut self, out: &mut [&mut [f32]], frames: usize) {
        let Some(engine) = self.engine.as_mut() else {
            self.source.pull(out, frames);
            return;
        };
        let mut done = 0;
        while done < frames {
            if stalled(engine) {
                for ch in out.iter_mut() {
                    let end = frames.min(ch.len());
                    if done < end {
                        ch[done..end].fill(0.0);
                    }
                }
                return;
            }
            let mut ready = engine.available();
            while ready == 0 {
                feed_hop(engine, &mut self.source, &mut self.buf);
                ready = engine.available();
            }
            while done < frames && ready > 0 {
                let n = MAX_BLOCK.min(ready).min(frames - done);
                let mut parts: [&mut [f32]; 2] = Default::default();
                let mut used = 0;
                for (slot, ch) in parts.iter_mut().zip(out.iter_mut()) {
                    let end = (done + n).min(ch.len());
                    *slot = &mut ch[done.min(end)..end];
                    used += 1;
                }
                engine.retrieve(&mut parts[..used], n);
                ready -= n;
                done += n;
            }
        }
    }

    /// Moves the pitch by `cents` (limited to an octave either way).
    pub fn set_cents(&mut self, cents: i32) {
        let cents = cents.clamp(-TidewaySettings::MAX_CENTS, TidewaySettings::MAX_CENTS);
        self.settings.pitch_ratio = 2f64.powf(f64::from(cents) / 1200.0);
        // Once running, the engine stays even at no shift, so tweaking it does not glitch.
        match self.engine.as_mut() {
            None => self.start_engine(),
            Some(e) => e.set_factors(self.settings.time_ratio, self.settings.pitch_ratio),
        }
    }

    /// Turns formant keeping on or off (the frame size changes, so a running engine restarts).
    pub fn set_keep_formants(&mut self, keep: bool) {
        self.settings.keep_formants = keep;
        if self.engine.is_some() {
            self.start_engine();
        }
    }

    fn start_engine(&mut self) {
        let fft_size = self.settings.frame_size(self.sample_rate);
        let keeper = (self.settings.keep_formants && self.settings.pitch_ratio != 1.0)
            .then(|| VowelAnchor::new(self.sample_rate as i32, CUTOFF_QUEFRENCY, fft_size));
        let mut engine = Undertow::with_formants(fft_size, true, keeper, self.channels, MAX_BLOCK);
        engine.set_factors(self.settings.time_ratio, self.settings.pitch_ratio);
        // Drop the latency, so the output starts with the input.
        let mut to_drop = engine
            .latency_for_stretch((self.settings.time_ratio * self.settings.pitch_ratio) as f32);
        let mut sink = vec![vec![0.0f32; MAX_BLOCK]; self.channels];
        while to_drop > 0 {
            if stalled(&engine) {
                break;
            }
            feed_hop(&mut engine, &mut self.source, &mut self.buf);
            let total = engine.available().min(to_drop);
            let mut got = 0;
            while got < total {
                let n = MAX_BLOCK.min(total - got);
                let mut parts: [&mut [f32]; 2] = Default::default();
                for (slot, v) in parts.iter_mut().zip(sink.iter_mut()) {
                    *slot = &mut v[..];
                }
                engine.retrieve(&mut parts[..self.channels], n);
                got += n;
            }
            to_drop -= total;
        }
        self.engine = Some(engine);
    }
}

/// Feeds the engine what it needs for its next analysis.
fn feed_hop<S: TidewaySource>(engine: &mut Undertow, source: &mut S, buf: &mut [Vec<f32>]) {
    let mut needed = engine.samples_to_next_hop();
    while needed > 0 {
        let n = needed.min(MAX_BLOCK);
        let channels = buf.len().min(2);
        {
            let mut parts: [&mut [f32]; 2] = Default::default();
            for (slot, v) in parts.iter_mut().zip(buf.iter_mut()) {
                *slot = &mut v[..n];
            }
            source.pull(&mut parts[..channels], n);
        }
        let mut parts: [&[f32]; 2] = [&[], &[]];
        for (slot, v) in parts.iter_mut().zip(buf.iter()) {
            *slot = &v[..n];
        }
        engine.feed(&parts[..channels], n);
        needed -= n;
    }
}

/// Needs no input yet has no output: can happen at extreme ratios, and recovers when the
/// ratios change.
fn stalled(engine: &Undertow) -> bool {
    engine.samples_to_next_hop() == 0 && engine.available() == 0
}

/// Reads interleaved samples, then silence.
struct InterleavedSource<'a> {
    samples: &'a [f32],
    channels: usize,
    pos: usize,
}

impl TidewaySource for InterleavedSource<'_> {
    fn pull(&mut self, out: &mut [&mut [f32]], frames: usize) {
        let total = self.samples.len() / self.channels.max(1);
        for (ch, dst) in out.iter_mut().enumerate() {
            let src = ch.min(self.channels - 1);
            for (i, d) in dst.iter_mut().enumerate().take(frames) {
                let f = self.pos + i;
                *d = if f < total {
                    self.samples[f * self.channels + src]
                } else {
                    0.0
                };
            }
        }
        self.pos += frames;
    }
}

/// Stretches and pitch-shifts interleaved audio of 1 or 2 channels offline: the result has
/// `round(frames * time_ratio)` frames and the same channel count.
pub fn tideway_stretch(
    input: &[f32],
    channels: usize,
    sample_rate: u32,
    settings: TidewaySettings,
) -> Vec<f32> {
    let channels = channels.clamp(1, 2);
    let frames = input.len() / channels;
    let out_frames = (frames as f64 * settings.time_ratio.max(0.0)).round() as usize;
    let source = InterleavedSource {
        samples: input,
        channels,
        pos: 0,
    };
    let mut stream = Tideway::new(sample_rate, channels, source, settings);
    let mut planar = vec![vec![0.0f32; out_frames]; channels];
    let mut done = 0;
    while done < out_frames {
        let n = MAX_BLOCK.min(out_frames - done);
        let mut parts: [&mut [f32]; 2] = Default::default();
        for (slot, v) in parts.iter_mut().zip(planar.iter_mut()) {
            *slot = &mut v[done..done + n];
        }
        stream.render(&mut parts[..channels], n);
        done += n;
    }
    let mut out = Vec::with_capacity(out_frames * channels);
    for f in 0..out_frames {
        for ch in &planar {
            out.push(ch[f]);
        }
    }
    out
}

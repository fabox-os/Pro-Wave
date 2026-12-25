//! The writer thread of a [`super::Capture`]: it takes the audio from the ring and writes one
//! 32-bit float WAV file per recording, so a slow disk never reaches the audio thread.
use super::{CaptureError, InputSource, Recorded, Shared};
use rtrb::Consumer;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How far back a recording can reach when the writer thread was a moment late to start it.
const HISTORY_SECONDS: usize = 1;
/// How often the header of a growing file is brought up to date.
const HEADER_REFRESH: Duration = Duration::from_secs(1);
/// A WAV file cannot hold more audio than its 32-bit sizes can count.
const MAX_DATA_BYTES: u64 = u32::MAX as u64 - 36;

/// A 32-bit float WAV file that grows.
pub(super) struct WavFile {
    out: BufWriter<File>,
    channels: u16,
    sample_rate: u32,
    data_bytes: u64,
}

impl WavFile {
    pub(super) fn create(path: &Path, channels: u16, sample_rate: u32) -> std::io::Result<Self> {
        let mut file = Self {
            out: BufWriter::with_capacity(1 << 16, File::create(path)?),
            channels,
            sample_rate,
            data_bytes: 0,
        };
        let header = file.header();
        file.out.write_all(&header)?;
        Ok(file)
    }

    fn header(&self) -> [u8; 44] {
        let block = u32::from(self.channels) * 4;
        let data = self.data_bytes.min(MAX_DATA_BYTES) as u32;
        let mut h = [0u8; 44];
        h[0..4].copy_from_slice(b"RIFF");
        h[4..8].copy_from_slice(&(36 + data).to_le_bytes());
        h[8..16].copy_from_slice(b"WAVEfmt ");
        h[16..20].copy_from_slice(&16u32.to_le_bytes());
        h[20..22].copy_from_slice(&3u16.to_le_bytes()); // IEEE float
        h[22..24].copy_from_slice(&self.channels.to_le_bytes());
        h[24..28].copy_from_slice(&self.sample_rate.to_le_bytes());
        h[28..32].copy_from_slice(&(self.sample_rate * block).to_le_bytes());
        h[32..34].copy_from_slice(&(block as u16).to_le_bytes());
        h[34..36].copy_from_slice(&32u16.to_le_bytes());
        h[36..40].copy_from_slice(b"data");
        h[40..44].copy_from_slice(&data.to_le_bytes());
        h
    }

    /// Whether one more frame still fits.
    fn has_room(&self) -> bool {
        self.data_bytes + u64::from(self.channels) * 4 <= MAX_DATA_BYTES
    }

    pub(super) fn write_frame(&mut self, frame: &[f32]) -> std::io::Result<()> {
        for s in frame {
            let v = if s.is_finite() { *s } else { 0.0 };
            self.out.write_all(&v.to_le_bytes())?;
        }
        self.data_bytes += frame.len() as u64 * 4;
        Ok(())
    }

    /// Brings the header up to date, so what is written so far can be read.
    pub(super) fn refresh(&mut self) -> std::io::Result<()> {
        let header = self.header();
        self.out.flush()?;
        self.out.seek(SeekFrom::Start(0))?;
        self.out.write_all(&header)?;
        self.out.seek(SeekFrom::End(0))?;
        Ok(())
    }

    fn finish(mut self) -> std::io::Result<()> {
        self.refresh()?;
        self.out.flush()
    }
}

/// One recording on the writer thread.
pub(super) struct Rec {
    path: PathBuf,
    source: InputSource,
    file: WavFile,
    /// The first frame of the stream that belongs to the recording.
    from_frame: u64,
    latency_frames: u64,
    frames: u64,
    lost: bool,
    /// The file can take no more (full, or the disk failed).
    closed: bool,
}

impl Rec {
    /// Writes the part of `samples` (whole frames starting at stream frame `base`) that
    /// belongs to the recording.
    fn feed(&mut self, base: u64, samples: &[f32], channels: usize) {
        let frames = (samples.len() / channels) as u64;
        if self.closed || base + frames <= self.from_frame {
            return;
        }
        let skip = self.from_frame.saturating_sub(base) as usize;
        for frame in samples.chunks_exact(channels).skip(skip) {
            let pair = match self.source {
                InputSource::Mono(c) => [frame[usize::from(c)], 0.0],
                InputSource::Stereo(c) => [frame[usize::from(c)], frame[usize::from(c) + 1]],
                // Never started (see `start_rec`), so nothing is written for them.
                InputSource::None | InputSource::Bus(_) => [0.0, 0.0],
            };
            let out = &pair[..usize::from(self.source.file_channels())];
            if !self.file.has_room() || self.file.write_frame(out).is_err() {
                self.lost = true;
                self.closed = true;
                return;
            }
            self.frames += 1;
        }
    }

    fn finish(self) -> Result<Recorded, CaptureError> {
        let (path, frames, lost) = (self.path, self.frames, self.lost);
        let latency_frames = self.latency_frames;
        let (channels, sample_rate) = (self.file.channels, self.file.sample_rate);
        self.file.finish()?;
        Ok(Recorded {
            path,
            frames,
            sample_rate,
            channels,
            latency_frames,
            lost,
        })
    }
}

pub(super) enum Ctl {
    Start {
        id: u32,
        path: PathBuf,
        source: InputSource,
        from_frame: u64,
        latency_frames: u64,
        reply: Sender<Result<(), CaptureError>>,
    },
    Stop {
        id: u32,
        up_to: u64,
        reply: Sender<Result<Recorded, CaptureError>>,
    },
}

/// The writer thread: takes the audio from the ring and feeds each running recording.
pub(super) fn writer_loop(
    mut ring: Consumer<f32>,
    ctl: Receiver<Ctl>,
    channels: usize,
    sample_rate: u32,
    shared: Arc<Shared>,
) {
    let mut consumed = 0u64;
    let mut recs: Vec<(u32, Rec)> = Vec::new();
    let mut scratch: Vec<f32> = Vec::new();
    // The latest audio, for a recording that starts a moment before the thread hears of it.
    let mut history: VecDeque<f32> = VecDeque::new();
    let history_samples = sample_rate as usize * channels * HISTORY_SECONDS;
    let mut overruns_seen = 0u64;
    let mut refreshed = Instant::now();
    loop {
        let n = ring.slots() / channels * channels;
        if n > 0 {
            scratch.clear();
            if let Ok(chunk) = ring.read_chunk(n) {
                let (a, b) = chunk.as_slices();
                scratch.extend_from_slice(a);
                scratch.extend_from_slice(b);
                chunk.commit_all();
            }
            for (_, rec) in &mut recs {
                rec.feed(consumed, &scratch, channels);
            }
            consumed += (scratch.len() / channels) as u64;
            history.extend(scratch.iter().copied());
            let extra = history.len().saturating_sub(history_samples);
            history.drain(..extra);
        }
        let overruns = shared.overruns.load(Ordering::Relaxed);
        if overruns != overruns_seen {
            // Audio is missing from the ring: the running files are shorter than the take.
            overruns_seen = overruns;
            for (_, rec) in &mut recs {
                rec.lost = true;
            }
        }
        if shared.failed.load(Ordering::Relaxed) {
            // The input stopped for good: the running files end short of the take.
            for (_, rec) in &mut recs {
                rec.lost = true;
            }
        }
        let msg = if n == 0 {
            match ctl.recv_timeout(Duration::from_millis(2)) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match ctl.try_recv() {
                Ok(m) => Some(m),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => break,
            }
        };
        match msg {
            Some(Ctl::Start {
                id,
                path,
                source,
                from_frame,
                latency_frames,
                reply,
            }) => {
                let result = start_rec(
                    &path,
                    source,
                    from_frame,
                    latency_frames,
                    channels,
                    sample_rate,
                )
                .map(|mut rec| {
                    // The part that went by before this message was handled.
                    let have = (history.len() / channels) as u64;
                    history.make_contiguous();
                    rec.feed(consumed - have, history.as_slices().0, channels);
                    recs.push((id, rec));
                });
                let _ = reply.send(result);
            }
            Some(Ctl::Stop { id, up_to, reply }) => {
                // Drain the ring up to the frames the device had delivered when Stop was
                // requested, so a writer thread that fell behind does not lose the end of the
                // take (or all of it). If the device stopped, the ring empties and we stop.
                while consumed < up_to {
                    let n = ring.slots() / channels * channels;
                    if n == 0 {
                        break;
                    }
                    scratch.clear();
                    if let Ok(chunk) = ring.read_chunk(n) {
                        let (a, b) = chunk.as_slices();
                        scratch.extend_from_slice(a);
                        scratch.extend_from_slice(b);
                        chunk.commit_all();
                    }
                    for (_, rec) in &mut recs {
                        rec.feed(consumed, &scratch, channels);
                    }
                    consumed += (scratch.len() / channels) as u64;
                    history.extend(scratch.iter().copied());
                    let extra = history.len().saturating_sub(history_samples);
                    history.drain(..extra);
                }
                let result = match recs.iter().position(|(i, _)| *i == id) {
                    Some(at) => recs.remove(at).1.finish(),
                    None => Err(CaptureError::Closed),
                };
                let _ = reply.send(result);
            }
            None => {}
        }
        if refreshed.elapsed() >= HEADER_REFRESH {
            refreshed = Instant::now();
            for (_, rec) in &mut recs {
                if rec.file.refresh().is_err() {
                    rec.lost = true;
                }
            }
        }
    }
    for (_, rec) in recs {
        let _ = rec.finish();
    }
}

pub(super) fn start_rec(
    path: &Path,
    source: InputSource,
    from_frame: u64,
    latency_frames: u64,
    channels: usize,
    sample_rate: u32,
) -> Result<Rec, CaptureError> {
    if !source.is_device() {
        return Err(CaptureError::NotDeviceInput);
    }
    if usize::from(source.needs()) > channels {
        return Err(CaptureError::MissingChannels {
            needs: source.needs(),
            has: channels as u16,
        });
    }
    Ok(Rec {
        path: path.to_path_buf(),
        source,
        file: WavFile::create(path, source.file_channels(), sample_rate)?,
        from_frame,
        latency_frames,
        frames: 0,
        lost: false,
        closed: false,
    })
}

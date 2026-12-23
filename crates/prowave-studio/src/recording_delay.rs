//! Logic Pro's Recording Delay (Settings > Audio) and a built-in way to measure it with a
//! loopback cable, as the Ping button of Logic's I/O plug-in does. The value is added to the
//! delays the audio system reports when a recording is lined up with the song.
use crate::waker::Waker;
use prowave_engine::LoopbackError;
use prowave_engine::Measurement;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::TryRecvError;

/// The most the setting moves a recording, in samples either way.
pub const MOST: i32 = 20_000;

#[derive(Default)]
pub struct RecordingDelay {
    pub samples: i32,
    /// The measuring window is open.
    pub window: bool,
    /// The input channel the loop comes back on, from 0.
    pub channel: u16,
    pub running: Option<Receiver<Result<Measurement, LoopbackError>>>,
    pub result: Option<Result<Measurement, LoopbackError>>,
}

fn file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join("recording_delay.txt"))
}

pub fn parse(text: &str) -> i32 {
    text.trim().parse::<i32>().unwrap_or(0).clamp(-MOST, MOST)
}

impl RecordingDelay {
    pub fn load() -> Self {
        let samples = file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map_or(0, |text| parse(&text));
        Self {
            samples,
            ..Self::default()
        }
    }

    /// Best effort. Tests write nothing.
    pub fn save(&self) {
        if cfg!(any(test, feature = "test-support")) {
            return;
        }
        let Some(file) = file() else { return };
        let result = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, self.samples.to_string()));
        if let Err(e) = result {
            tracing::warn!("could not save the recording delay: {e}");
        }
    }

    /// The delay a recording is moved back by, in microseconds: `reported_us` and this
    /// setting, at `rate` samples a second.
    pub fn compensation_us(&self, reported_us: u32, rate: u32) -> u32 {
        let extra = i64::from(self.samples) * 1_000_000 / i64::from(rate.max(1));
        (i64::from(reported_us) + extra).clamp(0, i64::from(u32::MAX)) as u32
    }

    /// What `m` asks the setting to be, at `rate` (the input may run at another rate).
    pub fn value_of(m: &Measurement, rate: u32) -> i32 {
        let samples = m.offset_frames as f64 * f64::from(rate) / f64::from(m.sample_rate.max(1));
        (samples.round() as i64).clamp(i64::from(-MOST), i64::from(MOST)) as i32
    }

    pub fn poll(&mut self) {
        let Some(running) = &self.running else {
            return;
        };
        match running.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(result) => self.result = Some(result),
            Err(TryRecvError::Disconnected) => {
                self.result = Some(Err(LoopbackError::NotHeard));
            }
        }
        self.running = None;
    }

    pub fn start(
        &mut self,
        output: Option<String>,
        input: Option<String>,
        buffer: Option<u32>,
        waker: &Waker,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        let channel = self.channel;
        let waker = waker.clone();
        let spawned = std::thread::Builder::new()
            .name("prowave-loopback".into())
            .spawn(move || {
                let found = prowave_engine::measure_loopback(
                    output.as_deref(),
                    input.as_deref(),
                    channel,
                    buffer,
                );
                // The window may be gone.
                let _ = tx.send(found);
                waker.wake();
            });
        self.result = None;
        match spawned {
            Ok(_) => self.running = Some(rx),
            Err(e) => self.result = Some(Err(LoopbackError::Backend(e.to_string()))),
        }
    }
}

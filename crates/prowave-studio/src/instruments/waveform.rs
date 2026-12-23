//! The waveform of a sound, for Quick Sampler and the drum pads: decoded in the background
//! (and shared with the instrument that plays it), drawn with the trimmed part bright.
use crate::waker::Waker;
use prowave_engine::sample_file::SampleData;
use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;

/// Columns of peaks kept for one sound.
const COLUMNS: usize = 2048;

pub struct Wave {
    pub sample: Arc<SampleData>,
    /// The lowest and highest value of each column.
    pub peaks: Vec<(f32, f32)>,
}

impl Wave {
    pub fn new(sample: Arc<SampleData>) -> Self {
        let n = sample.frames.len();
        let columns = COLUMNS.min(n);
        let peaks = (0..columns)
            .map(|c| {
                let (from, to) = (c * n / columns, (c + 1) * n / columns);
                sample.frames[from..to]
                    .iter()
                    .fold((0.0f32, 0.0f32), |(lo, hi), f| {
                        (lo.min(f[0]).min(f[1]), hi.max(f[0]).max(f[1]))
                    })
            })
            .collect();
        Self { sample, peaks }
    }

    pub fn frames(&self) -> u32 {
        self.sample.frames.len().min(u32::MAX as usize) as u32
    }
}

enum Slot {
    Loading(Receiver<Result<Arc<Wave>, String>>),
    Done(Result<Arc<Wave>, String>),
}

/// The waveforms of the sounds looked at.
#[derive(Default)]
pub struct Cache(HashMap<PathBuf, Slot>);

impl Cache {
    /// The waveform of the file at `path`: `None` while it is being read.
    pub fn get(&mut self, waker: &Waker, path: &Path) -> Option<Result<Arc<Wave>, String>> {
        let slot = self.0.entry(path.to_path_buf()).or_insert_with(|| {
            let (tx, rx) = channel();
            let file = path.to_path_buf();
            let spawned = crate::host::Builder::new()
                .name("waveform".into())
                .spawn(move || {
                    let loaded = crate::sampler_load::load_sample(&file, false)
                        .map(|s| Arc::new(Wave::new(s)));
                    let _ = tx.send(loaded);
                });
            match spawned {
                Ok(_) => Slot::Loading(rx),
                Err(e) => Slot::Done(Err(e.to_string())),
            }
        });
        if let Slot::Loading(rx) = slot {
            match rx.try_recv() {
                Ok(done) => *slot = Slot::Done(done),
                Err(TryRecvError::Empty) => {
                    waker.wake_after(crate::redraw::moving_interval());
                    return None;
                }
                Err(TryRecvError::Disconnected) => *slot = Slot::Done(Err("reader".into())),
            }
        }
        match slot {
            Slot::Done(done) => Some(done.clone()),
            Slot::Loading(_) => None,
        }
    }

    /// Forgets `path`, so that a file written again is read again.
    pub fn forget(&mut self, path: &Path) {
        self.0.remove(path);
    }
}

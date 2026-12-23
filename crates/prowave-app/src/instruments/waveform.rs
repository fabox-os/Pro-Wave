//! The waveform of a sound, for Quick Sampler and the drum pads: decoded in the background
//! (and shared with the instrument that plays it), drawn with the trimmed part bright.

use crate::waker::Waker;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

use egui::{pos2, vec2, Color32, Rect, Response, Sense, Stroke, Ui};
use prowave_engine::sample_file::SampleData;

/// Columns of peaks kept for one sound.
const COLUMNS: usize = 2048;

pub struct Wave {
    pub sample: Arc<SampleData>,
    /// The lowest and highest value of each column.
    peaks: Vec<(f32, f32)>,
}

impl Wave {
    pub(super) fn new(sample: Arc<SampleData>) -> Self {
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

/// Where the frames of a sound are on screen.
#[derive(Clone, Copy)]
pub struct Axis {
    pub rect: Rect,
    frames: u32,
}

impl Axis {
    pub fn x(&self, frame: u32) -> f32 {
        let at = f64::from(frame.min(self.frames)) / f64::from(self.frames.max(1));
        self.rect.left() + (at as f32) * self.rect.width()
    }

    pub fn frame(&self, x: f32) -> u32 {
        let at = ((x - self.rect.left()) / self.rect.width().max(1.0)).clamp(0.0, 1.0);
        (f64::from(at) * f64::from(self.frames)).round() as u32
    }
}

/// Draws the waveform `size` large, the part outside `start..end` dimmed. An `end` of 0 is
/// the end of the sound.
pub fn draw(ui: &mut Ui, wave: &Wave, size: egui::Vec2, start: u32, end: u32) -> (Response, Axis) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let axis = Axis {
        rect,
        frames: wave.frames(),
    };
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 4.0, Color32::from_rgb(0x1c, 0x1f, 0x24));
    let end = if end == 0 { wave.frames() } else { end };
    let middle = rect.center().y;
    let half = rect.height() * 0.48;
    let columns = wave.peaks.len();
    let pixels = rect.width().floor().max(1.0) as usize;
    for px in 0..pixels {
        if columns == 0 {
            break;
        }
        let from = px * columns / pixels;
        let to = ((px + 1) * columns / pixels).clamp(from + 1, columns);
        let (lo, hi) = wave.peaks[from..to]
            .iter()
            .fold((0.0f32, 0.0f32), |(lo, hi), p| (lo.min(p.0), hi.max(p.1)));
        let x = rect.left() + px as f32 + 0.5;
        let inside = x >= axis.x(start) && x <= axis.x(end);
        let color = if inside {
            Color32::from_rgb(0x6f, 0xc3, 0xdf)
        } else {
            Color32::from_gray(0x55)
        };
        g.vline(
            x,
            pos2(0.0, middle - hi.min(1.0) * half).y..=middle - lo.max(-1.0) * half + 1.0,
            Stroke::new(1.0, color),
        );
    }
    (response, axis)
}

/// A vertical handle over the waveform, with a grip at the top.
pub fn handle(ui: &Ui, axis: &Axis, frame: u32, color: Color32) {
    let g = ui.painter_at(axis.rect);
    let x = axis.x(frame).min(axis.rect.right() - 1.0);
    g.vline(x, axis.rect.y_range(), Stroke::new(1.5, color));
    g.rect_filled(
        Rect::from_min_size(pos2(x - 4.0, axis.rect.top()), vec2(8.0, 8.0)),
        2.0,
        color,
    );
}

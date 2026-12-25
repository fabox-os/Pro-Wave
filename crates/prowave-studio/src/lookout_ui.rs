//! Lookout, Show Spectrogram (an audio region's right-click menu): a window with the region's
//! spectrogram, time left to right, frequency bottom to top and loudness as colour, so a
//! picture made with Inkwave (Paint Image to Audio) can be seen, and any recording looked into.
//! The spectrum is measured on a worker thread (`prowave_engine::lookout`, Hann frames); the
//! frequency axis (logarithmic or linear), the colours and the range shown are changed at once,
//! from the measurement already made.
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::picture::Picture;
use crate::ViewState;
use prowave_engine::LookoutMap;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// How levels are coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colors {
    Magma,
    Viridis,
    Grey,
}

impl Colors {
    pub const ALL: [Colors; 3] = [Colors::Magma, Colors::Viridis, Colors::Grey];

    pub fn name(self) -> &'static str {
        match self {
            Colors::Magma => tr("Magma"),
            Colors::Viridis => tr("Viridis"),
            Colors::Grey => tr("Grey"),
        }
    }
}

/// What the picture is drawn with: when one of these changes it is drawn again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub log: bool,
    pub colors: Colors,
    pub range_db: f32,
}

/// The open Lookout window.
pub struct Window {
    pub title: String,
    /// The measurement while it is being made.
    pub pending: Option<Receiver<Result<LookoutMap, String>>>,
    pub map: Option<LookoutMap>,
    pub error: Option<String>,
    pub look: Look,
    pub texture: Option<(Look, Picture)>,
    /// The region's length, known before it is measured.
    pub secs: f64,
}

/// The Lookout window, while one is open.
#[derive(Default)]
pub struct LookoutView {
    pub window: Option<Window>,
}

impl LookoutView {
    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }

    pub fn close(&mut self) {
        self.window = None;
    }
}

/// Rows of the drawn picture (it is stretched to the window).
pub const ROWS: usize = 512;
/// At most this many frames across: a long region is looked at in steps further apart.
const MAX_FRAMES: usize = 3000;
/// The lowest frequency of the logarithmic axis, in Hz.
const LOG_LOW_HZ: f32 = 20.0;

const DEFAULT_LOOK: Look = Look {
    log: true,
    colors: Colors::Magma,
    range_db: 80.0,
};

/// The colour of `t`, from 0 (quietest shown) to 1 (loudest).
pub fn color_at(colors: Colors, t: f32) -> [u8; 3] {
    let stops: &[[u8; 3]] = match colors {
        Colors::Magma => &[
            [0, 0, 4],
            [59, 15, 112],
            [140, 41, 129],
            [222, 73, 104],
            [254, 159, 109],
            [252, 253, 191],
        ],
        Colors::Viridis => &[
            [68, 1, 84],
            [65, 68, 135],
            [42, 120, 142],
            [34, 168, 132],
            [122, 209, 81],
            [253, 231, 37],
        ],
        Colors::Grey => &[[0, 0, 0], [255, 255, 255]],
    };
    let t = t.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
    let i = (t.floor() as usize).min(stops.len() - 2);
    let f = t - i as f32;
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * f).round() as u8;
    let (a, b) = (stops[i], stops[i + 1]);
    [mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2])]
}

/// The frequencies shown from the bottom to the top of the axis.
pub fn axis(map: &LookoutMap, log: bool) -> (f32, f32) {
    let top = map.sample_rate as f32 / 2.0;
    if log {
        (LOG_LOW_HZ.min(top / 2.0), top)
    } else {
        (0.0, top)
    }
}

/// The frequency at height `v` of the axis (0 bottom, 1 top).
pub fn hz_at(low: f32, high: f32, log: bool, v: f32) -> f32 {
    if log {
        low * (high / low).powf(v)
    } else {
        low + (high - low) * v
    }
}

/// The level of one row (`bins` lo..hi, fractional) of frame `m`: the loudest bin of the
/// row's span, or, where a row is thinner than a bin, the level between the two nearest.
fn row_level(map: &LookoutMap, m: usize, lo: f32, hi: f32) -> f32 {
    let last = map.bins - 1;
    if hi - lo < 1.0 {
        let c = ((lo + hi) / 2.0).clamp(0.0, last as f32);
        let (k, f) = (c.floor() as usize, c.fract());
        let (a, b) = (map.at(m, k), map.at(m, (k + 1).min(last)));
        return a + (b - a) * f;
    }
    let (k0, k1) = (
        (lo.ceil() as usize).min(last),
        (hi.floor() as usize).min(last),
    );
    (k0..=k1.max(k0))
        .map(|k| map.at(m, k))
        .fold(f32::MIN, f32::max)
}

/// The map as a picture: one column per frame, `rows` rows from the top frequency down,
/// coloured from `range_db` below the loudest level up to it. Returns its width and the pixels,
/// row after row.
pub fn pixels(map: &LookoutMap, look: Look, rows: usize) -> (usize, Vec<[u8; 3]>) {
    let width = map.frames.max(1);
    let (low, high) = axis(map, look.log);
    let top_db = map.max_db();
    let range = look.range_db.max(1.0);
    let spans: Vec<(f32, f32)> = (0..rows)
        .map(|r| {
            let v_top = 1.0 - r as f32 / rows as f32;
            let v_bottom = 1.0 - (r + 1) as f32 / rows as f32;
            (
                map.hz_bin(hz_at(low, high, look.log, v_bottom)),
                map.hz_bin(hz_at(low, high, look.log, v_top)),
            )
        })
        .collect();
    let mut pixels = vec![[0; 3]; width * rows];
    for m in 0..map.frames {
        for (r, &(lo, hi)) in spans.iter().enumerate() {
            let db = row_level(map, m, lo, hi);
            pixels[r * width + m] = color_at(look.colors, (db - (top_db - range)) / range);
        }
    }
    (width, pixels)
}

/// Measures `mono` (at `rate`), at most [`MAX_FRAMES`] frames across.
fn measure(mono: &[f32], rate: u32) -> LookoutMap {
    let size = if rate > 60_000 { 4096 } else { 2048 };
    let hop = (mono.len() / MAX_FRAMES).max(size / 4);
    prowave_engine::lookout(mono, rate, size, hop)
}

/// Opens the Lookout window on region `r` of track `t` (the part of its file the region plays)
/// and starts measuring it.
pub fn open(p: &Project, s: &mut ViewState, t: usize, r: usize) {
    let Some(region) = p.tracks.get(t).and_then(|x| x.regions.get(r)) else {
        return;
    };
    let Some(audio) = region.audio.as_ref() else {
        s.status = Some(tr("Show Spectrogram: this region has no audio").into());
        return;
    };
    let file = audio.file.clone();
    let map = p.tempo_map();
    let len_secs =
        map.seconds_at(p.region_end_beats(region)) - map.seconds_at(p.region_start_beats(region));
    let (start_frame, len_frames) = (audio.start_frame as usize, audio.len_frames);
    let (tx, pending) = channel();
    let spawned = std::thread::Builder::new()
        .name("prowave-lookout".into())
        .spawn(move || {
            let done = file.read_stereo().map_err(|e| e.to_string()).map(|st| {
                let frames = st.len() / 2;
                let from = start_frame.min(frames);
                let to = len_frames.map_or(frames, |n| (from + n as usize).min(frames));
                let mono: Vec<f32> = st[from * 2..to * 2]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|f| (f[0] + f[1]) * 0.5)
                    .collect();
                measure(&mono, file.sample_rate)
            });
            let _ = tx.send(done);
        });
    let look = s.lookout.window.as_ref().map_or(DEFAULT_LOOK, |w| w.look);
    match spawned {
        Ok(_) => {
            s.lookout.window = Some(Window {
                title: trf("Spectrogram: {}", &[&region.name]),
                pending: Some(pending),
                map: None,
                error: None,
                look,
                texture: None,
                secs: len_secs.max(0.0),
            })
        }
        Err(e) => s.status = Some(trf("Spectrogram failed: {}", &[&e])),
    }
}

/// A frequency as a short label: `440`, `2k`, `1.5k`.
pub fn hz_label(hz: f32) -> String {
    if hz >= 1000.0 {
        let k = hz / 1000.0;
        if (k - k.round()).abs() < 0.05 {
            format!("{}k", k.round())
        } else {
            format!("{k:.1}k")
        }
    } else {
        format!("{}", hz.round())
    }
}

/// The frequencies that get a printed tick.
pub fn freq_ticks(low: f32, high: f32, log: bool) -> Vec<f32> {
    let all: &[f32] = if log {
        &[
            50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0, 20_000.0,
        ]
    } else {
        &[
            2000.0, 4000.0, 6000.0, 8000.0, 10_000.0, 12_000.0, 16_000.0, 20_000.0,
        ]
    };
    all.iter()
        .copied()
        .filter(|f| *f > low && *f < high * 0.995)
        .collect()
}

/// Takes in the measurement once it is made. Returns whether it is still being made.
pub fn collect(w: &mut Window) -> bool {
    let Some(rx) = &w.pending else {
        return false;
    };
    match rx.try_recv() {
        Ok(Ok(map)) => w.map = Some(map),
        Ok(Err(e)) => w.error = Some(trf("Spectrogram failed: {}", &[&e])),
        Err(TryRecvError::Empty) => return true,
        Err(TryRecvError::Disconnected) => {
            w.error = Some(trf("Spectrogram failed: {}", &[&"stopped"]));
        }
    }
    w.pending = None;
    false
}

/// Where a tick of the frequency axis is, from 0 (bottom) to 1 (top).
pub fn freq_place(hz: f32, low: f32, high: f32, log: bool) -> f32 {
    if log {
        (hz / low).ln() / (high / low).ln()
    } else {
        (hz - low) / (high - low)
    }
}

/// The ticks of the time axis of `secs` seconds (more than none), in seconds.
pub fn time_ticks(secs: f64) -> Vec<f64> {
    let secs = secs.max(0.001);
    let step = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0]
        .into_iter()
        .find(|s| secs / s <= 10.0)
        .unwrap_or(120.0);
    let mut ticks = Vec::new();
    let mut t = 0.0;
    while t <= secs {
        ticks.push(t);
        t += step;
    }
    ticks
}

//! Lookout, Show Spectrogram (an audio region's right-click menu): a window with the region's
//! spectrogram, time left to right, frequency bottom to top and loudness as colour, so a
//! picture made with Inkwave (Paint Image to Audio) can be seen, and any recording looked into.
//! The spectrum is measured on a worker thread (`prowave_engine::lookout`, Hann frames); the
//! frequency axis (logarithmic or linear), the colours and the range shown are changed at once,
//! from the measurement already made.
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::picture::Picture;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Stroke};
use prowave_engine::LookoutMap;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// Rows of the drawn picture (it is stretched to the window).
const ROWS: usize = 512;
/// At most this many frames across: a long region is looked at in steps further apart.
const MAX_FRAMES: usize = 3000;
/// The lowest frequency of the logarithmic axis, in Hz.
const LOG_LOW_HZ: f32 = 20.0;

/// How levels are coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colors {
    Magma,
    Viridis,
    Grey,
}

impl Colors {
    const ALL: [Colors; 3] = [Colors::Magma, Colors::Viridis, Colors::Grey];

    fn name(self) -> &'static str {
        match self {
            Colors::Magma => tr("Magma"),
            Colors::Viridis => tr("Viridis"),
            Colors::Grey => tr("Grey"),
        }
    }
}

/// The colour of `t`, from 0 (quietest shown) to 1 (loudest).
fn color_at(colors: Colors, t: f32) -> Color32 {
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
    Color32::from_rgb(mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2]))
}

/// What the picture is drawn with: when one of these changes it is drawn again.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    log: bool,
    colors: Colors,
    range_db: f32,
}

const DEFAULT_LOOK: Look = Look {
    log: true,
    colors: Colors::Magma,
    range_db: 80.0,
};

/// The open Lookout window.
struct Window {
    title: String,
    /// The measurement while it is being made.
    pending: Option<Receiver<Result<LookoutMap, String>>>,
    map: Option<LookoutMap>,
    error: Option<String>,
    look: Look,
    texture: Option<(Look, Picture)>,
    /// The region's length, known before it is measured.
    secs: f64,
}

/// The Lookout window, while one is open.
#[derive(Default)]
pub struct LookoutView {
    window: Option<Window>,
}

impl LookoutView {
    pub(crate) fn is_open(&self) -> bool {
        self.window.is_some()
    }

    pub(crate) fn close(&mut self) {
        self.window = None;
    }
}

/// The frequencies shown from the bottom to the top of the axis.
fn axis(map: &LookoutMap, log: bool) -> (f32, f32) {
    let top = map.sample_rate as f32 / 2.0;
    if log {
        (LOG_LOW_HZ.min(top / 2.0), top)
    } else {
        (0.0, top)
    }
}

/// The frequency at height `v` of the axis (0 bottom, 1 top).
fn hz_at(low: f32, high: f32, log: bool, v: f32) -> f32 {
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
/// coloured from `range_db` below the loudest level up to it.
fn picture(map: &LookoutMap, look: Look, rows: usize) -> egui::ColorImage {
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
    let mut pixels = vec![Color32::BLACK; width * rows];
    for m in 0..map.frames {
        for (r, &(lo, hi)) in spans.iter().enumerate() {
            let db = row_level(map, m, lo, hi);
            pixels[r * width + m] = color_at(look.colors, (db - (top_db - range)) / range);
        }
    }
    egui::ColorImage::new([width, rows], pixels)
}

/// Measures `mono` (at `rate`), at most [`MAX_FRAMES`] frames across.
fn measure(mono: &[f32], rate: u32) -> LookoutMap {
    let size = if rate > 60_000 { 4096 } else { 2048 };
    let hop = (mono.len() / MAX_FRAMES).max(size / 4);
    prowave_engine::lookout(mono, rate, size, hop)
}

/// Opens the Lookout window on region `r` of track `t` (the part of its file the region plays)
/// and starts measuring it.
pub fn open(p: &Project, s: &mut crate::UiState, t: usize, r: usize) {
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
fn hz_label(hz: f32) -> String {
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
fn freq_ticks(low: f32, high: f32, log: bool) -> Vec<f32> {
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

/// Once per frame: collects the measurement and draws the window.
pub fn show(ctx: &egui::Context, s: &mut crate::UiState) {
    let Some(mut w) = s.lookout.window.take() else {
        return;
    };
    if let Some(rx) = &w.pending {
        match rx.try_recv() {
            Ok(Ok(map)) => {
                w.map = Some(map);
                w.pending = None;
            }
            Ok(Err(e)) => {
                w.error = Some(trf("Spectrogram failed: {}", &[&e]));
                w.pending = None;
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100))
            }
            Err(TryRecvError::Disconnected) => {
                w.error = Some(trf("Spectrogram failed: {}", &[&"stopped"]));
                w.pending = None;
            }
        }
    }
    let mut open = true;
    egui::Window::new(w.title.clone())
        .id(egui::Id::unique("lookout-window"))
        .open(&mut open)
        .default_size([760.0, 420.0])
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Frequency axis"));
                ui.radio_value(&mut w.look.log, true, tr("Logarithmic"));
                ui.radio_value(&mut w.look.log, false, tr("Linear"));
                ui.separator();
                ui.label(tr("Colours"));
                egui::ComboBox::from_id_salt("lookout-colours")
                    .selected_text(w.look.colors.name())
                    .show_ui(ui, |ui| {
                        for c in Colors::ALL {
                            ui.selectable_value(&mut w.look.colors, c, c.name());
                        }
                    });
                ui.separator();
                ui.label(tr("Range"));
                ui.add(egui::Slider::new(&mut w.look.range_db, 20.0..=120.0).suffix(" dB"));
            });
            let avail = ui.available_size();
            let (rect, _) =
                ui.allocate_exact_size(avail.max(vec2(200.0, 160.0)), egui::Sense::hover());
            let plot = Rect::from_min_max(rect.min + vec2(42.0, 2.0), rect.max - vec2(4.0, 20.0));
            let g = ui.painter_at(rect);
            g.rect_filled(plot, 2.0, Color32::BLACK);
            if let Some(map) = &w.map {
                if w.texture.as_ref().map(|(l, _)| *l) != Some(w.look) {
                    let img = picture(map, w.look, ROWS);
                    let tex =
                        ctx.load_texture("lookout-picture", img, egui::TextureOptions::LINEAR);
                    w.texture = Some((w.look, Picture::new(tex)));
                }
                if let Some(tex) = w
                    .texture
                    .as_ref()
                    .and_then(|(_, t)| t.get::<egui::TextureHandle>())
                {
                    g.image(
                        tex.id(),
                        plot,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                let (low, high) = axis(map, w.look.log);
                let font = FontId::monospace(10.0);
                let ink = ui.visuals().weak_text_color();
                let grid = Stroke::new(1.0, Color32::from_white_alpha(24));
                for hz in freq_ticks(low, high, w.look.log) {
                    let v = if w.look.log {
                        (hz / low).ln() / (high / low).ln()
                    } else {
                        (hz - low) / (high - low)
                    };
                    let y = plot.bottom() - v * plot.height();
                    g.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], grid);
                    g.text(
                        pos2(plot.left() - 4.0, y),
                        Align2::RIGHT_CENTER,
                        hz_label(hz),
                        font.clone(),
                        ink,
                    );
                }
                let secs = w.secs.max(0.001);
                let step = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0]
                    .into_iter()
                    .find(|s| secs / s <= 10.0)
                    .unwrap_or(120.0);
                let mut t = 0.0;
                while t <= secs {
                    let x = plot.left() + (t / secs) as f32 * plot.width();
                    g.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], grid);
                    g.text(
                        pos2(x, plot.bottom() + 3.0),
                        Align2::CENTER_TOP,
                        format!("{t} s"),
                        font.clone(),
                        ink,
                    );
                    t += step;
                }
            } else {
                let text = w
                    .error
                    .clone()
                    .unwrap_or_else(|| tr("Analysing…").to_string());
                g.text(
                    plot.center(),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(14.0),
                    Color32::LIGHT_GRAY,
                );
            }
        });
    if open {
        s.lookout.window = Some(w);
    }
}

//! Show Spectrogram (Lookout): a region's spectrogram, and Inkwave's picture seen again.

use std::sync::Arc;

use gpui::{
    canvas, div, App, Bounds, Corners, Div, InteractiveElement, ParentElement, Pixels, RenderImage,
    Styled, Window,
};
use prowave_engine::LookoutMap;
use prowave_studio::lookout_ui::{
    self as lookout, axis, freq_place, freq_ticks, hz_label, time_ticks, Colors, Look as Drawn,
    ROWS,
};
use prowave_studio::picture::Picture;
use prowave_studio::ViewState;
use prowave_ui_kit::{dp, hex};

use super::{line, pop_up, radio, slider, State, Tool};
use crate::shell::canvas::{alpha, Area, Canvas, BLACK, WHITE};
use crate::shell::choices::say;
use crate::shell::{Look, Shell};

/// The height of the choices over the picture.
const HEAD: f32 = 34.0;

impl Shell {
    /// Show Spectrogram, from a region's menu.
    pub(in crate::shell) fn open_spectrogram(&mut self, track: usize, region: usize) {
        let (p, s) = (&self.session.project, &mut self.session.ui);
        lookout::open(p, s, track, region);
    }
}

/// The picture as the renderer takes it: blue, green, red, alpha.
fn image(map: &LookoutMap, look: Drawn) -> Option<Arc<RenderImage>> {
    let (width, pixels) = lookout::pixels(map, look, ROWS);
    let bgra = pixels
        .iter()
        .flat_map(|&[r, g, b]| [b, g, r, 255])
        .collect();
    let buffer =
        image::RgbaImage::from_raw(u32::try_from(width).ok()?, u32::try_from(ROWS).ok()?, bgra)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// Draws the picture again when the measurement or the look is new, and puts what is no
/// longer shown into `old`.
pub(super) fn follow(state: &mut State, s: &mut ViewState, old: &mut Vec<Arc<RenderImage>>) {
    let measured = s.lookout.window.as_mut().filter(|w| w.map.is_some());
    let Some(w) = measured else {
        old.extend(state.spectrogram.take());
        return;
    };
    if w.texture.as_ref().map(|(look, _)| *look) == Some(w.look) {
        return;
    }
    if let Some(image) = w.map.as_ref().and_then(|map| image(map, w.look)) {
        w.texture = Some((w.look, Picture::new(image.clone())));
        old.extend(state.spectrogram.replace(image));
    }
}

/// Changes how the picture is drawn.
fn set(shell: &mut Shell, change: impl FnOnce(&mut Drawn)) {
    if let Some(w) = shell.session.ui.lookout.window.as_mut() {
        change(&mut w.look);
    }
}

fn choices(look: &Look, drawn: Drawn) -> Div {
    let axis = |id: &'static str, text: &str, log: bool| {
        radio(look, id, say(text), drawn.log == log, move |shell| {
            set(shell, |l| l.log = log);
        })
    };
    let colours = pop_up(
        look,
        "spectrogram-colours",
        "Colours",
        Colors::ALL.iter().map(|c| c.name().to_string()).collect(),
        Colors::ALL
            .iter()
            .position(|&c| c == drawn.colors)
            .unwrap_or(0),
        90.0,
        |shell, i| {
            if let Some(&colors) = Colors::ALL.get(i) {
                set(shell, |l| l.colors = colors);
            }
        },
    );
    let range = slider(
        look,
        "spectrogram-range",
        "Range",
        (drawn.range_db, 20.0, 120.0),
        format!("{:.0} dB", drawn.range_db),
        |shell, value, window, cx| {
            set(shell, |l| l.range_db = value.round());
            shell.make_pictures(window, cx);
        },
    );
    line()
        .h(dp(HEAD))
        .px(dp(12.0))
        .child(say("Frequency axis"))
        .child(axis("spectrogram-log", "Logarithmic", true))
        .child(axis("spectrogram-linear", "Linear", false))
        .child(say("Colours"))
        .child(colours)
        .child(say("Range"))
        .child(range)
}

pub(super) fn content(look: &Look, (width, height): (f32, f32)) -> Div {
    let Some(w) = look.view().lookout.window.as_ref() else {
        return div();
    };
    let (w_px, h_px) = (width.max(200.0), (height - HEAD).max(160.0));
    let drawn = w.look;
    let picture = w
        .texture
        .as_ref()
        .and_then(|(_, p)| p.get::<Arc<RenderImage>>())
        .cloned();
    let scale = w.map.as_ref().map(|map| axis(map, drawn.log));
    let secs = w.secs.max(0.001);
    let text = w
        .error
        .clone()
        .unwrap_or_else(|| say("Analysing…").to_string());
    let ink = look.theme.text_dim;
    let plot = Area::new(42.0, 2.0, w_px - 46.0, h_px - 22.0);
    let surface = canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
            let mut c = Canvas::new(window, cx, bounds.origin);
            c.round(plot, 2.0, BLACK);
            let (Some(image), Some((low, high))) = (picture.as_ref(), scale) else {
                let x = plot.x + (plot.w - c.width_of(&text, 14.0)) / 2.0;
                c.text(x, plot.y + plot.h / 2.0, 14.0, hex(0xd0d0d0), &text);
                return;
            };
            let at = c.bounds(plot);
            // A picture that cannot be drawn is only left out.
            let _ = c
                .window
                .paint_image(at, at, Corners::default(), image.clone(), 0, false);
            c.layer(|c| {
                let grid = alpha(WHITE, 24.0 / 255.0);
                for hz in freq_ticks(low, high, drawn.log) {
                    let y = plot.bottom() - freq_place(hz, low, high, drawn.log) * plot.h;
                    c.rect(Area::new(plot.x, y, plot.w, 1.0), grid);
                    c.text_right(plot.x - 4.0, y, 10.0, ink, &hz_label(hz));
                }
                for t in time_ticks(secs) {
                    let x = plot.x + (t / secs) as f32 * plot.w;
                    c.rect(Area::new(x, plot.y, 1.0, plot.h), grid);
                    let label = format!("{t} s");
                    let half = c.width_of(&label, 10.0) / 2.0;
                    c.text(x - half, plot.bottom() + 10.0, 10.0, ink, &label);
                }
            });
        },
    )
    .size_full();
    div().flex().flex_col().child(choices(look, drawn)).child(
        div()
            .debug_selector(|| format!("{}-plot", Tool::Spectrogram.id()))
            .w(dp(w_px))
            .h(dp(h_px))
            .child(surface),
    )
}

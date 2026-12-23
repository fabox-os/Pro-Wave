//! The interface of [`prowave_studio::instruments::waveform`].
pub(crate) use prowave_studio::instruments::waveform::*;

use egui::{pos2, vec2, Color32, Rect, Response, Sense, Stroke, Ui};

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

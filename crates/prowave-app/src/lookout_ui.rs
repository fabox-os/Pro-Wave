//! The interface of [`prowave_studio::lookout_ui`].
pub(crate) use prowave_studio::lookout_ui::*;

use crate::i18n::tr;
use crate::picture::Picture;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Stroke};
use prowave_engine::LookoutMap;

/// The map as an egui picture.
fn picture(map: &LookoutMap, look: Look, rows: usize) -> egui::ColorImage {
    let (width, pixels) = pixels(map, look, rows);
    let pixels = pixels
        .into_iter()
        .map(|[r, g, b]| Color32::from_rgb(r, g, b))
        .collect();
    egui::ColorImage::new([width, rows], pixels)
}

/// Once per frame: collects the measurement and draws the window.
pub fn show(ctx: &egui::Context, s: &mut crate::UiState) {
    let Some(mut w) = s.lookout.window.take() else {
        return;
    };
    if collect(&mut w) {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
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
                    let v = freq_place(hz, low, high, w.look.log);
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
                for t in time_ticks(secs) {
                    let x = plot.left() + (t / secs) as f32 * plot.width();
                    g.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], grid);
                    g.text(
                        pos2(x, plot.bottom() + 3.0),
                        Align2::CENTER_TOP,
                        format!("{t} s"),
                        font.clone(),
                        ink,
                    );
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

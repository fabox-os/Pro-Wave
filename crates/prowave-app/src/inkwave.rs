//! The interface of [`prowave_studio::inkwave`].
pub(crate) use prowave_studio::inkwave::*;

use crate::egui_edge::ContextWaker;
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::picture::Picture;
use prowave_engine::{Canvas, InkSettings, PitchScale};

/// Asks for a picture and opens the options dialog for it.
fn pick(s: &mut crate::UiState) {
    let Some(path) = rfd::FileDialog::new()
        .add_filter(tr("Image"), &EXTENSIONS)
        .set_title(tr("Paint Image to Audio"))
        .pick_file()
    else {
        return;
    };
    picked(s, &path);
}

/// A grey picture of `pic` for the dialog, at most `side` pixels on a side.
fn preview_image(pic: &Canvas, side: usize) -> egui::ColorImage {
    let (size, grey) = preview_grey(pic, side);
    egui::ColorImage::from_gray(size, &grey)
}

/// The options: length, frequency range and scale, brightness curve, invert, level, rounds.
fn options(ui: &mut egui::Ui, st: &mut InkSettings) {
    let span = |figure: Figure| {
        let (min, max) = figure.range(st);
        min..=max
    };
    let (seconds, low, high) = (span(Figure::Seconds), span(Figure::Low), span(Figure::High));
    egui::Grid::new("inkwave-options")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(tr("Length"));
            ui.add(
                egui::DragValue::new(&mut st.seconds)
                    .range(seconds)
                    .speed(0.1)
                    .suffix(" s"),
            );
            ui.end_row();
            ui.label(tr("Lowest frequency"));
            ui.add(
                egui::DragValue::new(&mut st.low_hz)
                    .range(low)
                    .speed(1.0)
                    .suffix(" Hz"),
            );
            ui.end_row();
            ui.label(tr("Highest frequency"));
            ui.add(
                egui::DragValue::new(&mut st.high_hz)
                    .range(high)
                    .speed(10.0)
                    .suffix(" Hz"),
            );
            ui.end_row();
            ui.label(tr("Frequency scale"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut st.scale, PitchScale::Log, tr("Logarithmic"));
                ui.radio_value(&mut st.scale, PitchScale::Linear, tr("Linear"));
            });
            ui.end_row();
            ui.label(tr("Brightness curve (gamma)"));
            ui.add(egui::Slider::new(&mut st.gamma, 0.2..=3.0));
            ui.end_row();
            ui.label(tr("Dynamic range"));
            ui.add(egui::Slider::new(&mut st.range_db, 20.0..=100.0).suffix(" dB"));
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut st.invert, tr("Invert (dark is loud)"));
            ui.end_row();
            ui.label(tr("Output level"));
            ui.add(egui::Slider::new(&mut st.level_db, -24.0..=0.0).suffix(" dBFS"));
            ui.end_row();
            ui.label(tr("Phase rounds (cleaner picture, slower)"));
            ui.add(egui::Slider::new(&mut st.iterations, 0..=100));
            ui.end_row();
        });
    keep_band(st);
}

/// Once per frame: asks for a picture when the entry was chosen, draws the dialog, and adds
/// finished paintings as tracks.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut crate::UiState) {
    if std::mem::take(&mut s.inkwave.pick) {
        pick(s);
    }
    if let Some(mut d) = s.inkwave.dialog.take() {
        let (mut keep, mut cancel, mut go) = (true, false, false);
        let preview = d
            .preview
            .get_or_insert_with(|| {
                Picture::new(ctx.load_texture(
                    "inkwave-preview",
                    preview_image(&d.picture, PREVIEW as usize * 2),
                    egui::TextureOptions::LINEAR,
                ))
            })
            .get::<egui::TextureHandle>()
            .cloned();
        egui::Window::new(tr("Paint Image to Audio"))
            .collapsible(false)
            .resizable(false)
            .open(&mut keep)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(preview) = &preview {
                        let size = preview.size_vec2();
                        let fit = (PREVIEW / size.x.max(size.y).max(1.0)).min(1.0);
                        ui.add(egui::Image::new(preview).fit_to_exact_size(size * fit));
                    }
                    ui.vertical(|ui| {
                        ui.strong(&d.name);
                        ui.label(trf("{} × {} pixels", &[&d.size.0, &d.size.1]));
                        ui.add_space(6.0);
                        options(ui, &mut d.settings);
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    cancel = ui.button(tr("Cancel")).clicked();
                    if ui.button(tr("Paint")).clicked() {
                        go = true;
                    }
                });
            });
        if go {
            start(s, &d);
        } else if keep && !cancel {
            s.inkwave.dialog = Some(d);
        }
    }
    poll(&ctx.waker(), p, s);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_fits_inside_its_square() {
        let pic = Canvas {
            width: 1000,
            height: 250,
            luma: vec![0.5; 250_000],
        };
        let img = preview_image(&pic, 200);
        assert_eq!(img.size, [200, 50]);
        assert!(img.pixels.iter().all(|c| c.r() == 128));
    }
}

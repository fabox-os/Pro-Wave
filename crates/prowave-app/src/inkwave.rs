//! The interface of [`prowave_studio::inkwave`].
pub(crate) use prowave_studio::inkwave::*;

use crate::egui_edge::ContextWaker;
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::picture::Picture;
use crate::waker::Waker;
use prowave_engine::{Canvas, InkSettings, PitchScale, MAX_INK_SECONDS};
use std::path::PathBuf;
use std::sync::atomic::AtomicU32;
use std::sync::mpsc::{channel, TryRecvError};
use std::sync::Arc;

/// The side of the preview in the dialog, in points.
const PREVIEW: f32 = 220.0;
/// The picture file types offered.
pub const EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];

/// Where the painting of picture `name` is saved.
fn out_path(name: &str) -> PathBuf {
    let stamp = web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    crate::recent_files::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("inkwave")
        .join(format!("{safe}-{stamp}.wav"))
}

/// Asks for a picture and opens the options dialog for it.
fn pick(s: &mut crate::UiState) {
    let Some(path) = rfd::FileDialog::new()
        .add_filter(tr("Image"), &EXTENSIONS)
        .set_title(tr("Paint Image to Audio"))
        .pick_file()
    else {
        return;
    };
    match load_picture(&path) {
        Ok((picture, size)) => {
            let name = path
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("Image")
                .to_string();
            let settings = InkSettings {
                seconds: default_seconds(picture.width, picture.height),
                ..InkSettings::default()
            };
            s.inkwave.dialog = Some(Dialog {
                name,
                picture: Arc::new(picture),
                size,
                preview: None,
                settings,
            });
        }
        Err(e) => s.status = Some(trf("cannot read the image {}: {}", &[&path.display(), &e])),
    }
}

/// Starts painting the dialog's picture on a worker thread.
fn start(s: &mut crate::UiState, d: &Dialog) {
    let progress = Arc::new(AtomicU32::new(0));
    let (tx, result) = channel();
    let (picture, settings, path) = (d.picture.clone(), d.settings, out_path(&d.name));
    let job_progress = progress.clone();
    let spawned = std::thread::Builder::new()
        .name("prowave-ink".into())
        .spawn(move || {
            let done = render(&picture, &settings, &path, &job_progress).map(|()| path);
            let _ = tx.send(done);
        });
    match spawned {
        Ok(_) => s.inkwave.jobs.push(Job {
            name: d.name.clone(),
            progress,
            result,
        }),
        Err(e) => s.status = Some(trf("Paint Image to Audio failed: {}", &[&e])),
    }
}

/// A grey picture of `pic` for the dialog, at most `side` pixels on a side.
fn preview_image(pic: &Canvas, side: usize) -> egui::ColorImage {
    let scale = (side as f32 / pic.width.max(pic.height).max(1) as f32).min(1.0);
    let w = ((pic.width as f32 * scale).round() as usize).max(1);
    let h = ((pic.height as f32 * scale).round() as usize).max(1);
    let mut grey = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let sx = (x * pic.width / w).min(pic.width.saturating_sub(1));
            let sy = (y * pic.height / h).min(pic.height.saturating_sub(1));
            let l = pic.luma.get(sy * pic.width + sx).copied().unwrap_or(0.0);
            grey.push((l.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    egui::ColorImage::from_gray([w, h], &grey)
}

/// The options: length, frequency range and scale, brightness curve, invert, level, rounds.
fn options(ui: &mut egui::Ui, st: &mut InkSettings) {
    egui::Grid::new("inkwave-options")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(tr("Length"));
            ui.add(
                egui::DragValue::new(&mut st.seconds)
                    .range(0.25..=MAX_INK_SECONDS)
                    .speed(0.1)
                    .suffix(" s"),
            );
            ui.end_row();
            let nyquist = st.sample_rate as f32 / 2.0;
            ui.label(tr("Lowest frequency"));
            ui.add(
                egui::DragValue::new(&mut st.low_hz)
                    .range(1.0..=nyquist * 0.5)
                    .speed(1.0)
                    .suffix(" Hz"),
            );
            ui.end_row();
            ui.label(tr("Highest frequency"));
            ui.add(
                egui::DragValue::new(&mut st.high_hz)
                    .range(100.0..=nyquist * 0.995)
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
    if st.low_hz >= st.high_hz * 0.9 {
        st.low_hz = st.high_hz * 0.5;
    }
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

/// Finished paintings become audio tracks at the playhead.
fn poll(waker: &Waker, p: &mut Project, s: &mut crate::UiState) {
    if s.inkwave.jobs.is_empty() {
        return;
    }
    waker.wake_after(std::time::Duration::from_millis(100));
    let mut i = 0;
    while i < s.inkwave.jobs.len() {
        let done = match s.inkwave.jobs[i].result.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => {
                i += 1;
                continue;
            }
            Err(TryRecvError::Disconnected) => Err("the painting stopped".into()),
        };
        let job = s.inkwave.jobs.remove(i);
        let added = done.and_then(|path| {
            crate::import::import_audio(p, &path, waker).map_err(|e| e.to_string())
        });
        match added {
            Ok(()) => {
                let t = p.tracks.len() - 1;
                if let Some(track) = p.tracks.get_mut(t) {
                    track.name = job.name.clone();
                    if let Some(r) = track.regions.first_mut() {
                        r.name = job.name.clone();
                    }
                }
                s.status = Some(trf("painted {} into a new audio track", &[&job.name]));
                crate::lookout_ui::open(p, s, t, 0);
            }
            Err(e) => s.status = Some(trf("Paint Image to Audio failed: {}", &[&e])),
        }
    }
    if let Some(progress) = s.inkwave.progress() {
        s.status = Some(progress);
    }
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

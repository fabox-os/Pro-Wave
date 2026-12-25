//! The interface of [`prowave_studio::capstone_ui`].
pub(crate) use prowave_studio::capstone_ui::*;

use crate::i18n::tr;
use crate::{egui_edge::ContextWaker, model::Project};
use egui::{pos2, vec2, Align2, Color32, RichText, Sense, Stroke};
use prowave_engine::capstone::Matched;
#[cfg(test)]
use prowave_engine::capstone::{self as cap, Ceiling, Depth, Stereo};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

/// Takes in what the threads have finished, and opens the file panels asked for. Call once a
/// frame, with the project (a saved result may go on a new track).
pub fn frame(c: &mut Capstone, p: &mut Project, ctx: &egui::Context) {
    if poll(c, p, &ctx.waker()) {
        ctx.request_repaint();
    }
    if !c.open {
        return;
    }
    show(ctx, c);
    // The panels block until closed, so they open after the window is drawn.
    let Some(pick) = c.pick.take() else {
        return;
    };
    let path = match pick {
        Pick::Target => audio_dialog(tr("Choose the target")),
        Pick::Reference => audio_dialog(tr("Choose the reference")),
        Pick::Save { .. } => rfd::FileDialog::new()
            .add_filter("WAV", &["wav"])
            .set_file_name(suggested_name(c))
            .save_file(),
    };
    if let Some(path) = path {
        picked(c, pick, path);
    }
}

fn audio_dialog(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter(tr("Audio Files"), &AUDIO)
        .pick_file()
}

fn show(ctx: &egui::Context, c: &mut Capstone) {
    let mut open = true;
    egui::Window::new(tr("Capstone"))
        .open(&mut open)
        .default_width(520.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(tr(
                    "Masters a song so its loudness, frequency balance, peak level and stereo width follow a reference track.",
                ))
                .weak(),
            );
            ui.add_space(6.0);
            egui::Grid::new("capstone_files")
                .num_columns(3)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    file_row(ui, tr("Target"), c.target.as_deref(), !c.busy(), || {
                        c.pick = Some(Pick::Target);
                    });
                    file_row(
                        ui,
                        tr("Reference"),
                        c.reference.as_deref(),
                        !c.busy(),
                        || c.pick = Some(Pick::Reference),
                    );
                });
            ui.add_space(6.0);
            finish_section(ui, c);
            ui.add_space(6.0);
            let ready = c.target.is_some() && c.reference.is_some() && !c.busy();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(ready, egui::Button::new(tr("Match")))
                    .clicked()
                {
                    if let (Some(t), Some(r)) = (c.target.clone(), c.reference.clone()) {
                        start_match(c, t, r);
                    }
                }
                if let Some(job) = &c.job {
                    let words = stage_name(job.stage());
                    ui.add(
                        egui::ProgressBar::new(job.fraction())
                            .text(words)
                            .desired_width(240.0),
                    );
                    if ui.button(tr("Cancel")).clicked() {
                        job.cancel.store(true, Ordering::Relaxed);
                    }
                }
            });
            if let Some(e) = &c.error {
                ui.colored_label(Color32::from_rgb(0xd0, 0x50, 0x40), e);
            }
            if c.done.is_some() {
                ui.separator();
                results(ui, c);
            }
            if let Some(n) = &c.note {
                ui.label(n);
            }
        });
    if !open {
        c.open = false;
    }
}

fn file_row(
    ui: &mut egui::Ui,
    label: &str,
    file: Option<&Path>,
    enabled: bool,
    mut pick: impl FnMut(),
) {
    ui.label(RichText::new(label).strong());
    match file {
        Some(f) => ui.label(file_name(f)),
        None => ui.label(RichText::new(tr("None")).weak()),
    };
    if ui
        .add_enabled(enabled, egui::Button::new(tr("Choose…")))
        .clicked()
    {
        pick();
    }
    ui.end_row();
}

fn finish_section(ui: &mut egui::Ui, c: &mut Capstone) {
    let before = c.settings;
    ui.horizontal(|ui| {
        ui.checkbox(&mut c.settings.limiter, tr("Limiter"));
        ui.add_enabled_ui(!c.settings.limiter, |ui| {
            ui.checkbox(&mut c.settings.normalize, tr("Normalize"));
        });
    });
    ui.horizontal(|ui| {
        ui.label(tr("Peak ceiling"));
        let shown = ceiling_name(CEILINGS[c.settings.ceiling.min(CEILINGS.len() - 1)]);
        egui::ComboBox::from_id_salt("capstone_ceiling")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (i, ceiling) in CEILINGS.iter().enumerate() {
                    ui.selectable_value(&mut c.settings.ceiling, i, ceiling_name(*ceiling));
                }
            });
        ui.label(tr("File"));
        egui::ComboBox::from_id_salt("capstone_depth")
            .selected_text(depth_name(c.settings.depth))
            .show_ui(ui, |ui| {
                for i in 0..DEPTHS.len() {
                    ui.selectable_value(&mut c.settings.depth, i, depth_name(i));
                }
            });
    });
    refinish(c, before);
}

fn results(ui: &mut egui::Ui, c: &mut Capstone) {
    let Some(done) = c.done.as_ref() else {
        return;
    };
    egui::Grid::new("capstone_readings")
        .num_columns(2)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            for (name, value) in readings(done) {
                ui.label(name);
                ui.monospace(value);
                ui.end_row();
            }
        });
    ui.add_space(4.0);
    ui.label(RichText::new(tr("Matching EQ")).strong());
    curve(ui, &done.matched);
    let busy = c.busy();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!busy, egui::Button::new(tr("Save…")))
            .clicked()
        {
            c.pick = Some(Pick::Save { add: false });
        }
        if ui
            .add_enabled(!busy, egui::Button::new(tr("Add to Project…")))
            .clicked()
        {
            c.pick = Some(Pick::Save { add: true });
        }
    });
}

/// The EQ the match made, mid in one colour and side in another, on a log frequency axis.
fn curve(ui: &mut egui::Ui, m: &Matched) {
    let (resp, painter) =
        ui.allocate_painter(vec2(ui.available_width().max(200.0), 120.0), Sense::hover());
    let r = resp.rect;
    let visuals = ui.visuals();
    painter.rect_filled(r, 3.0, visuals.extreme_bg_color);
    let zero = r.center().y;
    painter.line_segment(
        [pos2(r.left(), zero), pos2(r.right(), zero)],
        Stroke::new(1.0, visuals.weak_text_color()),
    );
    let x_of = |t: f32| r.left() + t * r.width();
    let y_of = |db: f64| {
        zero - (db.clamp(-CURVE_DB, CURVE_DB) / CURVE_DB) as f32 * (r.height() / 2.0 - 4.0)
    };
    for (eq, colour) in [
        (&m.mid, Color32::from_rgb(0x4f, 0xa3, 0xff)),
        (&m.side, Color32::from_rgb(0xff, 0xa0, 0x40)),
    ] {
        let points: Vec<_> = eq_points(&eq.smoothed)
            .into_iter()
            .map(|(t, db)| pos2(x_of(t), y_of(db)))
            .collect();
        if points.len() > 1 {
            painter.add(egui::Shape::line(points, Stroke::new(1.5, colour)));
        }
    }
    painter.text(
        pos2(r.left() + 4.0, r.top() + 2.0),
        Align2::LEFT_TOP,
        format!("+{CURVE_DB:.0} dB"),
        egui::FontId::monospace(10.0),
        visuals.weak_text_color(),
    );
    painter.text(
        pos2(r.right() - 4.0, r.top() + 2.0),
        Align2::RIGHT_TOP,
        format!("{}  {}", tr("Mid"), tr("Side")),
        egui::FontId::proportional(11.0),
        visuals.weak_text_color(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ceilings_and_depths_are_what_the_engine_takes() {
        let mut s = Settings::default();
        assert_eq!(s.finish().ceiling, Ceiling::SamplePeak);
        s.ceiling = 3;
        assert_eq!(s.finish().ceiling, Ceiling::TruePeak(-0.5));
        // An index past the end is the last one, not a panic.
        s.ceiling = 99;
        assert_eq!(s.finish().ceiling, Ceiling::TruePeak(-1.0));
    }

    #[test]
    fn readings_without_a_value_show_a_dash() {
        assert_eq!(db_text(None, "LUFS"), "–");
        assert_eq!(db_text(Some(f64::NEG_INFINITY), "LUFS"), "–");
        assert_eq!(db_text(Some(-9.04), "LUFS"), "-9.0 LUFS");
    }

    #[test]
    fn a_job_reports_progress_and_cancels() {
        let job = spawn_job(
            "capstone-test",
            |set, _| {
                set(0.5);
                Err("cancelled".to_string())
            },
            Stage::Reading,
        )
        .unwrap();
        assert!(job.rx.recv().is_ok());
        assert_eq!(job.fraction(), 0.5);
        job.cancel.store(true, Ordering::Relaxed);
    }

    /// Noise of `seconds` at 44.1 kHz whose level is `gain`, brighter when `bright`.
    fn noise(seconds: usize, gain: f64, bright: bool) -> Stereo {
        let mut x = 12345u64;
        let mut lp = 0.0;
        let mut out = Vec::with_capacity(seconds * 44_100);
        for _ in 0..seconds * 44_100 {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let white = ((x >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0;
            lp += 0.2 * (white - lp);
            out.push(gain * if bright { white } else { lp * 2.0 });
        }
        Stereo {
            l: out.clone(),
            r: out,
        }
    }

    #[test]
    fn a_match_runs_to_the_end_and_can_be_saved_onto_a_track() {
        let dir = tempfile::tempdir().unwrap();
        let (target, reference) = (dir.path().join("t.wav"), dir.path().join("r.wav"));
        cap::write_wav(&target, &noise(10, 0.05, false), 44_100, Depth::Float32).unwrap();
        cap::write_wav(&reference, &noise(10, 0.3, true), 44_100, Depth::Float32).unwrap();
        let ctx = egui::Context::default();
        let mut p = Project::demo();
        let tracks = p.tracks.len();
        let mut c = Capstone::default();
        start_match(&mut c, target, reference);
        let begun = std::time::Instant::now();
        while c.done.is_none() && c.error.is_none() {
            assert!(begun.elapsed().as_secs() < 120, "the match did not end");
            frame(&mut c, &mut p, &ctx);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(c.error, None);
        let done = c.done.as_ref().unwrap();
        // The quiet, dull target is brought up to the loud, bright reference.
        let (before, after, goal) = (
            done.target_lufs.unwrap(),
            done.finished.lufs.unwrap(),
            done.reference_lufs.unwrap(),
        );
        assert!(after > before + 6.0, "{before} -> {after}");
        // It lands much nearer the reference than it started (the limiter and the matching
        // EQ keep it from being exact on noise).
        assert!(
            (after - goal).abs() < (before - goal).abs() / 2.0,
            "{after} vs {goal}"
        );
        assert!(done.finished.true_peak_db < 0.5);
        // The window draws with the result in it (the readings and the curve).
        c.open = true;
        let mut h = crate::ui_test::Harness::new(900.0, 700.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut c));
        }
        c.open = false;
        // Saving it onto a track writes the file and adds the track.
        let out = dir.path().join("out.wav");
        start_save(&mut c, out.clone(), true);
        while c.saving.is_some() {
            frame(&mut c, &mut p, &ctx);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(out.exists(), "{:?}", c.note);
        assert_eq!(p.tracks.len(), tracks + 1);
    }

    #[test]
    fn a_target_that_is_too_short_is_refused_in_words() {
        let dir = tempfile::tempdir().unwrap();
        let (target, reference) = (dir.path().join("t.wav"), dir.path().join("r.wav"));
        let mut blip = noise(1, 0.1, true);
        blip.l.truncate(1000);
        blip.r.truncate(1000);
        cap::write_wav(&target, &blip, 44_100, Depth::Pcm16).unwrap();
        cap::write_wav(&reference, &noise(10, 0.3, true), 44_100, Depth::Pcm16).unwrap();
        let ctx = egui::Context::default();
        let mut p = Project::demo();
        let mut c = Capstone::default();
        start_match(&mut c, target, reference);
        while c.job.is_some() {
            frame(&mut c, &mut p, &ctx);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(c.error.as_deref(), Some("The target is too short"));
        assert!(c.done.is_none());
    }
}

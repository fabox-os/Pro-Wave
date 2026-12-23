//! The interface of [`prowave_studio::export_job`].
pub(crate) use prowave_studio::export_job::*;

use crate::i18n::tr;
use std::sync::atomic::Ordering;

/// Draws the progress window; Cancel asks the thread to stop.
pub(crate) fn window(job: &ExportJob, ctx: &egui::Context, title: &str) {
    let done = job.progress.rendered.load(Ordering::Relaxed);
    let share = (done as f64 / job.total as f64).clamp(0.0, 1.0) as f32;
    egui::Modal::new(egui::Id::unique("export-job")).show(ctx, |ui| {
        ui.set_width(320.0);
        ui.heading(title);
        ui.add(egui::ProgressBar::new(share).show_percentage());
        ui.add_space(8.0);
        if ui.button(tr("Cancel")).clicked() {
            job.progress.cancel.store(true, Ordering::Release);
        }
    });
    ctx.request_repaint_after(std::time::Duration::from_millis(50));
}

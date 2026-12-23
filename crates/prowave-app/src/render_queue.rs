//! The interface of [`prowave_studio::render_queue`].
pub(crate) use prowave_studio::render_queue::*;

use crate::i18n::{tr, trf};

/// The progress window. Returns true when the person cancels (drop the queue then: that
/// stops the render).
pub(crate) fn window(queue: &RenderQueue, ctx: &egui::Context, title: &str) -> bool {
    let mut cancel = false;
    let modal = egui::Modal::new(egui::Id::unique("render-queue")).show(ctx, |ui| {
        ui.set_width(320.0);
        ui.heading(title);
        let file = (queue.done.len() + 1).min(queue.total);
        ui.label(trf("File {} of {}", &[&file, &queue.total]));
        ui.add(egui::ProgressBar::new(queue.progress()).show_percentage());
        ui.add_space(8.0);
        cancel = ui.button(tr("Cancel")).clicked();
    });
    ctx.request_repaint_after(std::time::Duration::from_millis(50));
    cancel || modal.should_close()
}

/// Runs a queue to its end (tests).
#[cfg(test)]
pub(crate) fn run(mut queue: RenderQueue) -> End {
    loop {
        if let Some(end) = queue.poll() {
            return end;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

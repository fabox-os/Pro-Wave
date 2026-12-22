//! A long export on its own thread, with a progress window and Cancel: what Export > Project as
//! ADM BWF and as AAF File run on.
use crate::i18n::tr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

/// What the thread shares with the window.
#[derive(Default)]
pub(crate) struct Progress {
    /// Frames rendered so far.
    pub rendered: AtomicU64,
    pub cancel: AtomicBool,
}

/// `Ok(None)`: cancelled; `Ok(Some(message))`: done, with what to say.
pub(crate) type Outcome = Result<Option<String>, String>;

pub(crate) struct ExportJob {
    handle: Option<JoinHandle<Outcome>>,
    progress: Arc<Progress>,
    /// The frames to render, for the bar.
    total: u64,
}

impl ExportJob {
    pub(crate) fn spawn(
        total: u64,
        work: impl FnOnce(&Progress) -> Outcome + Send + 'static,
    ) -> Result<Self, String> {
        let progress = Arc::new(Progress::default());
        let shared = Arc::clone(&progress);
        let handle = std::thread::Builder::new()
            .name("prowave-export".into())
            .spawn(move || work(&shared))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            handle: Some(handle),
            progress,
            total: total.max(1),
        })
    }

    /// `Some` once the thread has ended.
    pub(crate) fn poll(&mut self) -> Option<Outcome> {
        if self.handle.as_ref().is_some_and(|h| !h.is_finished()) {
            return None;
        }
        Some(match self.handle.take().map(JoinHandle::join) {
            Some(Ok(outcome)) => outcome,
            _ => Err(tr("the export stopped unexpectedly").to_string()),
        })
    }

    /// Draws the progress window; Cancel asks the thread to stop.
    pub(crate) fn window(&self, ctx: &egui::Context, title: &str) {
        let done = self.progress.rendered.load(Ordering::Relaxed);
        let share = (done as f64 / self.total as f64).clamp(0.0, 1.0) as f32;
        egui::Modal::new(egui::Id::unique("export-job")).show(ctx, |ui| {
            ui.set_width(320.0);
            ui.heading(title);
            ui.add(egui::ProgressBar::new(share).show_percentage());
            ui.add_space(8.0);
            if ui.button(tr("Cancel")).clicked() {
                self.progress.cancel.store(true, Ordering::Release);
            }
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }

    /// Waits for the end (tests).
    #[cfg(test)]
    pub(crate) fn wait(mut self) -> Outcome {
        loop {
            if let Some(outcome) = self.poll() {
                return outcome;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

impl Drop for ExportJob {
    fn drop(&mut self) {
        self.progress.cancel.store(true, Ordering::Release);
    }
}

//! A long export on its own thread, with a progress window and Cancel: what Export > Project as
//! ADM BWF and as AAF File run on.
use crate::i18n::tr;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread::JoinHandle;

/// What the thread shares with the window.
#[derive(Default)]
pub struct Progress {
    /// Frames rendered so far.
    pub rendered: AtomicU64,
    pub cancel: AtomicBool,
}

/// `Ok(None)`: cancelled; `Ok(Some(message))`: done, with what to say.
pub type Outcome = Result<Option<String>, String>;

pub struct ExportJob {
    handle: Option<JoinHandle<Outcome>>,
    pub progress: Arc<Progress>,
    /// The frames to render, for the bar.
    pub total: u64,
}

impl ExportJob {
    pub fn spawn(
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
    pub fn poll(&mut self) -> Option<Outcome> {
        if self.handle.as_ref().is_some_and(|h| !h.is_finished()) {
            return None;
        }
        Some(match self.handle.take().map(JoinHandle::join) {
            Some(Ok(outcome)) => outcome,
            _ => Err(tr("the export stopped unexpectedly").to_string()),
        })
    }

    /// Waits for the end (tests).
    #[cfg(any(test, feature = "test-support"))]
    pub fn wait(mut self) -> Outcome {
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

//! Asks the interface for a new frame without knowing which toolkit draws it.
use std::sync::Arc;
use std::time::Duration;

/// Given to background work, so that the interface comes back to take its result.
/// The default one wakes nothing.
#[derive(Clone, Default)]
pub struct Waker(Option<Arc<dyn Fn(Duration) + Send + Sync>>);

impl Waker {
    /// `wake_after` asks for a frame no later than the delay it gets, from any thread.
    pub fn new(wake_after: impl Fn(Duration) + Send + Sync + 'static) -> Self {
        Self(Some(Arc::new(wake_after)))
    }

    pub fn wake(&self) {
        self.wake_after(Duration::ZERO);
    }

    pub fn wake_after(&self, delay: Duration) {
        if let Some(wake_after) = &self.0 {
            wake_after(delay);
        }
    }
}

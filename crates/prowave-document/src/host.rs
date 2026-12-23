//! What the desktop has and a browser has not: threads, a temporary folder and a process id.
//!
//! On the desktop `Builder` and `spawn` are `std::thread`'s own. A browser has no threads
//! here, so there a job runs at once on the caller: only give it work that does not wait for
//! the caller (its channel must be unbounded).

#[cfg(not(target_arch = "wasm32"))]
pub use std::thread::{spawn, Builder};

#[cfg(target_arch = "wasm32")]
pub use inline::{spawn, Builder};

/// The folder for temporary files. In a browser it is a name in memory (the standard library's
/// call panics there).
pub fn temp_dir() -> std::path::PathBuf {
    #[cfg(not(target_arch = "wasm32"))]
    return std::env::temp_dir();
    #[cfg(target_arch = "wasm32")]
    return "/web/tmp".into();
}

/// The process id, or 0 in a browser (the standard library's call panics there).
pub fn process_id() -> u32 {
    #[cfg(not(target_arch = "wasm32"))]
    return std::process::id();
    #[cfg(target_arch = "wasm32")]
    return 0;
}

#[cfg(target_arch = "wasm32")]
static SKIP_OVERVIEWS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The audio worklet's instance of the browser build draws nothing: it says so here.
#[cfg(target_arch = "wasm32")]
pub fn skip_overviews() {
    SKIP_OVERVIEWS.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// A waveform overview for drawing, skipped where nothing is drawn.
pub fn overview(job: impl FnOnce() + Send + 'static) {
    #[cfg(target_arch = "wasm32")]
    if SKIP_OVERVIEWS.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    spawn(job);
}

#[cfg(any(target_arch = "wasm32", test))]
mod inline {
    /// `std::thread::spawn`, run at once.
    pub fn spawn<T>(job: impl FnOnce() -> T) {
        job();
    }

    /// `std::thread::Builder`, run at once.
    pub struct Builder;

    impl Builder {
        pub fn new() -> Self {
            Self
        }

        pub fn name(self, _name: String) -> Self {
            self
        }

        pub fn spawn<T>(self, job: impl FnOnce() -> T) -> std::io::Result<()> {
            job();
            Ok(())
        }
    }
}

/// A folder in memory that no other import or open uses.
pub fn fresh_folder(kind: &str) -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::path::Path::new("/web").join(kind).join(n.to_string())
}

#[cfg(test)]
mod tests {
    use super::inline::{spawn, Builder};

    #[test]
    fn an_inline_job_has_run_when_spawn_returns() {
        let (tx, rx) = std::sync::mpsc::channel();
        let sent = tx.clone();
        let started = Builder::new()
            .name("job".into())
            .spawn(move || sent.send(1));
        assert!(started.is_ok());
        spawn(move || tx.send(2));
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [1, 2]);
    }
}

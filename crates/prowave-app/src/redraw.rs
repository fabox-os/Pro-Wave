//! How often the window is redrawn while something moves (the playhead, the level meters).
//!
//! egui draws a frame only when asked to. `request_repaint()` asks for the next one at once, so
//! while a project played, every meter and the playhead made the window redraw as fast as the
//! screen refreshes (60 Hz and up), which on a small CPU, or on one with no graphics driver (the
//! interface then draws on the CPU), took most of a core. [`next_frame`] asks for the next frame
//! after a fixed gap instead; a moving meter or playhead looks the same at that rate. Pointer
//! and keyboard input still redraw immediately, so the interface stays as responsive as before.
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Redraw gap while something moves: about 30 frames per second.
const MOVING: Duration = Duration::from_millis(33);
/// The gap when the interface is drawn by the CPU (no graphics driver): about 15 frames per second.
const MOVING_SOFTWARE: Duration = Duration::from_millis(66);

static SOFTWARE: AtomicBool = AtomicBool::new(false);

/// Records whether the window is drawn by a software renderer. Called once, at start.
pub fn set_software(software: bool) {
    SOFTWARE.store(software, Ordering::Relaxed);
}

/// The gap between two frames while something moves.
pub fn moving_interval() -> Duration {
    if SOFTWARE.load(Ordering::Relaxed) {
        MOVING_SOFTWARE
    } else {
        MOVING
    }
}

/// Asks for the next frame of something that moves, after [`moving_interval`].
pub fn next_frame(ctx: &egui::Context) {
    ctx.request_repaint_after(moving_interval());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn software_rendering_redraws_less_often() {
        set_software(false);
        let normal = moving_interval();
        set_software(true);
        let software = moving_interval();
        set_software(false);
        assert!(normal >= Duration::from_millis(16), "capped below 60 Hz");
        assert!(software > normal);
    }
}

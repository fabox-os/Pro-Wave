//! What the tests of the plug-in windows do to open one and find it.

use gpui::{Entity, VisualTestContext};
use prowave_gpui::shell::Shell;

use crate::support::{change, read};

/// The strip and slot of the window in use.
// Each test binary uses its own part of these.
#[allow(dead_code)]
pub fn window_at(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<(usize, usize)> {
    read(shell, cx, |s| s.ui.mixer.fx_window)
}

/// The key of the window in use, which names its controls (`fx{key}-...`).
pub fn window_key(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> u32 {
    read(shell, cx, |s| {
        s.ui.mixer.plugin_windows.current().unwrap_or(0)
    })
}

/// Opens the window of slot `slot` of strip `strip`, as a click in the Mixer's slot does.
pub fn show(shell: &Entity<Shell>, cx: &mut VisualTestContext, strip: usize, slot: usize) -> u32 {
    change(shell, cx, |s| s.ui.mixer.fx_window = Some((strip, slot)));
    window_key(shell, cx)
}

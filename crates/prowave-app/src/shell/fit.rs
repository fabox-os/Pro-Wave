//! The interface's size: the one View > Bigger and Smaller Interface Size set, times what
//! makes a narrow window fit (`prowave_studio::ui_scale`). The program's window shrinks to
//! fit; tests and pictures are drawn at the size they are given.

use std::time::Instant;

use gpui::{Context, Task, Window};
use prowave_studio::ui_scale::{settling, zoom_for, SETTLE};
use prowave_ui_kit::set_ui_scale;

use super::Shell;

/// What the automatic fit remembers of the window.
#[derive(Default)]
pub(super) struct Fit {
    /// The window's width at the last look, 0 before the first.
    width: f32,
    /// When the width last changed, until the window has stopped changing.
    changed: Option<Instant>,
    /// The look waiting for the window to stop changing.
    wait: Option<Task<()>>,
}

impl Shell {
    /// Scales the interface down in a window too narrow for it, as the program does.
    pub fn fit_narrow_windows(mut self) -> Self {
        self.fit = Some(Fit::default());
        self
    }

    /// Follows the window's width, where the interface fits itself to it.
    pub(super) fn watch_width(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fit.is_none() {
            return;
        }
        let resized = cx.observe_window_bounds(window, |shell, window, cx| {
            shell.follow_scale(window, cx);
        });
        self._events.push(resized);
        self.follow_scale(window, cx);
    }

    /// Gives the windows the interface size. Only a change is applied: the window may have
    /// been given a scale of its own.
    pub(super) fn follow_scale(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A window of its own takes the main window's size, not one for its width.
        if self
            .window
            .is_some_and(|main| main != window.window_handle())
        {
            return;
        }
        let mut scale = self.session.ui.ui_scale;
        if let Some(fit) = &mut self.fit {
            // At 100 % a point is a pixel.
            let width = f32::from(window.viewport_size().width);
            let now = cx.background_executor().now();
            if fit.width > 0.0 && (width - fit.width).abs() > 0.5 {
                fit.changed = Some(now);
            }
            fit.width = width;
            let since = fit.changed.map(|at| now.saturating_duration_since(at));
            if let Some(since) = since.filter(|s| settling(s.as_secs_f64(), 0.0)) {
                // A maximize animation or a drag of the edge stays smooth.
                fit.wait = Some(cx.spawn_in(window, async move |shell, cx| {
                    let left = SETTLE.saturating_sub(since);
                    cx.background_executor().timer(left).await;
                    // The window may be gone.
                    let _ = shell.update_in(cx, |shell, window, cx| shell.follow_scale(window, cx));
                }));
                return;
            }
            fit.changed = None;
            scale = zoom_for(width, scale);
        }
        if scale == self.scale {
            return;
        }
        self.scale = scale;
        set_ui_scale(window, scale);
        let rem = window.rem_size();
        self.panels.update(cx, |panels, cx| panels.rescale(rem, cx));
        cx.notify();
    }
}

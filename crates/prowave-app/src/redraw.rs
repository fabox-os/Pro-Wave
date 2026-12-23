//! The interface of [`prowave_studio::redraw`].
pub(crate) use prowave_studio::redraw::*;

/// Asks for the next frame of something that moves, after [`moving_interval`].
pub fn next_frame(ctx: &egui::Context) {
    ctx.request_repaint_after(moving_interval());
}

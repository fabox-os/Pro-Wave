//! The interface of [`prowave_studio::ui_scale`].
pub(crate) use prowave_studio::ui_scale::*;

/// Sets egui's zoom for the current window size. Call once per frame.
pub fn apply(ctx: &egui::Context, size: f32) {
    // The window's width at 100 %, from the scale this frame was laid out with (the zoom just
    // set takes effect next frame, so `zoom_factor()` would not match the window's size yet).
    let (width, now) = ctx.input(|i| {
        let native = i
            .viewport()
            .native_pixels_per_point
            .unwrap_or(i.pixels_per_point);
        (
            i.content_rect().width() * i.pixels_per_point / native,
            i.time,
        )
    });
    let id = egui::Id::unique("ui_scale_window_width");
    let (last_width, changed_at) = ctx
        .data(|d| d.get_temp::<(f32, f64)>(id))
        .unwrap_or((width, f64::NEG_INFINITY));
    let changed_at = if (width - last_width).abs() > 0.5 {
        now
    } else {
        changed_at
    };
    ctx.data_mut(|d| d.insert_temp(id, (width, changed_at)));
    if settling(now, changed_at) {
        ctx.request_repaint_after(SETTLE);
        return;
    }
    let want = zoom_for(width, size);
    if (want - ctx.zoom_factor()).abs() > 0.001 {
        ctx.set_zoom_factor(want);
    }
}

/// The interface size saved by [`save`], or 100 %.
pub fn load() -> f32 {
    file()
        .and_then(|f| crate::settings_store::read(&f, 64).ok())
        .and_then(|t| t.trim().parse::<f32>().ok())
        .filter(|s| s.is_finite())
        .map_or(1.0, |s| s.clamp(MIN, MAX))
}

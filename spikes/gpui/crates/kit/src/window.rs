use gpui::{
    px, size, App, AppContext, Bounds, Context, Render, TaskExt, Window, WindowBounds,
    WindowOptions,
};
use gpui_platform::application;

/// Opens one window around the view built by `build` and runs the event loop.
pub fn run_window<V: Render + 'static>(
    width: f32,
    height: f32,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) {
    env_logger::init();
    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        cx.open_window(options, |window, cx| cx.new(|cx| build(window, cx)))
            .detach_and_log_err(cx);
        cx.activate(true);
    });
}

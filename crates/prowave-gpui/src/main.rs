use gpui::*;

struct Probe;

impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(0x3a3a3a))
            .text_color(white())
            .child("Pro Wave")
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    let platform = std::rc::Rc::new(gpui_platform_macos::MacPlatform::new(false));
    #[cfg(target_os = "windows")]
    let platform = std::rc::Rc::new(
        gpui_platform_windows::WindowsPlatform::new(false).expect("Windows platform"),
    );
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    let platform = gpui_platform_linux::current_platform(false);
    Application::with_platform(platform).run(|cx: &mut App| {
        cx.open_window(WindowOptions::default(), |_, cx| cx.new(|_| Probe))
            .detach();
    });
}

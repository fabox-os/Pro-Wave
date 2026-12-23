//! Opens the main window, whose controls work on the shell's own state for now.

use gpui::{px, size, App, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions};
use prowave_gpui::shell::{Pane, Shell};
use prowave_ui_kit::Assets;

fn platform() -> std::rc::Rc<dyn gpui::Platform> {
    #[cfg(target_os = "macos")]
    let platform = std::rc::Rc::new(gpui_platform_macos::MacPlatform::new(false));
    #[cfg(target_os = "windows")]
    let platform = std::rc::Rc::new(
        gpui_platform_windows::WindowsPlatform::new(false).expect("Windows platform"),
    );
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    let platform = gpui_platform_linux::current_platform(false);
    platform
}

/// The number after `--tracks`: demo tracks to add, to try the scrolling.
fn extra_tracks() -> usize {
    std::env::args()
        .skip_while(|a| a != "--tracks")
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

fn main() {
    // The language and the key commands the menus print.
    prowave_document::i18n::init();
    prowave_studio::keys::load_saved();
    let pane = if std::env::args().any(|a| a == "--editor") {
        Pane::Editor
    } else {
        Pane::Mixer
    };
    let tracks = extra_tracks();
    Application::with_platform(platform())
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            prowave_ui_kit::init(cx);
            if cfg!(target_os = "macos") {
                prowave_gpui::shell::install_system_menus(cx);
            }
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1470.0), px(920.0)),
                    cx,
                ))),
                window_min_size: Some(size(px(1024.0), px(700.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Pro Wave".into()),
                    ..Default::default()
                }),
                app_id: Some("studio.prowave.Studio".into()),
                ..Default::default()
            };
            cx.open_window(options, move |window, cx| {
                let shell = Shell::open(pane, window, cx);
                if tracks > 0 {
                    shell.update(cx, |shell, cx| shell.demo_tracks(tracks, cx));
                }
                // The panel windows do not keep the program running by themselves.
                cx.observe_release(&shell, |_, cx| cx.quit()).detach();
                shell
            })
            .detach();
            cx.activate(true);
        });
}

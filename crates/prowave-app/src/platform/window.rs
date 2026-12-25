//! The main window as each desktop wants it, as the egui app's is: it fills the screen, the
//! system names it `prowave-studio`, and on Windows and Linux the menu bar holds its controls.

use std::sync::Arc;

use gpui::{
    px, size, App, Bounds, SharedString, TitlebarOptions, WindowBounds, WindowDecorations,
    WindowOptions,
};
use prowave_document::i18n::tr;
use prowave_ui_kit::{
    set_window_chrome, use_system_popups, window_app_id, ChromeLabels, WindowChrome,
};

use crate::shell::QUIT_ENTRY;

/// The window's icon on X11. Wayland takes it from the `.desktop` file, macOS from the bundle
/// and Windows from the program file (`build.rs`).
const ICON: &[u8] = include_bytes!("../../assets/icon-256.png");

fn labels() -> ChromeLabels {
    let say = |text: &'static str| SharedString::from(tr(text).to_string());
    ChromeLabels {
        minimize: say("Minimize"),
        maximize: say("Maximize"),
        restore: say("Restore"),
        close: say("Close"),
    }
}

/// What the program turns on in the kit and a test does not: the window controls and, on macOS,
/// the system's pop-up menus (`PROWAVE_DRAWN_MENUS`, any value, keeps the drawn ones).
pub fn install(cx: &mut App) {
    let chrome = WindowChrome {
        labels,
        close_id: QUIT_ENTRY,
    };
    set_window_chrome(chrome, cx);
    if std::env::var_os("PROWAVE_DRAWN_MENUS").is_none() {
        use_system_popups(cx);
    }
}

fn icon() -> Option<Arc<image::RgbaImage>> {
    match image::load_from_memory_with_format(ICON, image::ImageFormat::Png) {
        Ok(picture) => Some(Arc::new(picture.to_rgba8())),
        Err(error) => {
            tracing::warn!("the window's icon could not be decoded: {error}");
            None
        }
    }
}

/// The options of the main window.
pub fn options(cx: &App) -> WindowOptions {
    let linux = cfg!(any(target_os = "linux", target_os = "freebsd"));
    // What the window goes back to when it is restored.
    let restored = Bounds::centered(None, size(px(1470.0), px(920.0)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Maximized(restored)),
        window_min_size: Some(size(px(1024.0), px(700.0))),
        titlebar: Some(TitlebarOptions {
            title: Some("Pro Wave".into()),
            // Windows: no title bar from the system (the menu bar has the window buttons).
            appears_transparent: cfg!(target_os = "windows"),
            ..Default::default()
        }),
        // Linux: the same, where the desktop agrees. GNOME and other Wayland desktops would
        // draw a tall header above the program.
        window_decorations: linux.then_some(WindowDecorations::Client),
        app_id: Some(window_app_id()),
        icon: if linux { icon() } else { None },
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_icon_decodes_as_a_square_picture() {
        let icon = icon().expect("an icon");
        assert_eq!(icon.dimensions(), (256, 256));
    }
}

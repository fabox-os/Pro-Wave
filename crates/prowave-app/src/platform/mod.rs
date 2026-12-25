//! What the program does for the desktop it runs on: the main window and its controls, another
//! window system when the first cannot draw, and the check of the macOS menu bar.

pub mod bench;
#[cfg(target_os = "macos")]
pub mod menu_report;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub mod relaunch;
pub mod window;

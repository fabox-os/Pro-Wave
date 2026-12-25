//! View > Enter Full Screen and the Window menu's Minimize, Zoom and Bring All to Front. On
//! macOS the native menu has the system's own items for them; these serve the menus drawn in
//! the window on Linux and Windows.
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::keys::Shortcut;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowCommand {
    FullScreen,
    Minimize,
    Zoom,
    Front,
}

/// The entries run here.
const LABELS: &[&str] = &[
    "Enter Full Screen",
    "Minimize",
    "Zoom",
    "Bring All to Front",
];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |label, _, s| s.window_command = command(label),
    shortcut,
    window: Some(WindowId::WindowCommands),
    ..Feature::NONE
};

fn command(label: &str) -> Option<WindowCommand> {
    Some(match label {
        "Enter Full Screen" => WindowCommand::FullScreen,
        "Minimize" => WindowCommand::Minimize,
        "Zoom" => WindowCommand::Zoom,
        "Bring All to Front" => WindowCommand::Front,
        _ => return None,
    })
}

/// Logic's Command-M for Minimize; F11 for full screen, the usual key outside macOS (where
/// the system's menu has its own).
fn shortcut(label: &str) -> Option<Shortcut> {
    if cfg!(target_os = "macos") {
        return None;
    }
    match command(label)? {
        WindowCommand::FullScreen => Some(Shortcut::new(Modifiers::NONE, Key::F11)),
        WindowCommand::Minimize => Some(Shortcut::new(Modifiers::COMMAND, Key::M)),
        WindowCommand::Zoom | WindowCommand::Front => None,
    }
}

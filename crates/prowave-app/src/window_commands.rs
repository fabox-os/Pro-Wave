//! View > Enter Full Screen and the Window menu's Minimize, Zoom and Bring All to Front. On
//! macOS the native menu has the system's own items for them; these serve the menus drawn in
//! the window on Linux and Windows.
use crate::keys::{Key, Modifiers, Shortcut};
use crate::menu_features::{Feature, WindowId};
use crate::UiState;
use egui::{Context, ViewportCommand};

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

pub(crate) const FEATURE: Feature = Feature {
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

/// Sends what was asked for to the window.
pub(crate) fn run(ctx: &Context, s: &mut UiState) {
    let Some(command) = s.window_command.take() else {
        return;
    };
    let (full, maximized) = ctx.input(|i| {
        let v = i.viewport();
        (v.fullscreen.unwrap_or(false), v.maximized.unwrap_or(false))
    });
    match command {
        WindowCommand::FullScreen => ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full)),
        WindowCommand::Minimize => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
        WindowCommand::Zoom => ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized)),
        // Pro Wave has one window (plug-in editors are windows of their own).
        WindowCommand::Front => {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Project;

    /// The window commands one frame sends after `label` was chosen.
    fn sent(label: &str) -> Vec<ViewportCommand> {
        let ctx = Context::default();
        let (mut p, mut s) = (Project::empty(), UiState::new());
        (FEATURE.apply)(label, &mut p, &mut s);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            crate::menu_features::draw(
                crate::menu_features::WindowId::WindowCommands,
                ui.ctx(),
                &mut p,
                &mut s,
            )
        });
        // Nothing paints this frame.
        out.textures_delta.clear();
        assert_eq!(s.window_command, None, "done once");
        // A new context also sets the theme.
        let commands = &out.viewport_output[&egui::ViewportId::ROOT].commands;
        commands
            .iter()
            .filter(|c| !matches!(c, ViewportCommand::SetTheme(_)))
            .cloned()
            .collect()
    }

    #[test]
    fn each_entry_sends_its_window_command() {
        use ViewportCommand as C;
        assert_eq!(sent("Enter Full Screen"), vec![C::Fullscreen(true)]);
        assert_eq!(sent("Minimize"), vec![C::Minimized(true)]);
        assert_eq!(sent("Zoom"), vec![C::Maximized(true)]);
        assert_eq!(
            sent("Bring All to Front"),
            vec![C::Minimized(false), C::Focus]
        );
    }
}

//! The interface of [`prowave_studio::window_commands`].
pub(crate) use prowave_studio::window_commands::*;

use crate::UiState;
use egui::{Context, ViewportCommand};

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

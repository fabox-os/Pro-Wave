//! The clicks that give an editor the key focus; see [`prowave_studio::keys::focus`].
use super::command::Scope;
use crate::UiState;
use egui::Ui;

/// Gives `scope` the key focus when this frame's click lands in `ui`'s rectangle.
pub(crate) fn clicked(ui: &Ui, s: &mut UiState, scope: Scope) {
    if crate::key_focus::pressed_in(ui, ui.max_rect()) {
        s.key_commands.memory.focus = Some(scope);
        s.piano.key_focus = false;
    }
}

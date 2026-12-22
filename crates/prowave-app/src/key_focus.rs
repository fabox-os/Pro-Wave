//! Logic Pro's key focus: the area last clicked takes the editing keys. Pro Wave's Piano Roll
//! takes them after a click in it, until a click in the Tracks area (and always while the
//! pointer is over it).
use crate::UiState;
use egui::Ui;

/// The point of this frame's left or right press on `ui`'s own layer inside its rectangle.
pub fn pressed_in(ui: &Ui, area: egui::Rect) -> bool {
    ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(area)
}

/// Called after the Tracks area is drawn: a click in it takes the focus back.
pub fn tracks(ui: &Ui, s: &mut UiState) {
    if pressed_in(ui, ui.max_rect()) {
        s.piano.key_focus = false;
        s.key_commands.memory.focus = None;
    }
}

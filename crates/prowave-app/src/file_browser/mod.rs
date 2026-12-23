//! The interface of [`prowave_studio::file_browser`].
pub(crate) use prowave_studio::file_browser::*;

mod files_pane;
mod loops_pane;
mod row;

/// Width of the pane.
pub const WIDTH: f32 = 280.0;

fn home() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
}

pub fn show(ui: &mut egui::Ui, s: &mut crate::UiState) {
    match s.browser.open {
        Some(Tab::Loops) => loops_pane::show(ui, s),
        Some(Tab::Files) => files_pane::show(ui, s),
        None => {}
    }
}

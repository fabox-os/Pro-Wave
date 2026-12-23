//! The browser build's Web Remote has no window: `prowave_studio` says so in the status line.
pub(crate) use prowave_studio::web_remote::*;

pub(crate) fn window(_: &egui::Context, _: &mut Remote) {}

//! The interface of [`prowave_studio::keys`].
pub(crate) use prowave_studio::keys::*;

mod cmds;
pub(crate) use cmds::memory::StepCursor;
pub(crate) use cmds::{naming, screensets, step_input};
mod dispatch;
pub(crate) mod focus;
mod window;
use crate::egui_edge::KeyText;
#[cfg(test)]
pub(crate) use command::commands;
pub(crate) use dispatch::{dispatch, ran, take};
pub(crate) use key::{Key, Modifiers, Shortcut};
pub(crate) use window::{capture, show};

/// The first key of command `id` as menus print it, or nothing.
pub(crate) fn hint(ctx: &egui::Context, id: &str) -> String {
    shortcut_of(id).map_or_else(String::new, |k| ctx.key_text(k))
}

#[cfg(test)]
mod tests;

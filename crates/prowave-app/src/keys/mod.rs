//! Key Commands (Help > Logic-style Key Commands…, ⌥K): every command Pro Wave has, the menu
//! entries and the transport, track, region, tool and editor commands, the keys that run them,
//! presets, and the window that changes them. A key and its menu entry do the same thing, and
//! the menus print the key in use.
pub(crate) mod actions;
mod cmds;
#[cfg(test)]
pub(crate) use cmds::memory;
pub(crate) use cmds::memory::StepCursor;
pub(crate) use cmds::{naming, screensets, step_input};
#[cfg(test)]
mod behaves;
pub(crate) mod command;
mod defaults;
mod dispatch;
#[cfg(test)]
mod does;
pub(crate) mod focus;
mod key;
#[cfg(test)]
mod key_tests;
mod keymap;
mod layouts;
mod window;

#[cfg(test)]
pub(crate) use command::commands;
use command::find;
pub(crate) use dispatch::{dispatch, ran, take};
pub(crate) use key::{Key, Modifiers, Shortcut};
pub(crate) use keymap::load_saved;
pub(crate) use window::{capture, show, WindowState};

use crate::egui_edge::KeyText;

/// The first key of command `id` (a menu entry's label or a command's name), if it has one.
pub(crate) fn shortcut_of(id: &str) -> Option<Shortcut> {
    let c = find(id)?;
    keymap::with(|m| m.keys(c).first().copied())
}

/// The first key of command `id` as menus print it, or nothing.
pub(crate) fn hint(ctx: &egui::Context, id: &str) -> String {
    shortcut_of(id).map_or_else(String::new, |k| ctx.key_text(k))
}

#[cfg(test)]
mod tests;

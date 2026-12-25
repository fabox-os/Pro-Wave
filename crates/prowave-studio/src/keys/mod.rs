//! Key Commands (Help > Logic-style Key Commands…, ⌥K): every command Pro Wave has, the menu
//! entries and the transport, track, region, tool and editor commands, the keys that run them,
//! presets, and the window that changes them. A key and its menu entry do the same thing, and
//! the menus print the key in use.

#[cfg(any(test, feature = "test-support"))]
pub use cmds::memory;
pub use cmds::memory::StepCursor;
#[cfg(any(test, feature = "test-support"))]
pub use command::commands;
pub use key::{Key, Modifiers, Shortcut};
pub use window::WindowState;
pub mod actions;

pub mod cmds;

pub mod command;

pub mod dispatch;

pub mod focus;

pub mod key;

#[cfg(test)]
mod behaves;
pub mod defaults;
#[cfg(test)]
mod does;
#[cfg(test)]
mod key_tests;
pub mod keymap;
pub mod layouts;
pub mod window;
pub use command::find;
pub use keymap::load_saved;

/// The first key of command `id` (a menu entry's label or a command's name), if it has one.
pub fn shortcut_of(id: &str) -> Option<Shortcut> {
    let c = find(id)?;
    keymap::with(|m| m.keys(c).first().copied())
}
pub use cmds::{naming, screensets, step_input};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
